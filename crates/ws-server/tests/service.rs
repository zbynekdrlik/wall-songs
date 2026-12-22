//! The real program, started the way the scheduled task starts it. It draws on whatever graphics
//! card there is; NDI is pointed at a place where it is not, so that every machine behaves the
//! same.

use futures_util::StreamExt;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use ws_api::{EngineState, OutputState, Status};

const PROGRAM: &str = env!("CARGO_BIN_EXE_wall-songs");
/// A software graphics card on a busy machine needs a while for the first picture.
const PATIENCE: Duration = Duration::from_secs(60);

/// A root directory of its own; it is removed at the end.
struct Root {
    path: PathBuf,
    port: u16,
}

impl Root {
    fn new(name: &str) -> Root {
        let path = std::env::temp_dir().join(format!("wall-songs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        // The system knows a port nobody uses.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let root = Root { path, port };
        root.write(
            "config.toml",
            &format!(
                "port = {port}\nwidth = 640\nheight = 360\nfps = 30\nsong = \"song.toml\"\n\
                 [ndi]\nname = \"TEST\"\nruntime = \"no-ndi-here\""
            ),
        );
        root.write("song.toml", SONG);
        root
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path.join(name), text).unwrap();
    }

    fn start(&self) -> Service {
        let child = Command::new(PROGRAM)
            .arg("--root")
            .arg(&self.path)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Service {
            child,
            port: self.port,
        }
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.path) {
            eprintln!("{}: {e}", self.path.display());
        }
    }
}

const SONG: &str = "number = 7\ntitle = \"Skúška\"\nbpm = 60\n\
                    [[main]]\nnumber = 1\ntext = \"Radujme sa!\"";

struct Service {
    child: Child,
    port: u16,
}

impl Drop for Service {
    fn drop(&mut self) {
        // It may have ended already; the wait is for its files.
        if self.interrupt().is_none() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

impl Service {
    /// Ctrl-C, where a program can send it to another one.
    fn interrupt(&self) -> Option<()> {
        let mut kill = Command::new("kill");
        kill.args(["-INT", &self.child.id().to_string()]);
        (cfg!(unix) && kill.status().ok()?.success()).then_some(())
    }

    fn get(&self, path: &str) -> std::io::Result<(String, String)> {
        let mut connection = TcpStream::connect(("127.0.0.1", self.port))?;
        connection.set_read_timeout(Some(PATIENCE))?;
        write!(
            connection,
            "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        )?;
        let mut answer = String::new();
        connection.read_to_string(&mut answer)?;
        let (head, body) = answer.split_once("\r\n\r\n").expect("an HTTP answer");
        Ok((head.to_lowercase(), body.to_string()))
    }

    fn status(&self) -> Option<Status> {
        let (_, body) = self.get("/api/status").ok()?;
        Some(serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}")))
    }

    /// Waits until the state is as wanted.
    fn until(&mut self, wanted: impl Fn(&Status) -> bool) -> Status {
        let end = Instant::now() + PATIENCE;
        loop {
            let ended = self.child.try_wait().unwrap();
            assert!(ended.is_none(), "the service ended: {ended:?}");
            let status = self.status();
            match status {
                Some(status) if wanted(&status) => return status,
                last => assert!(Instant::now() < end, "still {last:?}"),
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn log_of(root: &Path) -> String {
    let files = std::fs::read_dir(root.join("logs")).unwrap();
    files
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .collect()
}

#[test]
fn it_draws_without_a_page_and_without_ndi_and_says_so() {
    let root = Root::new("alone");
    let mut service = root.start();
    let first = service.until(|s| s.engine.pictures > 0);
    assert_eq!(first.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(first.engine.state, EngineState::Drawing);
    assert_eq!(first.engine.song.as_deref(), Some("7 Skúška"));
    assert_eq!(first.engine.showing, ["Radujme sa!"]);
    let Status { engine, output, .. } = first;
    assert_eq!((engine.width, engine.height, engine.fps), (640, 360, 30));
    assert!(engine.adapter.is_some());
    assert_eq!((output.state, output.sent), (OutputState::Unavailable, 0));
    assert_eq!(output.name, "TEST");
    let error = output.error.unwrap();
    assert!(
        error.contains("NDI") && error.contains("no-ndi-here"),
        "{error}"
    );

    let more = service.until(|s| s.engine.pictures > engine.pictures);
    assert_eq!(more.engine.error, None);
    // The pictures are collected from the graphics card as if they were sent.
    service.until(|s| s.output.ready.max > 0.0 && s.engine.draw.max > 0.0);
    let log = log_of(&root.path);
    assert!(
        log.contains("engine ready") && log.contains("nothing is sent"),
        "{log}"
    );
}

#[test]
fn a_broken_song_is_told_and_drawn_as_soon_as_it_is_repaired() {
    let root = Root::new("broken");
    root.write("song.toml", "number = \"seven\"");
    let mut service = root.start();
    let failed = service.until(|s| s.engine.state == EngineState::Failed);
    let error = failed.engine.error.unwrap();
    assert!(
        error.contains("song.toml") && error.contains("number"),
        "{error}"
    );
    root.write("song.toml", SONG);
    let repaired = service.until(|s| s.engine.state == EngineState::Drawing);
    assert_eq!(repaired.engine.error, None);
    let told = log_of(&root.path).matches("the engine failed").count();
    assert!(told >= 1);
}

#[test]
fn a_broken_configuration_still_has_a_page_that_tells_it() {
    // The usual port may be taken on a developer's machine, so the file is broken only after the
    // start: the engine reads it again when it starts again.
    let root = Root::new("config");
    root.write("song.toml", "");
    let mut service = root.start();
    service.until(|s| s.engine.state == EngineState::Failed);
    root.write("config.toml", "fps = \"many\"");
    let told = service.until(|s| s.engine.error.as_ref().is_some_and(|e| e.contains("fps")));
    assert!(told.engine.error.unwrap().contains("config.toml"));
}

#[cfg(unix)]
#[test]
fn ctrl_c_ends_it_in_order() {
    let root = Root::new("stop");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    service.interrupt().unwrap();
    assert_eq!(service.child.wait().unwrap().code(), Some(0));
    let log = log_of(&root.path);
    // The counters are written a last time when the engine stops.
    let order = [
        "engine ready",
        "pictures=",
        "engine stopped",
        "wall-songs stopped",
    ];
    let found: Vec<_> = order.iter().filter_map(|text| log.find(text)).collect();
    assert_eq!(found.len(), order.len(), "{log}");
    assert!(found.is_sorted(), "{log}");
}

#[test]
fn a_second_one_ends_and_says_why() {
    let root = Root::new("second");
    let mut service = root.start();
    service.until(|_| true);
    let mut second = root.start();
    let ended = second.child.wait().unwrap();
    assert_eq!(ended.code(), Some(1));
    let mut said = String::new();
    second
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut said)
        .unwrap();
    assert!(said.contains(&format!("port {}", root.port)), "{said}");
    assert!(said.contains("running already"), "{said}");
    assert!(service.status().is_some(), "the first one goes on");
}

#[test]
fn the_page_comes_with_its_files_and_nothing_else() {
    let root = Root::new("page");
    let mut service = root.start();
    service.until(|_| true);
    let (head, body) = service.get("/").unwrap();
    assert!(
        head.starts_with("http/1.1 200") && head.contains("text/html"),
        "{head}"
    );
    assert!(head.contains("cache-control: no-cache"), "{head}");
    assert!(body.starts_with("<!doctype html>"));
    let (head, _) = service.get("/icon.svg").unwrap();
    assert!(head.contains("image/svg+xml"), "{head}");
    for missing in ["/nothing", "/../Cargo.toml", "/api/nothing"] {
        let (head, _) = service.get(missing).unwrap();
        assert!(head.starts_with("http/1.1 404"), "{missing}: {head}");
    }
}

#[tokio::test]
async fn a_page_gets_the_state_every_second() {
    let root = Root::new("live");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let url = format!("ws://127.0.0.1:{}/api/ws", root.port);
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let mut pictures = Vec::new();
    let start = Instant::now();
    for _ in 0..4 {
        let message = socket.next().await.unwrap().unwrap();
        let status: Status = serde_json::from_str(message.to_text().unwrap()).unwrap();
        pictures.push(status.engine.pictures);
    }
    // The first one comes at once, the others one second apart.
    let took = start.elapsed().as_secs_f32();
    assert!((2.5..10.0).contains(&took), "{took} s");
    assert!(pictures[3] > pictures[0], "{pictures:?}");
}

#[test]
fn a_still_is_written_without_a_service() {
    let root = Root::new("still");
    let out = root.path.join("a.png");
    let run = |at: &str| {
        Command::new(PROGRAM)
            .args(["still", "--at", at, "--out"])
            .arg(&out)
            .arg("--root")
            .arg(&root.path)
            .output()
            .unwrap()
    };
    let done = run("1");
    assert!(done.status.success(), "{done:?}");
    let file = std::fs::read(&out).unwrap();
    assert_eq!(file[1..4], *b"PNG");
    // Width and height are the first numbers of a PNG.
    assert_eq!(file[16..24], [0, 0, 2, 128, 0, 0, 1, 104]);
    assert_eq!(run("soon").status.code(), Some(2), "a wrong command line");
    root.write("song.toml", "");
    assert_eq!(
        run("1").status.code(),
        Some(1),
        "a song that cannot be read"
    );
}

#[test]
fn the_version_is_one_plain_line() {
    let said = Command::new(PROGRAM).arg("--version").output().unwrap();
    assert!(said.status.success());
    let version = format!("{}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(String::from_utf8(said.stdout).unwrap(), version);
}
