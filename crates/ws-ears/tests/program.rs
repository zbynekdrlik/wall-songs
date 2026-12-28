//! The real program with a device on the loopback of this computer: `.cargo/config.toml` says to
//! dstack that this is a test, and then it serves nowhere else.

use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime};
use ws_wire::own::{self, Own, Playing};
use ws_wire::power::{self, PowerState};
use ws_wire::{Message, State, Tape, clock, hall, recording};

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

    /// The log as soon as it has this text; it is written a moment later than it happens.
    fn log_with(&self, text: &str) -> String {
        let end = Instant::now() + PATIENCE;
        loop {
            let log = self.log();
            if log.contains(text) {
                return log;
            }
            assert!(Instant::now() < end, "no {text:?} in {log}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn hear(&self) -> Message {
        let mut bytes = [0; 2_000];
        loop {
            let length = self.service.recv(&mut bytes).unwrap();
            match Message::read(&bytes[..length]) {
                Ok(message) => return message,
                // The port was free, but another program can still send to who had it before.
                Err(None) => {}
                Err(version) => panic!("it speaks {version:?}"),
            }
        }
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
    ears.log_with("the ears end error=\"wall-songs-ears is running already");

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
    ears.configure("");
    ears.until(|message| message.state == State::Unset);
    let usual = dlink::Config::new("wall-test", "x").rx(["L", "R"]);
    let usual = usual.sample_rate(96_000).split().unwrap().latency_ns;
    let told = format!(
        "name = \"wall-test\"\nrx = [\"L\", \"R\"]\ntx = []\n\
         latency_ns = 40_000_000\nconfig_latency_ns = {usual}"
    );
    std::fs::write(&state, told).unwrap();
    ears.configure("[sound]\ndevice = \"wall-test\"\ninterface = \"127.0.0.1\"");
    ears.until(|message| message.state == State::Unconnected && message.sound.is_some());
    // The 40 ms and the block of 128 samples. With its own latency nothing had to be corrected.
    let log = ears.log_with("the sound has another way now ms=41.33");
    assert_eq!(log.matches("another way").count(), 1, "{log}");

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
    ears.log_with("trouble=\"config.toml: ");
    let now = clock::now();
    let after = ears.until(|message| message.sound.is_some_and(|(at, _)| at > now));
    assert_eq!(after.state, State::Unconnected);
    ears.configure("");
    ears.until(|message| message.state == State::Unset);
    ears.log_with("the configuration is good again");
    ears.configure("[sound]\ndevice = 1");
    ears.until(|message| {
        let State::Failed(why) = &message.state else {
            return false;
        };
        why.starts_with("config.toml: ")
    });
    ears.configure("");
    ears.until(|message| message.state == State::Unset);
    ears.log_with("wall-songs-ears starting");
}

#[test]
fn while_it_is_off_there_is_no_device() {
    let ears = Ears::start("off");
    ears.configure("[sound]\ndevice = \"wall-off\"\ninterface = \"127.0.0.1\"");
    let listens = |message: &Message| message.state == State::Unconnected;
    let nothing = |message: &Message| message.state == State::Unset && message.device.is_none();
    ears.until(listens);
    power::write(&ears.root, PowerState::Off).unwrap();
    ears.until(nothing);
    // Nothing brings it back but the switch, and a mistake in the configuration is not its own.
    ears.configure("[sound]\ndevice = 1");
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let message = ears.hear();
        assert!(nothing(&message), "{message:?}");
    }
    ears.configure("[sound]\ndevice = \"wall-off\"\ninterface = \"127.0.0.1\"");
    power::write(&ears.root, PowerState::On).unwrap();
    ears.until(listens);
    // A file that cannot be read switches nothing off.
    std::fs::write(ears.root.join("state.json"), "off").unwrap();
    ears.log_with("it stays as it is error=\"state.json: state: ");
    let now = clock::now();
    let after = ears.until(|message| message.sound.is_some_and(|(at, _)| at > now));
    assert_eq!(after.state, State::Unconnected);
    // Nor on.
    power::write(&ears.root, PowerState::Off).unwrap();
    ears.until(nothing);
    let odd = r#"{"state":"never"}"#;
    std::fs::write(ears.root.join("state.json"), odd).unwrap();
    ears.log_with("unknown variant `never`");
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let message = ears.hear();
        assert!(nothing(&message), "{message:?}");
    }
}

#[test]
fn the_real_sound_is_recorded_until_its_time_is_over() {
    let ears = Ears::start("record");
    let sound = "[sound]\ndevice = \"wall-tape\"\ninterface = \"127.0.0.1\"";
    ears.configure(sound);
    let without = ears.until(|message| message.state == State::Unconnected);
    assert_eq!((without.tape, without.own), (None, None));
    let more = "record = [\"PA L\", \"PA R\"]\nown = [\"FFT L\", \"FFT R\"]\nearly_ms = 177";
    ears.configure(&format!("{sound}\n{more}"));
    let waiting = ears.until(|message| message.tape.is_some());
    assert_eq!(waiting.tape, Some(Tape::default()));
    assert_eq!(waiting.own, Some(Own::default()));
    let until = SystemTime::now() + Duration::from_secs(4);
    recording::write(&ears.root, until).unwrap();
    let file = |message: &Message| message.tape.clone().and_then(|tape| tape.file);
    let running = ears.until(|message| file(message).is_some());
    let name = file(&running).unwrap();
    let tape = running.tape.unwrap();
    assert!(tape.until.is_some() && tape.error.is_none(), "{tape:?}");
    // It ends by itself.
    ears.until(|message| message.tape == Some(Tape::default()));
    assert!(SystemTime::now() > until);
    ears.log_with("the recording is over");
    let moment = name.strip_suffix(".wav").unwrap();
    for (ending, channels) in [(".wav", 2), (".motions.wav", 2), (".drums.wav", 1)] {
        let file = ears.root.join(format!("recordings/{moment}{ending}"));
        let file = hound::WavReader::open(file).unwrap();
        let spec = file.spec();
        assert_eq!((spec.channels, spec.sample_rate), (channels, 96_000));
        assert!(file.duration() > 96_000, "{}", file.duration());
    }
}

#[test]
fn the_song_is_known_as_long_as_the_service_says_it() {
    let ears = Ears::start("song");
    ears.configure("[sound]\ndevice = \"wall-song\"\ninterface = \"127.0.0.1\"\nown = [\"FFT L\"]");
    ears.until(|message| message.state == State::Unconnected);
    let from = ears.service.recv_from(&mut [0; 2_000]).unwrap().1;
    let playing = Playing {
        song: Some(143),
        own: true,
    };
    let begin = Instant::now();
    ears.service.send_to(&playing.write(), from).unwrap();
    ears.log_with("what is played song=143 own=true");
    ears.log_with("what is played own=false");
    assert!(begin.elapsed() >= own::OVER);
}

#[test]
fn the_hall_is_sent_only_while_somebody_asks_for_it() {
    let ears = Ears::start("hall");
    ears.configure(
        "[sound]\ndevice = \"wall-hall\"\ninterface = \"127.0.0.1\"\nrecord = [\"PA L\", \"PA R\"]",
    );
    ears.until(|message| message.tape.is_some());
    let mut bytes = [0; 2_000];
    // Where the ears are, and whether a packet came.
    let mut next = || {
        let (length, from) = ears.service.recv_from(&mut bytes).unwrap();
        (from, hall::read(&bytes[..length]).is_some())
    };
    let from = next().0;
    for _ in 0..500 {
        assert!(!next().1, "nobody asked");
    }
    ears.service.send_to(b"something", from).unwrap();
    for _ in 0..500 {
        assert!(!next().1, "it was something else");
    }
    let asked = Instant::now();
    ears.service.send_to(hall::WISH, from).unwrap();
    let (mut packets, mut last) = (0, asked);
    while last.elapsed() < hall::OVER {
        if next().1 {
            (packets, last) = (packets + 1, Instant::now());
        }
        assert!(asked.elapsed() < PATIENCE, "it does not end");
    }
    // Fifty a second for three seconds. A busy computer may lose some.
    assert!((50..=200).contains(&packets), "{packets}");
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
