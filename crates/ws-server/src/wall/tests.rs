use super::*;
use crate::testing::Folder;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message as Said;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

fn told(shows: Show) -> Option<Told> {
    Some(Told {
        shows: Some(shows),
        receivers: [2, 1],
        resolume: Some(true),
        direct: false,
        error: None,
    })
}

/// The wall has wall-songs, and Resolume is off.
fn alone() -> Option<Told> {
    Some(Told {
        resolume: Some(false),
        ..told(Show::WallSongs).unwrap()
    })
}

fn names(texts: &str) -> Option<Names> {
    Some(ws_wire::wall::Sources::default().names(texts.into(), None, None))
}

#[test]
fn the_wall_gets_wall_songs_when_somebody_wants_it_and_it_goes_out_steadily() {
    let wall = Wall::default();
    let start = Instant::now();
    let order = |seconds: f64, goes_out| {
        wall.look(goes_out, start + Duration::from_secs_f64(seconds));
        wall.order.borrow().show
    };
    assert_eq!(order(0.0, true), Show::Resolume);
    assert_eq!(order(20.0, true), Show::Resolume, "nobody wants it");
    let wish = |show, seconds| {
        wall.wish(Wish { show }, start + Duration::from_secs(seconds));
        wall.order.borrow().show
    };
    // It has gone out for long enough before the tap.
    assert_eq!(wish(Show::WallSongs, 21), Show::WallSongs);
    assert_eq!(wish(Show::Resolume, 22), Show::Resolume);
    assert_eq!(wish(Show::WallSongs, 23), Show::WallSongs);
    assert_eq!(order(24.0, true), Show::WallSongs);
    // The first break takes it away, and only a steady stream gets it back.
    assert_eq!(order(25.0, false), Show::Resolume);
    assert_eq!(order(26.0, true), Show::Resolume);
    assert_eq!(order(35.9, true), Show::Resolume);
    assert_eq!(order(35.95, false), Show::Resolume);
    assert_eq!(order(36.0, true), Show::Resolume);
    assert_eq!(order(45.9, true), Show::Resolume);
    assert_eq!(order(46.0, true), Show::WallSongs);
}

#[test]
fn the_page_knows_what_is_wished_for_and_what_is_shown() {
    let wall = Wall::default();
    let start = Instant::now();
    let mut page = wall.page();
    assert_eq!(*page.borrow(), None);
    let wish = Wish {
        show: Show::WallSongs,
    };
    wall.wish(wish, start);
    assert!(!page.has_changed().unwrap(), "there are no sources");
    wall.sources(names("TXT"), Vec::new());
    assert!(page.has_changed().unwrap());
    let now = |page: &mut watch::Receiver<Option<ws_api::Wall>>| {
        page.borrow_and_update().clone().unwrap()
    };
    let expected = ws_api::Wall {
        wish: Show::WallSongs,
        waits: true,
        ours: Some(false),
        ..ws_api::Wall::default()
    };
    assert_eq!(now(&mut page), expected);
    wall.told(told(Show::Resolume));
    let there = now(&mut page);
    assert_eq!(
        (there.shows, there.resolume, there.receivers),
        (Some(Show::Resolume), Some(true), [2, 1])
    );
    assert!(there.waits);
    wall.told(told(Show::Resolume));
    assert!(!page.has_changed().unwrap(), "nothing new");
    wall.look(true, start);
    let begins = now(&mut page);
    assert!(begins.waits && begins.ours == Some(true));
    wall.look(true, start + STEADY);
    assert!(!now(&mut page).waits);
    let error = Some("no NDI".to_string());
    wall.told(Some(Told {
        error: error.clone(),
        ..Told::default()
    }));
    let broken = now(&mut page);
    assert_eq!((broken.shows, broken.error), (None, error));
    wall.told(None);
    assert_eq!(now(&mut page).error, None);
}

/// Another Arena has the computer.
#[tokio::test(start_paused = true)]
async fn without_a_resolume_of_the_songs_the_wall_is_only_for_wall_songs() {
    let wall = Wall::default();
    let start = Instant::now();
    wall.sources(names("TXT"), vec!["arena".into()]);
    wall.wish(
        Wish {
            show: Show::Resolume,
        },
        start,
    );
    let order = || wall.order.borrow().show;
    let page = || wall.page().borrow().clone().unwrap();
    assert!(order() == Show::Resolume && !wall.is_for_us());
    wall.alone(true);
    // Also before the streams go out steadily: there is nobody else.
    assert_eq!(order(), Show::WallSongs);
    for told in [None, alone(), told(Show::Resolume), told(Show::WallSongs)] {
        wall.told(told);
        let page = page();
        let wanted = (Show::WallSongs, false, Start::Never);
        assert_eq!((page.wish, page.waits, page.start), wanted);
        assert_eq!(wall.begins(start), None);
    }
    assert!(wall.is_for_us(), "the songs change the lights");
    assert_eq!(wall.wished().show, Show::WallSongs);
    // The last one said that the wall has wall-songs and that pictures of a Resolume come.
    let before = tokio::time::Instant::now();
    wall.leave().await;
    assert_eq!(before.elapsed(), Duration::ZERO, "it has nowhere to go");
    assert_eq!(order(), Show::WallSongs);

    // The configuration has it again, and so counts what somebody chose.
    wall.alone(false);
    assert!(order() == Show::Resolume && !wall.is_for_us());
    assert_ne!(page().start, Start::Never);
}

#[test]
fn whoever_waits_for_a_program_that_is_off_is_told_so() {
    let wall = Wall::default();
    let start = Instant::now();
    wall.sources(names("TXT"), Vec::new());
    let waits = |show, told| {
        wall.wish(Wish { show }, start);
        wall.told(told);
        wall.page().borrow().as_ref().unwrap().waits
    };
    let (resolume, ours) = (Show::Resolume, Show::WallSongs);
    // The streams of wall-songs begin just now, and nobody else has the wall.
    assert!(!waits(ours, alone()));
    assert!(waits(ours, told(resolume)));
    assert!(waits(ours, None));
    assert!(waits(resolume, alone()));
    assert!(!waits(resolume, told(resolume)));
    assert!(!waits(resolume, told(ours)), "it is on its way");
    // Resolume has just gone, or hangs: the switch takes the wall away from it now.
    let hangs = Some(Told {
        resolume: Some(false),
        ..told(resolume).unwrap()
    });
    assert!(!waits(resolume, hangs.clone()));
    assert!(!waits(ours, hangs));
}

#[test]
fn a_resolume_that_is_off_is_started_once_by_whoever_wants_it() {
    let wall = Wall::default();
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    let program = vec!["arena".to_string(), "x".to_string()];
    let wish = |show| wall.wish(Wish { show }, start);
    let how = |now| {
        wall.look(true, now);
        wall.page().borrow().as_ref().unwrap().start
    };
    wall.told(alone());
    wall.sources(names("TXT"), Vec::new());
    assert_eq!(wall.begins(at(0)), None, "nobody knows how");
    assert_eq!(how(at(0)), Start::ByHand);
    wall.sources(names("TXT"), program.clone());
    assert_eq!(how(at(0)), Start::ByTap);
    wish(Show::WallSongs);
    assert_eq!(wall.begins(at(0)), None, "nobody wants it");
    wish(Show::Resolume);
    for told in [None, told(Show::Resolume), told(Show::WallSongs)] {
        wall.told(told);
        assert_eq!(wall.begins(at(0)), None, "it runs, or nobody can say");
    }
    wall.told(alone());
    assert_eq!(wall.begins(at(0)), Some(program.clone()));
    for seconds in [0, 59] {
        assert_eq!(how(at(seconds)), Start::Now);
        assert_eq!(wall.begins(at(seconds)), None, "it needs its time");
    }
    assert_eq!(how(at(60)), Start::ByTap);
    assert_eq!(wall.begins(at(60)), Some(program.clone()));
    wall.did_not_begin();
    assert_eq!(wall.begins(at(61)), Some(program));
}

#[test]
fn the_wish_lasts_in_a_file() {
    let root = Folder::new("wall-wish");
    assert_eq!(left(&root.0), Ok(Wish::default()));
    for show in [Show::WallSongs, Show::Resolume] {
        keep_wish(&root.0, Wish { show }).unwrap();
        assert_eq!(left(&root.0), Ok(Wish { show }));
    }
    root.write(FILE, "{\"show\":\"arena\"}");
    let nonsense = left(&root.0).unwrap_err();
    std::fs::remove_file(root.0.join(FILE)).unwrap();
    std::fs::create_dir(root.0.join(FILE)).unwrap();
    for error in [
        nonsense,
        left(&root.0).unwrap_err(),
        keep_wish(&root.0, Wish::default()).unwrap_err(),
    ] {
        assert!(error.starts_with("wall.json: "), "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_streams_end_after_the_wall_has_left_them() {
    let wall = Arc::new(Wall::default());
    wall.sources(names("TXT"), Vec::new());
    let start = Instant::now();
    let show = Show::WallSongs;
    wall.wish(Wish { show }, start);
    wall.look(true, start);
    wall.look(true, start + STEADY);
    wall.told(told(show));
    // The switch needs a moment.
    let switch = tokio::spawn({
        let (wall, mut order) = (wall.clone(), wall.order.subscribe());
        async move {
            order
                .wait_for(|order| order.show == Show::Resolume)
                .await
                .unwrap();
            tokio::time::sleep(LEAVE / 2).await;
            wall.told(told(Show::Resolume));
        }
    });
    let before = tokio::time::Instant::now();
    wall.leave().await;
    assert_eq!(before.elapsed(), LEAVE / 2);
    switch.await.unwrap();
    // It is not there any more, or it does nothing.
    wall.leave().await;
    assert_eq!(before.elapsed(), LEAVE / 2, "nothing to wait for");
    wall.told(told(show));
    wall.leave().await;
    assert!(before.elapsed() >= LEAVE + LEAVE / 2);
    for nowhere_to_go in [None, alone()] {
        wall.told(nowhere_to_go);
        let before = tokio::time::Instant::now();
        wall.leave().await;
        assert_eq!(before.elapsed(), Duration::ZERO);
    }
}

/// The part of the service that switches the wall, without an engine.
struct Site {
    board: Arc<Board>,
    root: Folder,
    port: u16,
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

impl Site {
    async fn new(name: &str) -> Site {
        Site::asked_from(name, None).await
    }

    /// Everybody who asks seems to come from there.
    async fn asked_from(name: &str, from: Option<&str>) -> Site {
        let root = Folder::new(name);
        let board = Arc::new(Board::default());
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut web = router(board.clone(), root.0.clone());
        if let Some(from) = from {
            let from: SocketAddr = from.parse().unwrap();
            web = web.layer(axum::Extension(ConnectInfo(from)));
        }
        let web = web.into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, web).await });
        Site { board, root, port }
    }

    /// The number of the answer and what it says.
    async fn choose(&self, body: &Value, more: &str) -> (u16, String) {
        self.ask("PUT /api/wall", body, more).await
    }

    /// The question is on its way, nobody has waited for the answer yet.
    async fn asked(&self, what: &str, body: &Value, more: &str) -> TcpStream {
        let mut connection = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let host = if more.contains("Host: ") {
            ""
        } else {
            "Host: x\r\n"
        };
        let body = body.to_string();
        let length = body.len();
        let question = format!(
            "{what} HTTP/1.1\r\n{host}Connection: close, upgrade\r\n{more}\
             Content-Type: application/json\r\nContent-Length: {length}\r\n\r\n{body}"
        );
        connection.write_all(question.as_bytes()).await.unwrap();
        connection
    }

    async fn ask(&self, what: &str, body: &Value, more: &str) -> (u16, String) {
        let mut connection = self.asked(what, body, more).await;
        let mut answer = String::new();
        connection.read_to_string(&mut answer).await.unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        (
            head.split(' ').nth(1).unwrap().parse().unwrap(),
            body.into(),
        )
    }

    async fn switch(&self) -> Socket {
        let url = format!("ws://127.0.0.1:{}{PATH}", self.port);
        connect_async(url).await.unwrap().0
    }

    fn wall(&self) -> ws_api::Wall {
        self.board.status().wall.unwrap()
    }
}

/// The next order, and how long it took to come.
async fn order(switch: &mut Socket) -> (Show, Duration) {
    let before = Instant::now();
    let said = switch.next().await.unwrap().unwrap();
    let Order { show, names: said } = serde_json::from_str(said.to_text().unwrap()).unwrap();
    assert_eq!(said, names("TXT"), "the switch needs them each time");
    (show, before.elapsed())
}

async fn says(switch: &mut Socket, told: Option<Told>) {
    let text = serde_json::to_string(&told).unwrap();
    switch.send(Said::text(text)).await.unwrap();
}

/// Waits for what comes a moment later.
async fn until(holds: impl Fn() -> bool) {
    let soon = async {
        while !holds() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(Duration::from_secs(5), soon).await.unwrap();
}

#[tokio::test]
async fn a_tap_goes_to_the_switch_and_what_it_shows_comes_back() {
    let site = Site::new("wall-tap").await;
    let ours = json!({ "show": "wall-songs" });
    let (code, why) = site.choose(&ours, "").await;
    assert!(code == 400 && why.contains("[wall]"), "{code} {why}");
    assert_eq!(left(&site.root.0), Ok(Wish::default()), "nothing is kept");

    site.board.wall.sources(names("TXT"), Vec::new());
    let long_ago = Instant::now() - STEADY;
    site.board.wall.look(true, long_ago);
    let mut switch = site.switch().await;
    assert_eq!(order(&mut switch).await.0, Show::Resolume);
    says(&mut switch, told(Show::Resolume)).await;
    until(|| site.wall().shows.is_some()).await;
    // It says the same again, for whoever only wants to know that it is there.
    let (show, after) = order(&mut switch).await;
    assert_eq!(show, Show::Resolume);
    assert!(after > EVERY / 2, "{after:?}");

    let (code, answer) = site.choose(&ours, "").await;
    let answer: ws_api::Wall = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        (code, answer.wish, answer.waits),
        (202, Show::WallSongs, false)
    );
    assert_eq!(order(&mut switch).await.0, Show::WallSongs);
    let show = Show::WallSongs;
    assert_eq!(left(&site.root.0), Ok(Wish { show }));
    says(&mut switch, told(show)).await;
    until(|| site.wall().shows == Some(show)).await;
    assert_eq!(site.wall().receivers, [2, 1]);

    assert!(site.board.texts.enter_spout(Instant::now()));
    site.board.texts.left_spout();
    // Somebody will end the service without asking it: the answer comes once the wall has left.
    let wall_leaves = async {
        while order(&mut switch).await.0 == show {}
        assert_eq!(site.wall().shows, Some(show), "it has not left yet");
        says(&mut switch, told(Show::Resolume)).await;
    };
    let asked = site.ask("POST /api/wall/leave", &ours, "");
    let (leaves, ()) = tokio::join!(asked, wall_leaves);
    assert_eq!(leaves.0, 204);
    for stream in [&site.board.texts, &site.board.behind] {
        assert!(!stream.enter_spout(Instant::now()), "Spout is closed too");
    }
    let wall = site.wall();
    assert_eq!(
        (wall.shows, wall.wish, wall.waits),
        (Some(Show::Resolume), show, true)
    );

    // The switch ends, and one that says nonsense is none.
    drop(switch);
    until(|| site.wall().shows.is_none()).await;
    let mut switch = site.switch().await;
    says(&mut switch, told(show)).await;
    until(|| site.wall().shows.is_some()).await;
    switch.send(Said::text("[]")).await.unwrap();
    until(|| site.wall().shows.is_none()).await;
}

#[tokio::test]
async fn a_switch_that_is_silent_is_none() {
    let site = Site::new("wall-silent").await;
    site.board.wall.sources(names("TXT"), Vec::new());
    let mut switch = site.switch().await;
    says(&mut switch, told(Show::Resolume)).await;
    until(|| site.wall().shows.is_some()).await;
    let said = Instant::now();
    while let Some(Ok(order)) = switch.next().await {
        if order.is_text() {
            assert!(said.elapsed() < SILENCE + 2 * EVERY);
        }
    }
    assert!(said.elapsed() > SILENCE - EVERY);
    until(|| site.wall().shows.is_none()).await;
}

#[tokio::test]
async fn neither_a_foreign_page_nor_another_computer_switches_the_wall() {
    let site = Site::new("wall-foreign").await;
    site.board.wall.sources(names("TXT"), Vec::new());
    let ours = json!({ "show": "wall-songs" });
    let from = "Origin: https://elsewhere.example.org\r\n";
    assert_eq!(site.choose(&ours, from).await.0, 403);
    assert_eq!(site.ask("POST /api/wall/leave", &ours, from).await.0, 403);
    assert_eq!(site.wall().wish, Show::Resolume);
    assert_eq!(site.choose(&ours, "Origin: http://x\r\n").await.0, 202);
    for wrong in [
        json!({}),
        json!({ "show": "x" }),
        json!({ "show": "resolume", "a": 1 }),
    ] {
        assert_eq!(site.choose(&wrong, "").await.0, 422, "{wrong}");
    }
    assert_eq!(site.wall().wish, Show::WallSongs);
    let socket = "Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
                  Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
    let near = Site::asked_from("wall-near", Some("127.0.0.1:9")).await;
    let far = Site::asked_from("wall-far", Some("10.0.0.7:9")).await;
    for (what, more) in [
        ("POST /api/wall/leave", ""),
        (&*format!("GET {PATH}"), socket),
    ] {
        let public = format!("Host: songs.example.org\r\n{more}");
        assert_eq!(far.ask(what, &ours, more).await.0, 403, "{what}");
        assert_eq!(near.ask(what, &ours, &public).await.0, 404, "{what}");
    }
    assert_eq!(near.ask("POST /api/wall/leave", &ours, "").await.0, 204);
    // Whoever holds the tablet is on another computer.
    far.board.wall.sources(names("TXT"), Vec::new());
    assert_eq!(far.choose(&ours, "").await.0, 202);
}

#[tokio::test]
async fn the_wall_follows_a_tap_that_cannot_be_written_down() {
    let site = Site::new("wall-full").await;
    site.board.wall.sources(names("TXT"), Vec::new());
    site.board.wall.look(true, Instant::now() - STEADY);
    let ours = json!({ "show": "wall-songs" });
    assert_eq!(site.choose(&ours, "").await.0, 202);
    assert_eq!(site.board.wall.order.borrow().show, Show::WallSongs);
    std::fs::remove_file(site.root.0.join(FILE)).unwrap();
    std::fs::create_dir_all(site.root.0.join(FILE).join("x")).unwrap();
    let (code, why) = site.choose(&json!({ "show": "resolume" }), "").await;
    assert!(
        code == 500 && why.contains("not after a restart"),
        "{code} {why}"
    );
    assert_eq!(site.board.wall.order.borrow().show, Show::Resolume);
}

/// A program that writes a line into this file.
fn writes(file: &Path) -> Vec<String> {
    let line = format!("echo x>>{}", file.display());
    let shell = match cfg!(windows) {
        true => ["cmd", "/C"],
        false => ["sh", "-c"],
    };
    [shell[0], shell[1], &line].map(Into::into).into()
}

#[tokio::test]
async fn a_tap_on_resolume_starts_it_when_it_is_off() {
    let site = Site::new("wall-start").await;
    let ran = site.root.0.join("ran");
    let runs = || std::fs::read_to_string(&ran).map_or(0, |text| text.lines().count());
    let nothing = vec!["wall-songs-no-such-program".to_string()];
    site.board.wall.sources(names("TXT"), nothing);
    site.board.wall.told(alone());
    let tap = async |show: &str| site.choose(&json!({ "show": show }), "").await;
    // It cannot be started: that is told, and the wish is kept all the same.
    let (code, why) = tap("resolume").await;
    assert!(
        code == 500 && why.contains("does not start"),
        "{code} {why}"
    );
    let show = Show::Resolume;
    assert_eq!(left(&site.root.0), Ok(Wish { show }));

    site.board.wall.sources(names("TXT"), writes(&ran));
    assert_eq!(tap("wall-songs").await.0, 202);
    let (code, answer) = tap("resolume").await;
    let answer: ws_api::Wall = serde_json::from_str(&answer).unwrap();
    assert_eq!((code, answer.start, answer.waits), (202, Start::Now, true));
    until(|| runs() == 1).await;
    for show in ["resolume", "wall-songs", "resolume"] {
        assert_eq!(tap(show).await.0, 202);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(runs(), 1, "it is on its way");
}

#[tokio::test]
async fn of_many_taps_at_once_the_last_one_lasts() {
    let site = Site::new("wall-many").await;
    site.board.wall.sources(names("TXT"), Vec::new());
    let taps = (0..20).map(|i| {
        let show = if i % 2 == 0 { "wall-songs" } else { "resolume" };
        let site = &site;
        async move { site.choose(&json!({ "show": show }), "").await.0 }
    });
    let codes = futures_util::future::join_all(taps).await;
    assert_eq!(codes, [202; 20]);
    assert_eq!(left(&site.root.0), Ok(site.board.wall.wished()));
}

/// Somebody taps and puts the phone away, and the disk is not done yet when the next one taps.
#[cfg(unix)]
#[tokio::test]
async fn a_tap_of_somebody_who_went_away_does_not_spoil_the_next_one() {
    let site = Site::new("wall-away").await;
    site.board.wall.sources(names("TXT"), Vec::new());
    // A pipe in the place of the new file: nothing is written as long as nobody reads.
    let slow = site.root.0.join("wall.json.new");
    let pipe = std::process::Command::new("mkfifo").arg(&slow).status();
    assert!(pipe.unwrap().success());
    let ours = json!({ "show": "wall-songs" });
    let phone = site.asked("PUT /api/wall", &ours, "").await;
    until(|| site.board.wall.wished().show == Show::WallSongs).await;
    drop(phone);
    let disk = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        spawn_blocking(move || std::fs::read_to_string(slow)).await
    };
    let resolume = json!({ "show": "resolume" });
    let ((code, why), _) = tokio::join!(site.choose(&resolume, ""), disk);
    assert_eq!(code, 202, "{why}");
    let show = Show::Resolume;
    assert_eq!(left(&site.root.0), Ok(Wish { show }));
}

#[tokio::test]
async fn the_wish_of_before_the_start_counts_and_the_streams_are_watched() {
    let root = Folder::new("wall-keep");
    keep_wish(
        &root.0,
        Wish {
            show: Show::WallSongs,
        },
    )
    .unwrap();
    let board = Board::default();
    board.wall.sources(names("TXT"), Vec::new());
    let since = || board.wall.state.lock().unwrap().since;
    let watch = async {
        until(|| board.status().wall.unwrap().wish == Show::WallSongs).await;
        assert_eq!(since(), None);
        let now = Instant::now();
        board.texts.sending("6", now);
        board.texts.sent(now);
        until(|| since().is_some()).await;
        assert!(board.status().wall.unwrap().waits);
        // It stands still.
        until(|| since().is_none()).await;
    };
    tokio::select! {
        never = keep(&board, &root.0) => match never {},
        () = watch => {}
    }
}
