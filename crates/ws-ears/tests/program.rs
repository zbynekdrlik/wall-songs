//! The real program with a device on the loopback of this computer: `.cargo/config.toml` says to
//! dstack that this is a test, and then it serves nowhere else.

use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use ws_wire::{Message, State, clock};

const PROGRAM: &str = env!("CARGO_BIN_EXE_wall-songs-ears");
const PATIENCE: Duration = Duration::from_secs(60);

/// The program with a folder and a port of its own. Both go away at the end.
struct Ears {
    root: PathBuf,
    port: u16,
    service: UdpSocket,
    child: Child,
}

impl Ears {
    fn start(name: &str) -> Ears {
        let root = std::env::temp_dir().join(format!("ws-ears-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        // The test is the service.
        let service = UdpSocket::bind("127.0.0.1:0").unwrap();
        service.set_read_timeout(Some(PATIENCE)).unwrap();
        let port = service.local_addr().unwrap().port();
        std::fs::write(root.join("config.toml"), format!("port = {port}\nfps = 50")).unwrap();
        let child = Command::new(PROGRAM).arg("--root").arg(&root).spawn();
        Ears {
            root,
            port,
            service,
            child: child.unwrap(),
        }
    }

    fn configure(&self, sound: &str) {
        let text = format!("port = {}\nfps = 50\n{sound}", self.port);
        std::fs::write(self.root.join("config.toml"), text).unwrap();
    }

    fn log(&self) -> String {
        let files = std::fs::read_dir(self.root.join("logs")).unwrap();
        files
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
            .collect()
    }

    fn hear(&self) -> Message {
        let mut bytes = [0; 2_000];
        let length = self.service.recv(&mut bytes).unwrap();
        Message::read(&bytes[..length]).unwrap()
    }

    fn until(&self, what: impl Fn(&Message) -> bool) -> Message {
        let end = Instant::now() + PATIENCE;
        loop {
            let message = self.hear();
            if what(&message) {
                return message;
            }
            assert!(Instant::now() < end, "still {message:?}");
        }
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        if let Err(e) = std::fs::remove_dir_all(&self.root) {
            eprintln!("{}: {e}", self.root.display());
        }
    }
}

#[test]
fn it_follows_the_configuration_and_tells_what_it_hears() {
    let ears = Ears::start("follows");
    let first = ears.hear();
    assert_eq!((first.state, first.sound), (State::Unset, None));
    let mut second = Command::new(PROGRAM);
    let second = second.arg("--root").arg(&ears.root).output().unwrap();
    assert_eq!(second.status.code(), Some(1));
    let said = String::from_utf8(second.stderr).unwrap();
    assert!(said.contains("running already"), "{said}");
    // On Windows nobody sees what it prints.
    let log = ears.log();
    assert!(
        log.contains("the ears end") && log.contains("running already"),
        "{log}"
    );

    ears.configure("[sound]\ndevice = \"wall-test\"\ninterface = \"no such card\"");
    ears.until(|message| message.state == State::Waiting);

    ears.configure("[sound]\ndevice = \"wall-test\"\ninterface = \"127.0.0.1\"");
    ears.until(|message| message.state == State::Unconnected && message.sound.is_some());
    // There are 375 values a second, and each has its moment. A busy machine tells fewer.
    let mut moments = Vec::new();
    while moments.len() < 100 {
        moments.extend(ears.hear().sound.map(|(at, _)| at));
    }
    assert!(moments.is_sorted(), "{moments:?}");
    let step = (moments[moments.len() - 1] - moments[0]) / (moments.len() - 1) as i64;
    assert!(step > 2_600_000, "{step} ns");
    let ago = clock::now() - moments[moments.len() - 1];
    assert!((0..5_000_000_000).contains(&ago), "{ago} ns");

    // What Dante Controller has told the device is read from the place that no update touches.
    let state = ears.root.join("ears/state/dante.toml");
    std::fs::write(&state, "nonsense").unwrap();
    ears.configure("[sound]\ndevice = \"wall-other\"\ninterface = \"127.0.0.1\"");
    ears.until(|message| matches!(message.state, State::Failed(_)));
    std::fs::remove_file(&state).unwrap();
    ears.until(|message| message.state == State::Unconnected);

    ears.configure("[sound]\ndevice = \"no name with spaces\"\ninterface = \"127.0.0.1\"");
    let failed = ears.until(|message| matches!(message.state, State::Failed(_)));
    assert!(format!("{:?}", failed.state).contains("name"), "{failed:?}");

    // A broken file does not stop a device that runs.
    ears.configure("[sound]\ndevice = \"wall-test\"\ninterface = \"127.0.0.1\"");
    ears.until(|message| message.state == State::Unconnected);
    ears.configure("[sound]\ndevice = 1");
    let end = Instant::now() + PATIENCE;
    while !ears.log().contains("trouble=\"config.toml: ") {
        assert!(Instant::now() < end, "{}", ears.log());
        assert_eq!(ears.hear().state, State::Unconnected);
    }
    ears.configure("");
    ears.until(|message| message.state == State::Unset);
    ears.configure("[sound]\ndevice = 1");
    ears.until(|message| {
        let State::Failed(why) = &message.state else {
            return false;
        };
        why.starts_with("config.toml: ")
    });
    ears.configure("");
    ears.until(|message| message.state == State::Unset);
    let log = ears.log();
    assert!(log.contains("wall-songs-ears starting") && log.contains("Unconnected"));
}

#[test]
fn the_command_line_is_small() {
    let run = |arguments: &[&str]| Command::new(PROGRAM).args(arguments).output().unwrap();
    let version = run(&["--version"]);
    let said = String::from_utf8(version.stdout).unwrap();
    assert_eq!(said.trim_end(), env!("CARGO_PKG_VERSION"));
    let wrong = run(&["--rot", "x"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(
        String::from_utf8(wrong.stderr)
            .unwrap()
            .contains("--root DIR")
    );
}
