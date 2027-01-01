//! Off and on, and the settings, asked the way dcontroller asks them.

use super::*;
use std::time::SystemTime;
use ws_api::PowerState;

pub struct Answer {
    pub code: u16,
    head: String,
    pub body: Value,
}

impl Answer {
    fn tag(&self) -> &str {
        let tag = self
            .head
            .lines()
            .find_map(|line| line.strip_prefix("etag: "));
        tag.unwrap_or_else(|| panic!("no tag: {}", self.head))
    }

    /// Why it was refused.
    pub fn error(&self, code: u16) -> &str {
        assert_eq!(self.code, code, "{}", self.body);
        self.body["error"].as_str().unwrap()
    }
}

pub fn ask(service: &Service, method: &str, path: &str, more: &str, body: &str) -> Answer {
    let mut connection = TcpStream::connect(("127.0.0.1", service.port)).unwrap();
    connection.set_read_timeout(Some(PATIENCE)).unwrap();
    write!(
        connection,
        "{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n{more}\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    connection.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").expect("an HTTP answer");
    Answer {
        code: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.to_lowercase(),
        body: serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}")),
    }
}

fn read(service: &Service, path: &str) -> Answer {
    let answer = ask(service, "GET", path, "", "");
    assert_eq!(answer.code, 200, "{}", answer.body);
    answer
}

fn switch(service: &Service, to: &str) -> Answer {
    let body = json!({ "state": to }).to_string();
    ask(service, "PUT", "/api/state", "", &body)
}

fn configure(service: &Service, tag: &str, body: &Value) -> Answer {
    let more = format!("If-Match: {tag}\r\n");
    ask(service, "PUT", "/api/config", &more, &body.to_string())
}

/// Whether the service listens to the ears: then nobody else can have the port.
fn hears(root: &Root) -> bool {
    UdpSocket::bind(("127.0.0.1", root.port)).is_err()
}

/// The names of the threads of the program that work only while it is on.
#[cfg(target_os = "linux")]
fn workers(service: &Service) -> Vec<String> {
    let threads = std::fs::read_dir(format!("/proc/{}/task", service.child.id())).unwrap();
    let mut names: Vec<String> = threads
        .filter_map(|thread| std::fs::read_to_string(thread.ok()?.path().join("comm")).ok())
        .map(|name| name.trim().to_string())
        .filter(|name| {
            !["wall-songs", "tokio", "log", "guard"]
                .iter()
                .any(|n| name.starts_with(n))
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[test]
fn off_gives_everything_back_and_lasts_over_a_restart() {
    let root = Root::with_songs("off");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    assert!(hears(&root));
    #[cfg(target_os = "linux")]
    assert!(workers(&service).iter().any(|name| name == "engine"));
    let draw = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "draw_phrase", "arguments": { "song": 900, "phrase": 1, "second": 1 } },
    });
    let (_, drawn) = service.ask("", &draw);
    assert!(drawn.contains("image/png"), "{drawn}");

    let off = switch(&service, "off");
    assert_eq!(off.code, 202);
    for (key, value) in [
        ("state", json!("off")),
        ("switchable", json!(true)),
        ("health", json!("ok")),
        ("problems", json!([])),
    ] {
        assert_eq!(off.body[key], value, "{key}");
    }
    let nothing = |status: &Status| {
        let Status { engine, midi, .. } = status;
        assert_eq!(status.state, PowerState::Off);
        assert_eq!((engine.pictures, engine.adapter.as_ref()), (0, None));
        assert_eq!(midi.state, MidiState::default());
    };
    nothing(&service.status().unwrap());
    assert!(!hears(&root));
    // Linux still lists a thread for a moment after whoever waited for its end goes on.
    #[cfg(target_os = "linux")]
    {
        let soon = Instant::now() + Duration::from_secs(1);
        while !workers(&service).is_empty() && Instant::now() < soon {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(workers(&service), [""; 0]);
    }
    // The page is there, but nothing on it can do anything.
    let (tapped, why) = service.post("/api/live/tap", "application/json", r#"{"black":true}"#);
    assert!(
        tapped.contains("409") && why.contains("off"),
        "{tapped} {why}"
    );
    let (_, refused) = service.ask("", &draw);
    assert!(refused.contains("wall-songs is off"), "{refused}");
    assert_eq!(switch(&service, "off").code, 202, "it is off already");
    // What the program had not written yet would be lost with it.
    let told = |state: &str| format!("wall-songs is switched state=\"{state}\" from=127.0.0.1:");
    counted(&root, &told("off"), 2);
    let error = switch(&service, "sleeping");
    assert!(error.error(400).starts_with("state: "), "{}", error.body);
    drop(service);

    let mut service = root.start();
    nothing(&service.until(|_| true));
    assert!(!hears(&root));
    let on = switch(&service, "on");
    assert_eq!((on.code, &on.body["state"]), (202, &json!("on")));
    let pictures = service.until(|s| s.engine.pictures > 0).engine.pictures;
    assert!(hears(&root));
    assert_eq!(switch(&service, "on").code, 202);
    let still = service.status().unwrap().engine.pictures;
    assert!(still >= pictures, "it is not started again: {still}");
    counted(&root, &told("on"), 2);
}

#[test]
fn a_state_that_cannot_be_read_is_on() {
    let root = Root::new("state");
    root.write("state.json", "off");
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.state, PowerState::On);
    counted(&root, "it is on error=\"state.json: state: ", 1);
}

#[test]
fn a_change_that_does_not_start_is_tried_again() {
    let root = Root::new("again-and-again");
    let written = with_remarks(&root);
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    assert_eq!(switch(&service, "off").code, 202);
    // The notes of the band cannot be recorded where a folder is.
    let logs = std::fs::read_dir(root.path.join("logs")).unwrap();
    let notes = logs.map(|file| file.unwrap().path()).find(|path| {
        let name = path.file_name().unwrap().to_string_lossy();
        name.starts_with("notes.")
    });
    let notes = notes.unwrap();
    std::fs::remove_file(&notes).unwrap();
    std::fs::create_dir(&notes).unwrap();
    let failed = switch(&service, "on");
    assert!(failed.error(500).contains("logs"), "{}", failed.body);
    let status = service.status().unwrap();
    assert_eq!(status.state, PowerState::On);
    assert_eq!(status.engine.state, EngineState::Failed);
    assert_eq!(status.health(), Health::Bad);
    // It is on, so a change of the settings has to start it, and says that it does not.
    let now = read(&service, "/api/config");
    let mut new = now.body.clone();
    new["fps"] = json!(25);
    let failed = configure(&service, now.tag(), &new);
    assert!(failed.error(500).contains("logs"), "{}", failed.body);
    assert_eq!(file(&root), written.replace("fps = 30", "fps = 25"));

    logged(&root.path, "it still does not start");
    std::fs::remove_dir(&notes).unwrap();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.engine.fps, 25);
    logged(&root.path, "it works again");
}

#[test]
fn a_page_can_do_no_more_than_turn_it_on() {
    let root = Root::new("page");
    let written = with_remarks(&root);
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let page = "Origin: http://songs:8940\r\n";
    let off = r#"{"state":"off"}"#;
    let refused = ask(&service, "PUT", "/api/state", page, off);
    assert!(refused.error(403).contains("only turn it on"));
    let now = read(&service, "/api/config");
    let mut new = now.body.clone();
    new["fps"] = json!(25);
    let page_for = format!("If-Match: *\r\n{page}");
    let refused = ask(&service, "PUT", "/api/config", &page_for, &new.to_string());
    assert!(refused.error(403).contains("only turn it on"));
    assert_eq!(service.status().unwrap().state, PowerState::On);
    assert_eq!(file(&root), written);
    assert_eq!(switch(&service, "off").code, 202);
    let on = ask(&service, "PUT", "/api/state", page, r#"{"state":"on"}"#);
    assert_eq!((on.code, &on.body["state"]), (202, &json!("on")));
}

#[test]
fn the_real_sound_is_recorded_for_as_long_as_it_is_asked() {
    let root = Root::new("record");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let record = |more: &str, body: &str| ask(&service, "PUT", "/api/recording", more, body);
    let refused = record("", r#"{"minutes":5}"#);
    assert!(refused.error(400).contains("`record` in [sound]"));
    let sound = "[sound]\ndevice = \"wall\"\ninterface = \"nowhere\"";
    let text = format!("{}\n{sound}\nrecord = [\"PA\"]", file(&root));
    root.write("config.toml", &text);
    assert_eq!(ws_wire::recording::read(&root.path), Ok(None));
    let seconds = |at: SystemTime| at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    for minutes in [720, 5, 0] {
        let now = seconds(SystemTime::now());
        let answer = record("", &json!({ "minutes": minutes }).to_string());
        assert_eq!(answer.code, 202, "{}", answer.body);
        let until = ws_wire::recording::read(&root.path).unwrap().unwrap();
        assert_eq!(answer.body["until"], seconds(until));
        let from = now + 60 * minutes;
        assert!((from..from + 60).contains(&seconds(until)), "{minutes}");
    }
    let before = ws_wire::recording::read(&root.path);
    assert!(
        record("", r#"{"minutes":721}"#)
            .error(400)
            .contains("at most 720")
    );
    for wrong in ["", "{}", r#"{"minutes":-1}"#, r#"{"minutes":1,"x":2}"#] {
        assert!(record("", wrong).error(400).starts_with("what to record: "));
    }
    let page = record("Origin: http://songs:8940\r\n", r#"{"minutes":5}"#);
    page.error(403);
    assert_eq!(ws_wire::recording::read(&root.path), before);
}

#[test]
fn notes_of_a_file_are_played_again_from_the_beginning() {
    let root = Root::with_songs("again");
    // Whoever plays them wants to see them now.
    root.write("state.json", r#"{"state":"off"}"#);
    let mut service = root.replay("0 deck 6\n0 main 1\n1 main 3\n");
    for _ in 0..2 {
        service.until(|s| s.midi.state == MidiState::Ended);
        service.until(showing("Radujme sa!"));
        assert_eq!(service.status().unwrap().midi.notes, 3);
        assert_eq!(switch(&service, "off").code, 202);
        assert_eq!(
            service.live(),
            Live {
                version: service.live().version,
                ..Live::default()
            }
        );
        assert_eq!(switch(&service, "on").code, 202);
    }
}

/// With what people write around the values. NDI and the port are not there, as everywhere here.
fn with_remarks(root: &Root) -> String {
    let text = format!(
        "# The songs PC\nport = {}\nwidth = 640 # small\nheight = 360\nfps = 30\n\
         song = \"song.toml\"\n\n[ndi]\n# Resolume bridge looks for this name.\n\
         name = \"TEST\"\nruntime = \"no-ndi-here\"\n\n[midi]\nport = \"no-port-here\"\n",
        root.port
    );
    root.write("config.toml", &text);
    text
}

fn file(root: &Root) -> String {
    std::fs::read_to_string(root.path.join("config.toml")).unwrap()
}

#[test]
fn the_settings_are_changed_in_the_file_and_the_picture_follows() {
    let root = Root::new("settings");
    let written = with_remarks(&root);
    let mut service = root.start();
    let pictures = service.until(|s| s.engine.pictures > 0).engine.pictures;
    let now = read(&service, "/api/config");
    assert_eq!(
        (&now.body["version"], &now.body["fps"]),
        (&json!(1), &json!(30))
    );
    assert_eq!(
        now.body["sound"],
        Value::Null,
        "it is there, although nobody wrote it"
    );

    // The sound and the name of the computer are taken over while the picture goes on.
    let mut new = now.body.clone();
    new["sound"] = json!({ "device": "wall", "interface": "no-card-here" });
    new["machine"] = json!({ "name": "songs", "addresses": ["10.0.0.7"] });
    let quiet = configure(&service, now.tag(), &new);
    assert_eq!(quiet.code, 200, "{}", quiet.body);
    let goes_on = service.status().unwrap().engine.pictures;
    assert!(goes_on >= pictures, "it began again: {goes_on}");
    assert_eq!(quiet.body["sound"]["rate"], 96_000);
    assert_ne!(quiet.tag(), now.tag());
    let again = read(&service, "/api/config");
    assert_eq!((again.tag(), &again.body), (quiet.tag(), &quiet.body));
    assert_eq!(
        read(&service, "/api/status").body["machine"],
        new["machine"]
    );
    service.until(|s| s.sound.state == SoundState::Missing);

    let mut new = quiet.body.clone();
    new["width"] = json!(320);
    new["height"] = json!(180);
    let small = configure(&service, quiet.tag(), &new);
    assert_eq!((small.code, &small.body), (200, &new));
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!((status.engine.width, status.engine.height), (320, 180));
    let text = file(&root);
    let expected = written.replace(
        "width = 640 # small\nheight = 360",
        "width = 320 # small\nheight = 180",
    );
    assert!(text.starts_with(&expected), "{text}");
    counted(&root, "the configuration is changed before=", 2);

    // The same again is no change, but it takes over what somebody wrote into the file.
    let same = configure(&service, small.tag(), &new);
    assert_eq!((same.code, same.tag()), (200, small.tag()));
    let by_hand = text.replace("fps = 30", "fps = 20 # by hand");
    root.write("config.toml", &by_hand);
    let read_again = read(&service, "/api/config");
    let same = configure(&service, read_again.tag(), &read_again.body);
    assert_eq!((same.code, same.tag()), (200, read_again.tag()));
    assert_eq!(service.until(|s| s.engine.pictures > 0).engine.fps, 20);
    assert_eq!(file(&root), by_hand);
    counted(&root, "the configuration is changed before=", 2);
    new = same.body.clone();
    let small = same;

    // While it is off, the new values wait.
    assert_eq!(switch(&service, "off").code, 202);
    new["width"] = json!(160);
    let waits = configure(&service, small.tag(), &new);
    assert_eq!(waits.code, 200, "{}", waits.body);
    let off = service.status().unwrap();
    assert_eq!((off.state, off.engine.width), (PowerState::Off, 0));
    assert_eq!(switch(&service, "on").code, 202);
    assert_eq!(service.until(|s| s.engine.pictures > 0).engine.width, 160);
}

#[test]
fn a_change_that_is_refused_changes_nothing() {
    let root = Root::new("refused");
    let written = with_remarks(&root);
    let mut service = root.start();
    let pictures = service.until(|s| s.engine.pictures > 0).engine.pictures;
    let now = read(&service, "/api/config");
    let mut new = now.body.clone();
    new["fps"] = json!(25);
    let blind = ask(&service, "PUT", "/api/config", "", &new.to_string());
    assert!(blind.error(428).starts_with("If-Match"));
    let stale = configure(&service, "\"0000000000000000\"", &new);
    assert!(stale.error(412).contains("has changed"));
    let no_json = ask(
        &service,
        "PUT",
        "/api/config",
        "If-Match: *\r\n",
        "fps = 25",
    );
    assert!(no_json.error(400).contains("no JSON"));
    new["fps"] = json!(0);
    let wrong = configure(&service, now.tag(), &new);
    assert_eq!(wrong.error(400), "fps = 0 is not between 1 and 240");
    assert_eq!(file(&root), written);
    counted(&root, "the configuration is refused why=", 4);
    assert!(service.status().unwrap().engine.pictures >= pictures);

    // A file that somebody broke by hand is not touched either, and nothing starts with it.
    assert_eq!(switch(&service, "off").code, 202);
    root.write("config.toml", "fps = \"many\"");
    let broken = ask(&service, "GET", "/api/config", "", "");
    assert!(broken.error(500).contains("config.toml"));
    new["fps"] = json!(25);
    let broken = configure(&service, now.tag(), &new);
    assert!(broken.error(500).contains("config.toml"));
    assert_eq!(file(&root), "fps = \"many\"");
    let refused = switch(&service, "on");
    assert!(refused.error(400).contains("config.toml"));
    assert_eq!(service.status().unwrap().state, PowerState::Off);
    let kept = std::fs::read_to_string(root.path.join("state.json")).unwrap();
    assert_eq!(kept, r#"{"state":"off"}"#);
}

#[test]
fn a_form_can_be_made_of_the_schema_and_the_sources() {
    let root = Root::new("form");
    std::fs::create_dir(root.path.join("themes")).unwrap();
    root.write("themes/advent.toml", "");
    let mut service = root.start();
    service.until(|_| true);
    let schema = read(&service, "/api/schema");
    assert!(
        schema.head.contains("content-type: application/json"),
        "{}",
        schema.head
    );
    assert_eq!(schema.body["properties"]["theme"]["x-options"], "themes");
    let sources = read(&service, "/api/sources").body;
    assert_eq!(sources["themes"], json!(["themes/advent.toml"]));
    assert!(sources["midi_ports"].is_array() && sources["errors"].is_array());
}
