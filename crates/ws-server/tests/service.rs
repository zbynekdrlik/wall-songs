//! The real program, started the way the scheduled task starts it. It draws on whatever graphics
//! card there is; NDI and the MIDI port are pointed at a place where they are not, so that every
//! machine behaves the same. The notes come from a file, which takes the place of the port, or
//! the slides from a small server that answers like Presenter.

use axum::Json;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::routing::get;
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use ws_api::{
    Asks, ChosenBy, EngineState, Health, Lead, LinkState, Live, MidiState, OutputState, Place,
    PresenterState, SoundState, Source, Status, Tap,
};
use ws_model::Sound;
use ws_wire::own::{Own, Playing};
use ws_wire::{State, clock};

#[path = "service/contract.rs"]
mod contract;
#[path = "service/https.rs"]
mod https;
#[path = "service/live.rs"]
mod live;
#[path = "service/prepare.rs"]
mod prepare;
#[path = "service/spout.rs"]
mod spout;
#[path = "service/wall.rs"]
mod wall;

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
        let port = free_port();
        let root = Root { path, port };
        root.write(
            "config.toml",
            &format!(
                "port = {port}\nwidth = 640\nheight = 360\nfps = 30\nsong = \"song.toml\"\n\
                 [ndi]\nname = \"TEST\"\nruntime = \"no-ndi-here\"\n\
                 [midi]\nport = \"no-port-here\""
            ),
        );
        root.write("song.toml", SONG);
        root
    }

    /// Two songs that notes can ask for, in the decks 6 and 7. They have no lengths, like those
    /// that Ableton leads: a phrase stays until the next one.
    fn with_songs(name: &str) -> Root {
        let root = Root::new(name);
        std::fs::create_dir(root.path.join("songs")).unwrap();
        root.write("songs/900.toml", CAROL);
        root.write("songs/901.toml", OTHER);
        root.write("decks.toml", "6 = 900\n7 = 901\n8 = 12");
        root
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path.join(name), text).unwrap();
    }

    fn start(&self) -> Service {
        self.start_with(&[])
    }

    /// Notes written by hand instead of the port.
    fn replay(&self, notes: &str) -> Service {
        self.write("notes.txt", notes);
        let file = self.path.join("notes.txt");
        self.start_with(&["replay", file.to_str().unwrap()])
    }

    fn start_with(&self, arguments: &[&str]) -> Service {
        let child = Command::new(PROGRAM)
            .args(arguments)
            .arg("--root")
            .arg(&self.path)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Service {
            child,
            port: self.port,
            root: self.path.clone(),
        }
    }
}

/// A port nobody uses. Not one that the system chooses: it would give the same one to the next
/// connection of any program before the service is there. Every test is a process of its own and
/// begins to look at another place.
fn free_port() -> u16 {
    let first = std::process::id() % 10_000;
    let ports = (0..10_000).map(|i| 20_000 + ((first + i) % 10_000) as u16);
    let free = |port: &u16| TcpListener::bind(("127.0.0.1", *port)).is_ok();
    ports.into_iter().find(free).expect("a free port")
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

const CAROL: &str = r#"
number = 900
title = "Koleda"
bpm = 120
motion = ["rise", "leave"]
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
[[main]]
number = 3
text = "Radujme sa!"
[[second]]
number = 2
text = "Veseľme sa!"
"#;

const OTHER: &str = r#"
number = 901
title = "Druhá"
bpm = 90
[[main]]
number = 1
text = "Nám, nám narodil sa"
"#;

struct Service {
    child: Child,
    port: u16,
    root: PathBuf,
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

    /// Sends JSON the way the page does; returns the first line of the answer and its text.
    fn post(&self, path: &str, kind: &str, body: &str) -> (String, String) {
        let mut connection = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        connection.set_read_timeout(Some(PATIENCE)).unwrap();
        let length = body.len();
        write!(
            connection,
            "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: {kind}\r\n\
             Content-Length: {length}\r\n\r\n{body}"
        )
        .unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").expect("an HTTP answer");
        (head.lines().next().unwrap().into(), body.into())
    }

    fn tap(&self, tap: &Tap) {
        let body = serde_json::to_string(tap).unwrap();
        let (answer, why) = self.post("/api/live/tap", "application/json", &body);
        assert!(answer.contains("204"), "{tap:?}: {answer} {why}");
    }

    /// What a page that is opened now gets first.
    fn live(&self) -> Live {
        let url = format!("ws://127.0.0.1:{}/api/live/ws", self.port);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
            loop {
                let message = socket.next().await.unwrap().unwrap();
                let text = message.into_text().unwrap();
                if !text.is_empty() {
                    return serde_json::from_str(&text).unwrap();
                }
            }
        })
    }

    /// What a page that is open the whole time is told of what `work` does.
    fn live_during(&self, work: impl FnOnce(), wanted: impl Fn(&Live) -> bool) {
        let url = format!("ws://127.0.0.1:{}/api/live/ws", self.port);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (mut page, _) = runtime
            .block_on(tokio_tungstenite::connect_async(url))
            .unwrap();
        let mut next = || {
            let message = runtime.block_on(page.next());
            let text = message.expect("the page was left alone").unwrap();
            let text = text.into_text().unwrap();
            (!text.is_empty()).then(|| serde_json::from_str::<Live>(&text).unwrap())
        };
        let first = std::iter::from_fn(|| Some(next())).flatten().next();
        assert!(!wanted(&first.unwrap()));
        work();
        let end = Instant::now() + PATIENCE;
        while !next().is_some_and(|live| wanted(&live)) {
            assert!(Instant::now() < end, "it is not told");
        }
    }

    /// The page hears of a change after the picture that shows it, so one waits for it there too.
    fn until_live(&self, wanted: impl Fn(&Live) -> bool) -> Live {
        let end = Instant::now() + PATIENCE;
        loop {
            let live = self.live();
            if wanted(&live) {
                return live;
            }
            assert!(Instant::now() < end, "still {live:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// One question of an AI, as its program sends it. `more` are lines of the head.
    fn ask(&self, more: &str, question: &serde_json::Value) -> (String, String) {
        let question = question.to_string();
        let mut connection = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        connection.set_read_timeout(Some(PATIENCE)).unwrap();
        write!(
            connection,
            "POST /mcp HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\
             Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\n\
             Content-Length: {}\r\n{more}\r\n{question}",
            question.len()
        )
        .unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").expect("an HTTP answer");
        (head.to_lowercase(), body.to_string())
    }

    fn status(&self) -> Option<Status> {
        let (_, body) = self.get("/api/status").ok()?;
        Some(serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}")))
    }

    /// Waits until the state is as wanted.
    fn until(&mut self, wanted: impl Fn(&Status) -> bool) -> Status {
        let end = Instant::now() + PATIENCE;
        loop {
            if let Some(ended) = self.child.try_wait().unwrap() {
                let mut why = String::new();
                let told = self.child.stderr.as_mut().unwrap();
                told.read_to_string(&mut why).unwrap();
                let log = log_of(&self.root);
                panic!("the service ended: {ended}\n{why}\n{log}");
            }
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
        .map(|file| file.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

/// Waits until the log has this so many times; it is written a moment later than it happens.
fn counted(root: &Root, text: &str, times: usize) {
    let end = Instant::now() + PATIENCE;
    loop {
        let log = log_of(&root.path);
        let found = log.matches(text).count();
        if found == times {
            return;
        }
        let late = found > times || Instant::now() > end;
        assert!(!late, "{found} times {text:?}: {log}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until a line is in the log: it can come a moment after what the status says.
fn logged(root: &Path, line: &str) -> String {
    let end = Instant::now() + PATIENCE;
    loop {
        let log = log_of(root);
        if log.contains(line) {
            return log;
        }
        assert!(Instant::now() < end, "no {line:?} in {log}");
        std::thread::sleep(Duration::from_millis(50));
    }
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
    let broken = service.until(|s| s.engine.pictures > 0 && !s.engine.notes.is_empty());
    assert_eq!(broken.engine.song, None);
    assert_eq!(broken.engine.lead, Lead::Waiting);
    for told in [&broken.engine.notes, &broken.songs.broken] {
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(
            told[0].contains("song.toml") && told[0].contains("number"),
            "{told:?}"
        );
    }
    root.write("song.toml", SONG);
    let repaired = service.until(|s| s.engine.song.is_some());
    assert_eq!(repaired.engine.lead, Lead::Alone);
    assert_eq!(repaired.engine.notes, Vec::<String>::new());
    service.until(|s| s.songs.broken.is_empty() && s.engine.showing == ["Radujme sa!"]);
    let log = log_of(&root.path);
    assert!(!log.contains("the engine failed"), "it drew on: {log}");
}

/// Waits until exactly this text is on.
fn showing(text: &'static str) -> impl Fn(&Status) -> bool {
    move |status| status.engine.showing == [text]
}

// The pauses between the notes are long enough to see every state on a slow machine, and each run
// is short enough for the mutation gate, which ends a test after 30 seconds.

#[test]
fn notes_start_the_phrases_of_both_tracks() {
    let root = Root::with_songs("phrases");
    let mut service = root.replay(
        "0   13 5 100      # a background, not for the texts\n\
         3   deck 6\n\
         3   main 1        # together with its song\n\
         6   second 2\n\
         9   12 4 100      # the same song again\n\
         9   main 9        # there is no such phrase\n\
         12  main 3\n",
    );
    let first = service.until(|s| s.engine.pictures > 0);
    assert_eq!(first.engine.song.as_deref(), Some("7 Skúška"));

    let carol = service.until(showing("Narodil sa Kristus Pán"));
    assert_eq!(carol.engine.lead, Lead::Notes);
    assert_eq!(carol.engine.song.as_deref(), Some("900 Koleda"));
    assert_eq!(carol.midi.state, MidiState::Replay);
    assert_eq!(carol.songs.ready, [900, 901]);
    assert_eq!(carol.midi.last.unwrap().asks, Asks::Main(1));

    // The other track takes the place; a phrase that is not there leaves it alone.
    service.until(showing("Veseľme sa!"));
    let missing = service.until(|s| s.midi.last.is_some_and(|n| n.asks == Asks::Main(9)));
    assert_eq!(missing.engine.showing, ["Veseľme sa!"]);
    let last = service.until(showing("Radujme sa!"));
    assert_eq!(last.midi.notes, 7);

    let log = log_of(&root.path);
    for told in ["cue=second 2", "this song is on already", "no such phrase"] {
        assert!(log.contains(told), "{told}: {log}");
    }
}

/// What the service recorded so many seconds ago.
fn recorded(root: &Root, lines: &[(u64, &str)]) {
    let now = time::OffsetDateTime::now_utc();
    let line = |(seconds, what): &(u64, &str)| {
        let date = now - Duration::from_secs(*seconds);
        let date = date.format(&time::format_description::well_known::Rfc3339);
        format!("{} {what}\n", date.unwrap())
    };
    let text: String = lines.iter().map(line).collect();
    std::fs::create_dir(root.path.join("logs")).unwrap();
    root.write(&format!("logs/notes.{}.txt", now.date()), &text);
}

#[test]
fn after_a_restart_the_song_that_was_on_goes_on() {
    let root = Root::with_songs("resume");
    let notes = [(60, "12 4 100  # deck 6"), (20, "14 2 100  # main 3")];
    recorded(&root, &notes);
    let mut service = root.start();
    let status = service.until(showing("Radujme sa!"));
    assert_eq!(status.engine.lead, Lead::Notes);
    assert_eq!(status.engine.song.as_deref(), Some("900 Koleda"));
    assert_eq!(status.midi.notes, 0, "none came since");
}

#[test]
fn a_change_of_the_song_costs_no_picture() {
    let root = Root::with_songs("change");
    let mut service = root.replay(
        "0   deck 6\n\
         0   main 1\n\
         3   deck 7\n\
         6   main 1\n\
         9   deck 8\n\
         9   main 1\n",
    );
    service.until(showing("Narodil sa Kristus Pán"));
    let empty = service.until(|s| s.engine.song.as_deref() == Some("901 Druhá"));
    assert_eq!(empty.midi.last.unwrap().asks, Asks::Deck(7));
    service.until(|s| s.engine.song.is_some() && s.engine.showing.is_empty());
    service.until(showing("Nám, nám narodil sa"));

    let without = service.until(|s| s.midi.state == MidiState::Ended && !s.engine.notes.is_empty());
    assert_eq!(without.engine.song, None);
    let why = &without.engine.notes[0];
    assert!(why.contains("song 12"), "{why}");
    let last = service.until(|s| s.engine.showing.is_empty());
    assert_eq!(last.engine.error, None);

    let log = logged(&root.path, "there is no usable file of song 12");
    // Every song was on the graphics card before its note.
    let changes: Vec<_> = log
        .lines()
        .filter(|l| l.contains("the song is on"))
        .collect();
    assert_eq!(changes.len(), 2, "{log}");
    for change in changes {
        assert!(change.contains("empty_pictures=0"), "{change}");
    }
    // They were loaded beside the drawing.
    let drawing = log.find("engine ready").unwrap();
    assert!(log.rfind("song loaded").unwrap() > drawing, "{log}");
}

/// Answers like Presenter: a song of the band with two slides and one without a text.
struct Presenter {
    /// The slide that is on; `None` when Presenter is off.
    on: watch::Sender<Option<usize>>,
    slides: Arc<Mutex<[&'static str; 3]>>,
    address: String,
    _serving: tokio::runtime::Runtime,
}

impl Presenter {
    fn start() -> Presenter {
        let (on, now) = watch::channel(Some(0));
        let slides = Arc::new(Mutex::new(["Narodil sa Kristus Pán", "Radujme sa!", ""]));
        let texts = slides.clone();
        let shown = move |on: usize| {
            json!({
                "layout": { "code": "worship-snv" },
                "presentationId": "p", "presentationName": "163 Koleda",
                "libraryName": "NEW LEVEL", "songNumber": "163",
                "currentSlideId": on.to_string(),
                "current": { "main": texts.lock().unwrap()[on] },
            })
        };
        let texts = slides.clone();
        let whole = move || {
            let texts = *texts.lock().unwrap();
            let slides = texts.iter().enumerate().map(|(i, text)| {
                json!({ "id": i.to_string(), "content": { "main": { "value": text } } })
            });
            let slides: Vec<Value> = slides.collect();
            Json(json!({
                "libraryName": "NEW LEVEL",
                "presentation": { "id": "p", "name": "163 Koleda", "slides": slides },
            }))
        };
        let (first, snapshot) = (now.clone(), shown.clone());
        let live = move |socket: WebSocketUpgrade| async move {
            socket.on_upgrade(move |mut socket| async move {
                let mut now = now.clone();
                loop {
                    let on = *now.borrow_and_update();
                    // Going away closes the socket.
                    let Some(on) = on else { return };
                    let mut event = json!({ "type": "stage", "snapshot": shown(on) });
                    // The same slide until another one is on, and signs of life meanwhile.
                    loop {
                        let message = Message::Text(event.to_string().into());
                        if socket.send(message).await.is_err() {
                            return;
                        }
                        let pause = Duration::from_millis(1500);
                        match tokio::time::timeout(pause, now.changed()).await {
                            Ok(Ok(())) => break,
                            Ok(Err(_)) => return,
                            Err(_) => event = json!({ "type": "heartbeat" }),
                        }
                    }
                }
            })
        };
        let pages = axum::Router::new()
            .route("/live/ws", get(live))
            .route(
                "/stage/snapshot",
                get(async move || {
                    let on = *first.borrow();
                    on.map(|on| Json(snapshot(on)))
                        .ok_or(StatusCode::SERVICE_UNAVAILABLE)
                }),
            )
            .route("/presentations/p", get(async move || whole()));
        let serving = tokio::runtime::Runtime::new().unwrap();
        let listener = serving
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        serving.spawn(async move { axum::serve(listener, pages).await.unwrap() });
        Presenter {
            on,
            slides,
            address,
            _serving: serving,
        }
    }
}

/// The file of 163 says only how its text looks.
const ONLY_STYLE: &str = "number = 163\ntitle = \"Koleda\"\nbpm = 90\n[style]\nsize = 0.5\n";

#[test]
fn a_slide_of_presenter_is_on_and_stays_when_presenter_goes() {
    let presenter = Presenter::start();
    let root = Root::with_songs("presenter");
    root.write("songs/163.toml", ONLY_STYLE);
    let mut config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    config += &format!("\n[presenter]\nurl = \"{}\"\n", presenter.address);
    root.write("config.toml", &config);
    let mut service = root.start();

    let first = service.until(showing("Narodil sa Kristus Pán"));
    assert_eq!(first.engine.lead, Lead::Presenter);
    assert_eq!(first.engine.song.as_deref(), Some("163 Koleda"));
    assert_eq!(first.songs.texts, ["163 Koleda"]);
    assert_eq!(first.presenter.state, PresenterState::Connected);
    assert_eq!(first.presenter.presentation.as_deref(), Some("163 Koleda"));

    presenter.on.send(Some(1)).unwrap();
    service.until(showing("Radujme sa!"));
    presenter.on.send(Some(2)).unwrap();
    service.until(|s| s.engine.showing.is_empty());

    // Somebody corrects the slide that is on.
    presenter.slides.lock().unwrap()[2] = "Veseľme sa!";
    presenter.on.send(Some(2)).unwrap();
    service.until(showing("Veseľme sa!"));

    presenter.on.send(None).unwrap();
    let lost = service.until(|s| s.presenter.state == PresenterState::Lost);
    assert!(lost.presenter.error.is_some());
    assert_eq!(lost.engine.showing, ["Veseľme sa!"], "what is on stays");

    // It is there again after a while, with another slide.
    presenter.on.send(Some(1)).unwrap();
    let again = service.until(showing("Radujme sa!"));
    assert_eq!(again.presenter.error, None);

    let recorded = std::fs::read_dir(root.path.join("logs")).unwrap();
    let recorded = recorded.map(|file| file.unwrap().path());
    let mut recorded = recorded.filter(|path| path.to_str().unwrap().contains("notes."));
    let recorded = std::fs::read_to_string(recorded.next().unwrap()).unwrap();
    for line in [" text 163 Radujme sa!\n", " text 163\n"] {
        assert!(recorded.contains(line), "{line}: {recorded}");
    }
}

#[test]
fn after_a_restart_the_slide_that_was_on_goes_on() {
    let presenter = Presenter::start();
    presenter.on.send(None).unwrap();
    let root = Root::with_songs("resume-slide");
    let mut config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    config += &format!("\n[presenter]\nurl = \"{}\"\n", presenter.address);
    root.write("config.toml", &config);
    recorded(&root, &[(20, "text 163 Narodil sa Kristus Pán")]);
    let mut service = root.start();
    let known = service.until(showing("Narodil sa Kristus Pán"));
    assert_eq!(known.engine.lead, Lead::Presenter);
    assert_eq!(known.engine.song.as_deref(), Some("163 (záznam)"));
    // Presenter tells all of it now. What is on stays on while that is prepared.
    presenter.on.send(Some(0)).unwrap();
    let told = service.until(|s| s.engine.song.as_deref() == Some("163 Koleda"));
    assert_eq!(told.engine.showing, ["Narodil sa Kristus Pán"]);
    let log = logged(&root.path, "the song is on");
    let changes = log.lines().filter(|l| l.contains("the song is on"));
    for change in changes {
        assert!(change.contains("empty_pictures=0"), "{change}");
    }
    presenter.on.send(Some(1)).unwrap();
    service.until(showing("Radujme sa!"));
}

#[test]
fn slides_and_notes_of_a_file_are_played_together() {
    let root = Root::with_songs("slides");
    root.write("songs/163.toml", ONLY_STYLE);
    let mut service = root.replay(
        "0   text 163 Nesiem vám noviny\n\
         3   text oznam Vitajte\\nmedzi nami\n\
         6   deck 6             # a song with phrases of its own\n\
         6   main 1\n\
         7   text 163 Nesiem vám noviny\n\
         9   text 900 Haj\n\
         9   second 2\n",
    );
    let slide = service.until(showing("Nesiem vám noviny"));
    assert_eq!(slide.engine.lead, Lead::Presenter);
    assert_eq!(slide.engine.song.as_deref(), Some("163 (záznam)"));
    let of_file = |s: &Status| s.engine.tempo.map(|tempo| tempo.file);
    assert_eq!(of_file(&slide), Some(Some(90.0)));
    assert_eq!(slide.presenter.state, PresenterState::Off);
    let foreign = service.until(showing("Vitajte\nmedzi nami"));
    assert_eq!(foreign.engine.song.as_deref(), Some("oznam (záznam)"));
    assert_eq!(of_file(&foreign), Some(None), "it has no file");
    let notes = service.until(showing("Narodil sa Kristus Pán"));
    assert_eq!(notes.engine.lead, Lead::Notes);
    // A stray slide of another song changes nothing, and that of this song is not shown: it has
    // phrases of its own.
    let last = service.until(|s| s.engine.showing != ["Narodil sa Kristus Pán"]);
    assert_eq!(last.engine.showing, ["Veseľme sa!"]);
    assert_eq!(last.engine.song.as_deref(), Some("900 Koleda"));
    let log = log_of(&root.path);
    let changes = log.lines().filter(|l| l.contains("the song is on"));
    for change in changes {
        assert!(change.contains("empty_pictures=0"), "{change}");
    }
}

#[test]
fn a_song_can_be_changed_while_it_is_on() {
    let root = Root::with_songs("edit");
    let mut service = root.replay("0 deck 6\n0 main 3\n");
    service.until(|s| s.engine.showing == ["Radujme sa!"]);
    root.write("songs/900.toml", "number = 900");
    let broken = service.until(|s| !s.songs.broken.is_empty());
    assert!(broken.songs.broken[0].contains("900.toml"), "{broken:?}");
    assert_eq!(broken.engine.showing, ["Radujme sa!"], "the last good one");
    root.write(
        "songs/900.toml",
        &CAROL.replace("Radujme sa!", "Radujme sa, veseľme sa!"),
    );
    let changed = service.until(|s| s.engine.showing == ["Radujme sa, veseľme sa!"]);
    assert!(changed.songs.broken.is_empty());
}

#[test]
fn an_ai_changes_the_song_on_the_wall_and_a_page_of_a_stranger_does_not() {
    let root = Root::with_songs("mcp");
    let mut service = root.replay("0 deck 6\n0 main 3\n");
    service.until(showing("Radujme sa!"));
    let write = |text: &str| {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "write_song",
                "arguments": { "toml": CAROL.replace("Radujme sa!", text) },
            },
        })
    };
    // A browser says from where a page is; also when the page took the name of this address.
    for origin in ["http://example.com", "http://x"] {
        let origin = format!("Origin: {origin}\r\n");
        let (head, _) = service.ask(&origin, &write("Cudzie"));
        assert!(head.starts_with("http/1.1 403"), "{head}");
    }
    let (head, body) = service.ask("", &write("Veseľme sa všetci!"));
    assert!(head.starts_with("http/1.1 200"), "{head} {body}");
    assert!(body.contains("Saved as "), "{body}");
    service.until(showing("Veseľme sa všetci!"));
    let songs = std::fs::read_dir(root.path.join("songs")).unwrap();
    assert_eq!(songs.count(), 3, "two songs and the version before");
}

/// Through a tunnel the page is read from the internet, under a public name.
#[test]
fn under_a_public_name_there_are_pages_but_no_tools_for_an_ai() {
    let root = Root::new("public");
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    // Nobody can show a certificate here, and the tunnel does not need one.
    let port = https::other_free_port(root.port);
    let tls = format!("[tls]\nname = \"songs.example.com\"\nport = {port}");
    root.write("config.toml", &format!("{config}\n{tls}"));
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let ask = |method: &str, path: &str, host: &str| {
        let mut connection = TcpStream::connect(("127.0.0.1", service.port)).unwrap();
        connection.set_read_timeout(Some(PATIENCE)).unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\
             Content-Length: 0\r\n\r\n"
        );
        connection.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        answer.split(' ').nth(1).unwrap().to_string()
    };
    for method in ["GET", "POST", "DELETE", "OPTIONS"] {
        assert_eq!(ask(method, "/mcp", "songs.example.com"), "404", "{method}");
        assert_eq!(ask(method, "/mcp", "songs.example.com:8940"), "404");
        assert_ne!(ask(method, "/mcp", "songs.lan:8940"), "404", "{method}");
    }
    for page in ["/", "/prepare", "/api/status"] {
        assert_eq!(ask("GET", page, "songs.example.com"), "200", "{page}");
        assert_eq!(ask("GET", page, "songs.example.org"), "421", "{page}");
    }
}

#[test]
fn without_the_port_it_draws_and_says_what_is_missing() {
    let root = Root::new("no-port");
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0 && s.midi.state == MidiState::Missing);
    assert!(status.midi.error.is_some());
    assert_eq!(status.midi.port.as_deref(), Some("no-port-here"));
    assert_eq!(status.health(), Health::Bad);
    service.until(|s| s.engine.pictures > status.engine.pictures);
    assert!(log_of(&root.path).contains("no notes can come"));
}

#[test]
fn without_the_notes_neither_the_port_nor_the_computer_with_ableton_is_missing() {
    let root = Root::new("no-notes");
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    // Nobody is at that port.
    let midi = "listen = false\nfrom = \"127.0.0.1:9\"";
    root.write("config.toml", &format!("{config}\n{midi}\n"));
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 120);
    assert_eq!(
        (status.midi.state, status.midi.port, status.midi.link),
        (MidiState::Off, None, None)
    );
    let (_, body) = service.get("/api/status").unwrap();
    let status: Value = serde_json::from_str(&body).unwrap();
    let problems = status["problems"].to_string();
    assert!(
        !problems.contains("MIDI") && !problems.contains("Ableton"),
        "{problems}"
    );
    assert!(!log_of(&root.path).contains("no notes can come"));
}

#[test]
fn the_check_of_the_rig_reads_whether_the_computer_with_ableton_is_there() {
    let computer = TcpListener::bind("127.0.0.1:0").unwrap();
    let from = computer.local_addr().unwrap();
    let root = Root::new("link");
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    let machine = "[machine]\nname = \"songs\"\naddresses = [\"10.0.0.7\"]";
    root.write(
        "config.toml",
        &format!("{config}\nfrom = \"{from}\"\n{machine}"),
    );
    let mut service = root.start();
    let state = |s: &Status| s.midi.link.as_ref().map(|link| link.state);
    service.until(|s| s.engine.pictures > 0 && state(s) == Some(LinkState::Down));

    let answer = |service: &Service| -> Value {
        let (head, body) = service.get("/api/status").unwrap();
        assert!(head.starts_with("http/1.1 200"), "{head}");
        serde_json::from_str(&body).unwrap()
    };
    let told = |answer: &Value| {
        let problems = answer["problems"].as_array().unwrap().clone();
        let about = |text: &&Value| text.as_str().unwrap().contains("Počítač s Abletonom");
        problems.iter().filter(about).count()
    };
    let down = answer(&service);
    assert_eq!(
        (&down["app"], &down["contract"]),
        (&json!("wall-songs"), &json!(2))
    );
    assert_eq!(down["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(down["machine"]["name"], "songs");
    assert_eq!((&down["health"], told(&down)), (&json!("bad"), 1));

    let caller = TcpStream::connect(from).unwrap();
    service.until(|s| state(s) == Some(LinkState::Up));
    let up = answer(&service);
    // There is no NDI here, so it stays bad; but nobody complains about the computer any more.
    assert_eq!((&up["health"], told(&up)), (&json!("bad"), 0));
    assert_eq!(up["run_id"], down["run_id"]);
    drop((caller, computer));
    service.until(|s| state(s) == Some(LinkState::Down));
    assert!(log_of(&root.path).contains("is not connected"));
}

#[test]
fn the_sound_comes_from_the_other_program_and_the_drawing_never_waits_for_it() {
    let root = Root::new("sound");
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    let mut service = root.start();
    service.until(|s| s.sound.state == SoundState::Unset);
    // The ears take a change over while they run, so the service follows it as well.
    let sound = "[sound]\ndevice = \"wall\"\ninterface = \"no such card\"";
    root.write("config.toml", &format!("{config}\n{sound}"));
    let missing = service.until(|s| s.sound.state == SoundState::Missing);
    let drawn = service.until(|s| s.engine.pictures > missing.engine.pictures);
    assert_eq!(drawn.sound.level, 0.0);

    let ears = UdpSocket::bind("127.0.0.1:0").unwrap();
    ears.set_nonblocking(true).unwrap();
    let tell = |level| {
        let sound = Sound {
            level,
            ..Sound::SILENCE
        };
        let message = ws_wire::Message {
            state: State::Hearing,
            device: Some("wall".into()),
            sound: Some((clock::now(), sound)),
            tape: None,
            own: Some(Own {
                connected: true,
                drives: true,
                sounded: None,
            }),
        };
        let to = ("127.0.0.1", root.port);
        ears.send_to(&message.write(), to).unwrap();
    };
    let end = Instant::now() + PATIENCE;
    let heard = loop {
        // Every message is new for a while only, so they go on like those of the real program.
        for _ in 0..20 {
            tell(0.625);
            std::thread::sleep(Duration::from_millis(5));
        }
        let status = service.status().unwrap();
        if status.sound.level > 0.0 {
            break status;
        }
        assert!(Instant::now() < end, "still {status:?}");
    };
    assert_eq!(heard.sound.level, 0.625);
    assert_eq!(heard.sound.state, SoundState::Hearing);
    assert_eq!(heard.sound.source.as_deref(), Some("wall"));
    let own = heard.sound.own.map(|own| (own.connected, own.drives));
    assert_eq!(own, Some((true, true)));
    // They have to know the song. Here is no AbleSet that could tell it.
    let mut bytes = [0; 100];
    let length = ears.recv(&mut bytes).unwrap();
    let playing = Playing::read(&bytes[..length]);
    assert_eq!(playing, Some(Playing::default()));

    let gone = service.until(|s| s.sound.state == SoundState::Missing && s.sound.level == 0.0);
    service.until(|s| s.engine.pictures > gone.engine.pictures);
    root.write("config.toml", &config);
    service.until(|s| s.sound.state == SoundState::Unset);
    root.write("config.toml", "nonsense");
    service.until(|s| s.sound.state == SoundState::Missing);
    let log = log_of(&root.path);
    assert!(log.contains("state=Hearing"), "{log}");
    assert!(!log.contains("is lost"), "silence is no failure: {log}");
}

#[test]
fn a_replay_says_that_its_sound_is_not_the_band() {
    let root = Root::with_songs("made-up");
    let mut service = root.replay("0 deck 6\n0 main 1\n");
    service.until(|s| s.sound.state == SoundState::MadeUp);
}

#[test]
fn the_ports_are_listed_or_the_reason_is_told() {
    let run = Command::new(PROGRAM).arg("ports").output().unwrap();
    let said = String::from_utf8(run.stderr).unwrap();
    assert_eq!(run.status.success(), said.is_empty(), "{said}");
}

#[test]
fn a_broken_configuration_still_has_a_page_that_tells_it() {
    // The usual port may be taken on a developer's machine, so the file is broken only after the
    // start: the engine reads it again when it starts again.
    let root = Root::new("config");
    root.write(
        "config.toml",
        &format!("port = {}\ntheme = \"gone.toml\"", root.port),
    );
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
    // A page is open, as nearly always. Its connection holds on to everything the page can reach.
    let mut page = TcpStream::connect(("127.0.0.1", service.port)).unwrap();
    page.set_read_timeout(Some(PATIENCE)).unwrap();
    write!(page, "GET /api/status HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    page.read_exact(&mut [0; 15]).unwrap();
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
    // Each address of the page is the same file, and a browser that has it does not get it again.
    let mark = |head: &str| {
        let mark = head.lines().find_map(|line| line.strip_prefix("etag: "));
        mark.expect(head).to_string()
    };
    let known = mark(&head);
    for address in ["/live", "/prepare", "/prepare/900"] {
        let (head, _) = service.get(address).unwrap();
        assert!(head.starts_with("http/1.1 200"), "{address}: {head}");
        assert_eq!(mark(&head), known, "{address}");
        let again = format!("{address} HTTP/1.1\r\nIf-None-Match: {known}\r\nX-Rest:");
        let (head, body) = service.get(&again).unwrap();
        assert!(head.starts_with("http/1.1 304"), "{address}: {head}");
        assert_eq!(body, "", "{address}");
    }
    let (head, _) = service.get("/icon.svg").unwrap();
    assert!(head.contains("image/svg+xml"), "{head}");
    // The look has a sum of its content in its name.
    let look = body.split('"').find(|part| part.ends_with(".css"));
    let (head, _) = service.get(look.expect("the look of the page")).unwrap();
    assert!(
        head.contains("text/css") && head.contains("immutable"),
        "{head}"
    );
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
        let text = message.to_text().unwrap();
        let status: Status = serde_json::from_str(text).unwrap();
        pictures.push(status.engine.pictures);
        // It is the same as the answer to one question.
        let report: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(
            (&report["app"], &report["health"]),
            (&"wall-songs".into(), &"bad".into())
        );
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
fn a_still_follows_the_sound_of_a_file() {
    let root = Root::new("still-sound");
    root.write(
        "song.toml",
        "number = 7\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\n\
         text = \"Radujme sa!\"\nmotion = \"breathe\"",
    );
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let sound = root.path.join("band.wav");
    let mut file = hound::WavWriter::create(&sound, spec).unwrap();
    // One second of silence and one of a deep tone, on both channels.
    for i in 0..2 * 44_100 {
        let wave = (f64::from(i) / 44_100.0 * 60.0 * std::f64::consts::TAU).sin();
        let sample = if i < 44_100 {
            0
        } else {
            (wave * 16_000.0) as i16
        };
        file.write_sample(sample).unwrap();
        file.write_sample(sample).unwrap();
    }
    file.finalize().unwrap();
    let still = |at: &str, sound: Option<&Path>| {
        let out = root.path.join("a.png");
        let mut run = Command::new(PROGRAM);
        run.args(["still", "--at", at, "--out"]).arg(&out);
        run.arg("--root").arg(&root.path);
        if let Some(sound) = sound {
            run.arg("--sound").arg(sound);
        }
        let done = run.output().unwrap();
        let picture = done.status.success().then(|| std::fs::read(out).unwrap());
        picture.ok_or(String::from_utf8(done.stderr).unwrap())
    };
    let [silence, tone] = ["0.5", "1.5"].map(|at| still(at, Some(&sound)).unwrap());
    assert!(tone != silence, "the text follows the deep tone");
    let drum = still("1.5", None).unwrap();
    assert!(drum != tone && drum != silence, "the made-up drum");
    let error = still("1.5", Some(Path::new("/nowhere.wav"))).unwrap_err();
    assert!(error.starts_with("/nowhere.wav: "), "{error}");
}

/// One picture of `CAROL` without its second track, by itself or as the notes lead it.
fn still(root: &Root, notes: Option<&str>, at: &str) -> Vec<u8> {
    // By itself a song plays both tracks at once; with one track both ways can be compared.
    let song = CAROL.split("[[second]]").next().unwrap();
    root.write("song.toml", song);
    root.write("songs/900.toml", song);
    let out = root.path.join("a.png");
    let mut run = Command::new(PROGRAM);
    run.args(["still", "--at", at, "--out"]).arg(&out);
    run.arg("--root").arg(&root.path);
    if let Some(notes) = notes {
        root.write("notes.txt", notes);
        run.arg("--notes").arg(root.path.join("notes.txt"));
    }
    let done = run.output().unwrap();
    assert!(done.status.success(), "{done:?}");
    std::fs::read(out).unwrap()
}

// Pictures are compared with `==`, because `assert_eq!` would print all of their bytes.

#[test]
fn a_recorded_run_is_drawn_again_exactly() {
    let root = Root::with_songs("again");
    // As wall-songs records it: the song's note, a phrase, its key released, another phrase.
    let recorded = "2026-12-22T18:02:11.1045123Z 12 4 100  # deck 6\n\
                    2026-12-22T18:02:14.6045123Z 14 0 90  # main 1\n\
                    2026-12-22T18:02:14.9045123Z 14 0 0\n\
                    2026-12-22T18:02:19.6045123Z 14 2 90  # main 3\n";
    // The first phrase plays by itself from the start of the song.
    let by_itself = still(&root, None, "0.25");
    let by_note = still(&root, Some(recorded), "3.75");
    assert!(by_note == by_itself, "a quarter of a second after its note");
    let later = still(&root, Some(recorded), "3.8");
    assert!(later != by_itself, "it moves");
    let before = still(&root, Some(recorded), "3.4");
    assert!(before != by_itself, "before the first phrase");
}

#[test]
fn a_slide_is_drawn_like_a_phrase_with_its_text() {
    let root = Root::with_songs("slide");
    // 900 has phrases of its own, so its text comes from Presenter only under another number.
    let song = "number = 163\ntitle = \"Koleda\"\nbpm = 120\nmotion = [\"rise\", \"leave\"]\n";
    root.write("songs/163.toml", song);
    let slides = "0 text 163 Narodil sa Kristus Pán\n10 text 163 Radujme sa!\n20 text 163\n";
    let phrases = "0 deck 6\n0 main 1\n10 main 3\n";
    for at in ["0.25", "9", "12"] {
        let slide = still(&root, Some(slides), at);
        assert!(slide == still(&root, Some(phrases), at), "at {at}");
    }
    let empty = still(&root, Some("0 deck 6"), "1");
    assert!(still(&root, Some(slides), "20.1") != empty, "it is leaving");
    assert!(still(&root, Some(slides), "20.2") == empty);
}

#[test]
fn a_phrase_without_a_length_stays_until_the_next_one() {
    let root = Root::with_songs("stays");
    let nothing = still(&root, Some("0 deck 6"), "600");
    // Its motions are "rise" and "leave"; without an end there is nothing to leave at.
    let long = still(&root, Some("0 deck 6\n0 main 3"), "600");
    assert!(long != nothing, "it is still there");
    let minute = still(&root, Some("0 deck 6\n0 main 3"), "60");
    assert!(minute == long, "it does not change");
}

#[test]
fn the_version_is_one_plain_line() {
    let said = Command::new(PROGRAM).arg("--version").output().unwrap();
    assert!(said.status.success());
    let version = format!("{}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(String::from_utf8(said.stdout).unwrap(), version);
}

#[test]
fn the_operator_leads_a_song_by_taps() {
    let root = Root::with_songs("taps");
    // The song has phrases and slides; nothing of it is on yet.
    let mut service = root.replay("0 deck 6\n0 text 900 Nesiem vám noviny\n0 text 900\n");
    service.until(|s| s.midi.state == MidiState::Ended && s.engine.lead == Lead::Notes);
    let live = service.until_live(|live| live.both);
    assert_eq!(live.title.as_deref(), Some("900 Koleda"));
    assert_eq!(live.source, Some(Source::Notes));
    assert_eq!((live.lines.len(), live.next), (3, Some(0)));

    let song = || "900".to_string();
    let line = |place| Tap::Line {
        song: song(),
        place,
    };
    service.tap(&line(Place::Main(1)));
    service.until(showing("Narodil sa Kristus Pán"));
    let live = service.until_live(|live| live.on == [0]);
    assert_eq!(live.next, Some(1));

    service.tap(&Tap::Hide(true));
    service.until(|s| s.engine.showing.is_empty());
    service.tap(&line(Place::Second(2)));
    service.until(showing("Veseľme sa!"));

    // The other text of the same song.
    let source = Source::Presenter;
    service.tap(&Tap::Source {
        song: song(),
        source,
    });
    service.until(|s| s.engine.lead == Lead::Presenter);
    let live = service.until_live(|live| live.source == Some(source));
    let slide = live.lines[0].place.clone();
    assert_eq!(live.lines[0].text, "Nesiem vám noviny");
    service.tap(&line(slide));
    service.until(showing("Nesiem vám noviny"));
    service.live_during(|| service.tap(&Tap::Black(true)), |live| live.black);
    service.until(|s| s.engine.showing.is_empty());
    service.tap(&Tap::Black(false));
    service.until(showing("Nesiem vám noviny"));
    service.until_live(|live| !live.black);

    // The song that was on the page is gone.
    let late = Tap::Line {
        song: "901".into(),
        place: Place::Main(1),
    };
    let late = serde_json::to_string(&late).unwrap();
    let (answer, why) = service.post("/api/live/tap", "application/json", &late);
    assert!(
        answer.contains("409") && why.contains("901"),
        "{answer} {why}"
    );
    // A page of somebody else can only send a form or a plain text.
    let (answer, _) = service.post("/api/live/tap", "text/plain", "{\"black\":true}");
    assert!(answer.contains("415"), "{answer}");
    assert!(!service.live().black);
    // Nothing of a preview is kept.
    service.tap(&Tap::Type {
        song: None,
        name: Some("Silno".into()),
    });
    let log = || log_of(&root.path);
    let end = Instant::now() + PATIENCE;
    while !log().contains("Silno") {
        assert!(Instant::now() < end, "the tap is not in the log");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!root.path.join("live.toml").exists());
}

#[test]
fn the_type_of_animation_stays_chosen_after_a_restart() {
    let root = Root::with_songs("types");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let before = service.until_live(|live| live.kind.is_some());
    let kind = |live: &Live| (live.kind.clone().unwrap(), live.chosen_by);
    assert_eq!(kind(&before), ("Pokojne".into(), ChosenBy::Nobody));
    assert_eq!(before.types.len(), 6);
    assert!(before.theme.contains("[style]"));
    let name = Some("Silno".to_string());
    service.tap(&Tap::Type { song: None, name });
    let chosen = ("Silno".to_string(), ChosenBy::All);
    let kept = root.path.join("live.toml");
    service.until_live(|live| live.chosen_by == ChosenBy::All && kept.exists());
    drop(service);
    // It is recorded like a note.
    let recorded = log_of(&root.path);
    assert!(recorded.contains("Z tap type all Silno\n"), "{recorded}");

    let mut again = root.start();
    again.until(|s| s.engine.pictures > 0);
    assert_eq!(kind(&again.until_live(|live| live.kind.is_some())), chosen);
}
