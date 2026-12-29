//! Against a small service that answers like the one beside BlinderKitten.

use super::*;
use crate::library::{InFile, Index, Key};
use crate::testing::Folder;
use axum::http::StatusCode;
use axum::routing::post;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::net::TcpListener;
use ws_model::{Background, Calm, Colours};

/// The song 900 has three backgrounds, the last one without a scene; 901 has one with the scene of
/// the first of 900.
fn index() -> Index {
    let song = |scenes: &[Option<&str>]| {
        let background = |(scene, number): (&Option<&str>, u16)| Background {
            number,
            loops: Vec::new(),
            lights: scene.map(String::from),
        };
        InFile {
            key: Key::File("x".into()),
            has_phrases: true,
            backgrounds: scenes.iter().zip(1..).map(background).collect(),
            course: Arc::default(),
            colours: Colours::default(),
        }
    };
    let one = song(&[Some("gold"), Some("blue"), None, Some("gold")]);
    let songs = [(900, one), (901, song(&[Some("gold")]))];
    Index {
        songs: songs.into(),
        background_fade: 2.0,
        ..Index::default()
    }
}

fn asked(song: u16, number: u16) -> Asked {
    Asked::new(Some(Behind { song, number }), &index(), 60.0)
}

/// What begins, by its scene and the seconds of its fade; `-` when nothing has to any more.
fn step(follower: &mut Follower, asked: &Asked, begins: bool) -> Option<String> {
    let told = follower.step(asked, begins, Instant::now())?;
    Some(told.map_or("-".into(), |Begin { scene, fade, .. }| {
        format!("{scene} {}", fade.as_secs_f64())
    }))
}

#[test]
fn a_scene_begins_with_its_background_and_only_then() {
    let mut follower = Follower::default();
    let mut step = |asked: Asked, begins| step(&mut follower, &asked, begins);
    let gold = Some("gold 0.333".to_string());
    let blue = Some("blue 2".to_string());
    let nothing = Some("-".to_string());
    let empty = || Asked::new(None, &index(), 60.0);
    assert_eq!(step(empty(), false), None, "nothing was on at the start");
    assert_eq!(step(asked(900, 1).at_once(), true), gold);
    assert_eq!(step(asked(900, 1).at_once(), true), None, "it is on");
    assert_eq!(step(asked(900, 1), false), None);
    assert_eq!(step(asked(900, 2), false), blue);
    // The hand at the lights is not disturbed by a background that says nothing, or the same.
    assert_eq!(step(asked(900, 3), false), nothing);
    assert_eq!(step(asked(900, 2), false), None);
    assert_eq!(step(asked(900, 1), false), Some("gold 2".into()));
    assert_eq!(step(asked(900, 4), false), None);
    assert_eq!(step(asked(900, 1).at_once(), true), None, "a jump");
    assert_eq!(
        step(asked(900, 2).at_once(), true),
        Some("blue 0.333".into())
    );
    assert_eq!(step(asked(900, 4), false), Some("gold 2".into()));
    // Between the songs the lights stay, and the next song begins, also with the same scene.
    let calm = || asked(900, 4).calm(Calm::default());
    assert_eq!(step(calm(), false), nothing);
    assert_eq!(step(calm(), false), None);
    assert_eq!(step(asked(901, 1).at_once(), true), gold);
    // Without a stop between them as well.
    assert_eq!(step(asked(900, 1).at_once(), true), gold);
    assert_eq!(step(asked(901, 1).at_once(), true), gold);
    // The band begins the same song again.
    let calm = asked(901, 1).calm(Calm::default());
    assert_eq!(step(calm, true), nothing);
    assert_eq!(step(asked(901, 1).at_once(), true), gold);
}

#[test]
fn what_was_on_before_a_start_is_left_to_the_lights() {
    let mut follower = Follower::default();
    assert_eq!(step(&mut follower, &asked(900, 1), true), None);
    assert_eq!(step(&mut follower, &asked(900, 1), true), None);
    let next = step(&mut follower, &asked(900, 2), false);
    assert_eq!(next, Some("blue 2".into()));
}

/// A service that says what it is told to, one answer after the other and then the last one again.
#[derive(Clone, Default)]
struct Desk {
    /// The service answers, the program behind it is closed.
    is_closed: Arc<Mutex<bool>>,
    /// The names of the scenes.
    scenes: Arc<Mutex<Vec<&'static str>>>,
    /// How often somebody asked for them, and for the one that is on.
    lists: Arc<AtomicUsize>,
    looks: Arc<AtomicUsize>,
    answers: Arc<Mutex<VecDeque<Value>>>,
    asked: Arc<Mutex<Vec<String>>>,
    now: Arc<Mutex<Value>>,
    /// The tempos it was given, and its answers to them.
    tempos: Arc<Mutex<Vec<Value>>>,
    told: Arc<Mutex<VecDeque<Value>>>,
}

impl Desk {
    /// Its address as well.
    async fn open(answers: &[Value]) -> (Desk, String) {
        let desk = Desk {
            answers: Arc::new(Mutex::new(answers.iter().cloned().collect())),
            now: Arc::new(Mutex::new(on(None, "hand", true))),
            scenes: Arc::new(Mutex::new(vec!["Zlatá"])),
            ..Desk::default()
        };
        let scene = |name: &&str| json!({ "id": name, "name": name, "base": [1, 0.5, 0], "effect": [1, 1, 1] });
        let (list, look, start) = (desk.clone(), desk.clone(), desk.clone());
        let scenes = async move || {
            list.lists.fetch_add(1, Ordering::Relaxed);
            let scenes: Vec<Value> = list.scenes.lock().unwrap().iter().map(scene).collect();
            list.unless_closed(json!({ "scenes": scenes }))
        };
        let given = desk.clone();
        let tempo = async move |Json(tempo): Json<Value>| {
            given.tempos.lock().unwrap().push(tempo);
            // Without an answer it is a service that takes no tempo.
            let answer = given.told.lock().unwrap().pop_front();
            answer.map(Json).ok_or(StatusCode::NOT_FOUND)
        };
        let router = Router::new().route("/api/tempo", post(tempo));
        let router = router.route("/api/scenes", get(scenes)).route(
            "/api/scene",
            get(async move || {
                look.looks.fetch_add(1, Ordering::Relaxed);
                look.unless_closed(look.now.lock().unwrap().clone())
            })
            .post(async move |Json(asked): Json<Value>| {
                let scene = asked["id"].as_str().unwrap().to_string();
                start.asked.lock().unwrap().push(scene);
                let mut answers = start.answers.lock().unwrap();
                let answer = answers.pop_front().unwrap();
                if answers.is_empty() {
                    answers.push_back(answer.clone());
                }
                Json(answer)
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, router).await });
        (desk, address)
    }

    fn unless_closed(&self, answer: Value) -> (StatusCode, Json<Value>) {
        if *self.is_closed.lock().unwrap() {
            let error = json!({ "error": "blinderkitten not ready" });
            return (StatusCode::SERVICE_UNAVAILABLE, Json(error));
        }
        (StatusCode::OK, Json(answer))
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// The numbers of the tempos it was given.
    fn tempos(&self) -> Vec<f64> {
        let tempos = self.tempos.lock().unwrap();
        tempos
            .iter()
            .map(|one| one["bpm"].as_f64().unwrap())
            .collect()
    }
}

fn on(scene: Option<&str>, by: &str, enabled: bool) -> Value {
    json!({ "id": scene, "name": scene, "by": by, "enabled": enabled })
}

fn taken() -> Value {
    json!({ "taken": true })
}

fn refused(reason: &str) -> Value {
    json!({ "taken": false, "reason": reason })
}

fn begin(scene: &str) -> Option<Begin> {
    Some(Begin {
        scene: scene.into(),
        fade: Duration::from_millis(333),
        at: Instant::now(),
    })
}

/// The lights at this address are followed.
fn followed(url: String) -> Arc<Board> {
    followed_with(url, PATIENCE)
}

fn followed_with(url: String, patience: Patience) -> Arc<Board> {
    let board = Arc::new(Board::default());
    // It does not exist, so nothing is kept.
    let root = std::env::temp_dir().join(format!("ws-lights-follow-{}", std::process::id()));
    follows(url, patience, root, &board);
    board
}

fn follows(url: String, patience: Patience, root: PathBuf, board: &Arc<Board>) {
    let (desk, config) = (board.clone(), LightsConfig { url: Some(url) });
    tokio::spawn(async move { match follow_with(&config, patience, &root, &desk).await {} });
}

/// Waits until it is so, at most ten seconds.
async fn until(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..1000 {
        if is_so() {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("it never came: {what}");
}

fn page(board: &Board) -> ws_api::Lights {
    board.status().lights.unwrap_or_default()
}

#[tokio::test]
async fn the_lights_go_over_and_the_page_says_so() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed == Some(true)).await;
    assert_eq!(board.lights.scenes()[0].name, "Zlatá");
    assert!(page(&board).on && !page(&board).ours);
    *desk.now.lock().unwrap() = on(Some("gold"), "wall-songs", true);
    board.lights.begin(begin("gold"));
    // At once, not only at the next look.
    until("the scene", || page(&board).ours).await;
    assert_eq!(page(&board).scene.as_deref(), Some("gold"));
    assert_eq!(desk.asked(), ["gold"]);
    // Somebody at the lights chose the same one: it is not ours any more.
    *desk.now.lock().unwrap() = on(Some("gold"), "hand", true);
    until("the hand", || !page(&board).ours).await;
    assert_eq!(page(&board).scene.as_deref(), Some("gold"));
    // Over: nothing is asked for.
    board.lights.begin(None);
    board.lights.begin(begin("blue"));
    until("the next one", || desk.asked().len() == 2).await;
    assert_eq!(desk.asked(), ["gold", "blue"]);
}

#[tokio::test]
async fn a_scene_that_somebody_makes_is_there_after_a_while() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let patience = Patience {
        look: Duration::from_millis(100),
        list: Duration::from_millis(50),
        ..PATIENCE
    };
    let board = followed_with(url, patience);
    let names = || {
        let scenes = board.lights.scenes().into_iter();
        scenes.map(|scene| scene.name).collect::<Vec<_>>()
    };
    until("the first ones", || names() == ["Zlatá"]).await;
    desk.scenes.lock().unwrap().push("Indigová");
    until("the new one", || names() == ["Zlatá", "Indigová"]).await;
    // The page asks for the same list.
    let ways = Ways {
        board: board.clone(),
        root: Arc::default(),
        writes: Arc::default(),
    };
    let Json(asked) = scenes(Shared(ways)).await;
    assert_eq!(asked, board.lights.scenes());
}

#[tokio::test]
async fn the_list_is_read_seldom() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let patience = Patience {
        look: Duration::from_millis(10),
        ..PATIENCE
    };
    let _board = followed_with(url, patience);
    until("ten looks", || desk.looks.load(Ordering::Relaxed) >= 10).await;
    assert_eq!(desk.lists.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn a_song_is_prepared_while_the_program_of_the_lights_is_closed() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let patience = Patience {
        look: Duration::from_millis(50),
        silence: Duration::from_millis(200),
        list: Duration::ZERO,
    };
    let root = Folder::new("lights-closed");
    let names = |board: &Board| {
        let scenes = board.lights.scenes().into_iter();
        scenes.map(|scene| scene.name).collect::<Vec<_>>()
    };
    // They are kept as soon as the lights tell them.
    let board = Arc::new(Board::default());
    follows(url.clone(), patience, root.0.clone(), &board);
    until("the scenes", || names(&board) == ["Zlatá"]).await;
    assert_eq!(known(&root.0), Ok(board.lights.scenes()));
    // Closed for longer than a silence may last: that is no trouble.
    *desk.is_closed.lock().unwrap() = true;
    until("the end", || page(&board).closed).await;
    sleep(patience.silence * 2).await;
    let now = page(&board);
    assert_eq!((now.closed, now.error, now.allowed), (true, None, None));
    assert_eq!(names(&board), ["Zlatá"]);
    // The next start knows them as well.
    let next = Arc::new(Board::default());
    follows(url, patience, root.0.clone(), &next);
    until("the scenes of before", || names(&next) == ["Zlatá"]).await;
    until("the closed program", || page(&next).closed).await;
    // It is opened again.
    *desk.is_closed.lock().unwrap() = false;
    until("the lights", || page(&next).allowed == Some(true)).await;
    assert!(!page(&next).closed);
}

#[tokio::test]
async fn it_is_tried_again_only_while_that_can_help() {
    let not_ready = refused("blinderkitten not ready");
    let (desk, url) = Desk::open(&[not_ready, taken()]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    board.lights.begin(begin("gold"));
    until("the second try", || desk.asked().len() == 2).await;
    sleep(AGAIN * 2).await;
    assert_eq!(desk.asked(), ["gold", "gold"], "it was taken");
    for reason in ["off", "unknown scene"] {
        *desk.answers.lock().unwrap() = [refused(reason)].into();
        desk.asked.lock().unwrap().clear();
        board.lights.begin(begin("blue"));
        until("the only try", || desk.asked().len() == 1).await;
        sleep(AGAIN * 2).await;
        assert_eq!(desk.asked(), ["blue"], "{reason}");
    }
    // A tap that changes nothing does not end the tries.
    *desk.answers.lock().unwrap() = [refused("blinderkitten not ready"), taken()].into();
    desk.asked.lock().unwrap().clear();
    board.lights.begin(begin("gold"));
    until("the first try", || desk.asked().len() == 1).await;
    board.lights.turn(true);
    until("the second try", || desk.asked().len() == 2).await;
    sleep(AGAIN * 2).await;
    assert_eq!(desk.asked(), ["gold", "gold"]);
    // What nobody wants any more is not tried again.
    *desk.answers.lock().unwrap() = [refused("blinderkitten not ready"), taken()].into();
    desk.asked.lock().unwrap().clear();
    board.lights.begin(begin("gold"));
    until("the first try", || desk.asked().len() == 1).await;
    board.lights.begin(begin("blue"));
    until("the newer one", || desk.asked().len() == 2).await;
    sleep(AGAIN * 2).await;
    assert_eq!(desk.asked(), ["gold", "blue"]);
}

#[tokio::test]
async fn too_late_a_scene_would_be_a_change_of_its_own() {
    let (desk, url) = Desk::open(&[refused("blinderkitten not ready")]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    board.lights.begin(begin("gold"));
    sleep(LATE + AGAIN).await;
    let tries = desk.asked().len();
    assert!((3..=8).contains(&tries), "{tries}");
    sleep(AGAIN * 3).await;
    assert_eq!(desk.asked().len(), tries);
}

#[tokio::test]
async fn turned_off_nothing_is_asked_for_and_turned_on_the_song_has_its_scene() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    board.lights.turn(false);
    assert!(!page(&board).on);
    board.lights.begin(begin("gold"));
    sleep(AGAIN).await;
    assert_eq!(desk.asked(), [""; 0]);
    board.lights.turn(true);
    until("the scene", || desk.asked() == ["gold"]).await;
}

#[tokio::test]
async fn while_the_wall_has_resolume_the_lights_stay() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    assert!(board.wall.is_for_us(), "there is no switch");
    let names = ws_wire::wall::Sources::default().names("PC (TXT)".into(), None, None);
    board.wall.sources(Some(names), Vec::new());
    assert!(!board.wall.is_for_us(), "nobody has chosen wall-songs yet");
    board.lights.begin(begin("gold"));
    sleep(AGAIN).await;
    assert_eq!(desk.asked(), [""; 0]);
}

fn plays(bpm: f64, one: Instant) -> Option<Beat> {
    let song = 900;
    Some(Beat { song, bpm, one })
}

#[tokio::test]
async fn the_lights_get_the_tempo_and_the_page_says_so() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    assert_eq!(page(&board).tempo, None);
    *desk.told.lock().unwrap() = [refused("blinderkitten not ready"), taken()].into();
    let mut now = on(None, "hand", true);
    now["tempo"] = json!({ "bpm": 120.0, "by": "wall-songs" });
    *desk.now.lock().unwrap() = now;
    // A bar takes two seconds.
    let one = Instant::now() + Duration::from_secs(1);
    board.lights.go_by(plays(120.0, one));
    until("the second try", || desk.tempos().len() == 2).await;
    let waits = desk.tempos.lock().unwrap().clone();
    let waits: Vec<_> = waits
        .iter()
        .map(|one| one["beat_in_s"].as_f64().unwrap())
        .collect();
    assert!(waits[0] <= 1.0 && waits[0] > waits[1], "{waits:?}");
    let shorter = waits[0] - waits[1];
    assert!(
        shorter >= AGAIN.as_secs_f64(),
        "the bar came nearer: {waits:?}"
    );
    until("the page", || {
        page(&board).tempo.is_some_and(|tempo| tempo.ours)
    })
    .await;
    assert_eq!(page(&board).tempo.map(|tempo| tempo.bpm), Some(120.0));
    // It was taken. A scene that begins does not give it again.
    board.lights.begin(begin("gold"));
    until("the scene", || desk.asked() == ["gold"]).await;
    sleep(AGAIN * 2).await;
    assert_eq!(desk.tempos(), [120.0, 120.0]);
    // A service without it is asked once for every tempo.
    board.lights.go_by(plays(83.0, one));
    until("the next one", || desk.tempos().len() == 3).await;
    sleep(AGAIN * 2).await;
    assert_eq!(desk.tempos(), [120.0, 120.0, 83.0]);
    assert_eq!(page(&board).error, None);
}

#[tokio::test]
async fn the_tempo_keeps_to_the_switches_too() {
    let (desk, url) = Desk::open(&[taken()]).await;
    *desk.told.lock().unwrap() = [refused("off"), taken(), taken()].into();
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    let now = Instant::now();
    board.lights.turn(false);
    board.lights.go_by(plays(120.0, now));
    sleep(AGAIN).await;
    assert_eq!(desk.tempos(), [0.0; 0]);
    board.lights.turn(true);
    until("the tempo", || desk.tempos() == [120.0]).await;
    sleep(AGAIN * 2).await;
    let only = "the people at the lights keep theirs";
    assert_eq!(desk.tempos(), [120.0], "{only}");
    // The song is over: whoever turns it on now gives nothing.
    board.lights.go_by(None);
    board.lights.turn(false);
    sleep(AGAIN).await;
    board.lights.turn(true);
    sleep(AGAIN).await;
    assert_eq!(desk.tempos(), [120.0], "nothing is played");
    let names = ws_wire::wall::Sources::default().names("PC (TXT)".into(), None, None);
    board.wall.sources(Some(names), Vec::new());
    board.lights.go_by(plays(83.0, now));
    sleep(AGAIN).await;
    assert_eq!(desk.tempos(), [120.0], "the wall has Resolume");
}

#[tokio::test]
async fn a_tempo_that_nobody_wants_any_more_is_not_tried_again() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let not_ready = || refused("blinderkitten not ready");
    let answers = |answers: &[Value]| {
        *desk.told.lock().unwrap() = answers.iter().cloned().collect();
        desk.tempos.lock().unwrap().clear();
    };
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    let now = Instant::now();
    // Another song.
    answers(&[not_ready(), taken()]);
    board.lights.go_by(plays(120.0, now));
    until("the first try", || desk.tempos().len() == 1).await;
    board.lights.go_by(plays(83.0, now));
    until("the newer one", || desk.tempos().len() == 2).await;
    sleep(AGAIN * 2).await;
    assert_eq!(desk.tempos(), [120.0, 83.0]);
    // Turned off, and on again in the same song.
    answers(&[not_ready(), taken()]);
    board.lights.go_by(plays(90.0, now));
    until("the first try", || desk.tempos().len() == 1).await;
    board.lights.turn(false);
    sleep(AGAIN * 2).await;
    assert_eq!(desk.tempos(), [90.0]);
    board.lights.turn(true);
    until("the tempo", || desk.tempos() == [90.0, 90.0]).await;
}

#[tokio::test]
async fn nobody_is_warned_of_what_a_closed_program_does_not_do() {
    let (desk, url) = Desk::open(&[taken()]).await;
    let board = followed(url);
    until("the lights answer", || page(&board).allowed.is_some()).await;
    let no_answer = || async { Err("no answer".to_owned()) };
    let said = insist(&board.lights, no_answer).await;
    assert!(matches!(said, Said::TooLate(why) if why == "no answer"));
    *desk.is_closed.lock().unwrap() = true;
    until("the end", || page(&board).closed).await;
    let said = insist(&board.lights, no_answer).await;
    assert!(matches!(said, Said::Closed));
}

#[tokio::test]
async fn lights_that_do_not_answer_are_told_after_a_while() {
    let nobody = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", nobody.local_addr().unwrap());
    drop(nobody);
    let start = Instant::now();
    let board = followed(url);
    until("the page knows of them", || board.status().lights.is_some()).await;
    assert_eq!(page(&board).error, None);
    until("the reason", || page(&board).error.is_some()).await;
    assert!(start.elapsed() >= PATIENCE.silence);
    assert_eq!((page(&board).allowed, page(&board).scene), (None, None));
    board.lights.clear();
    assert_eq!(board.status().lights, None);
}

#[tokio::test]
async fn a_tap_counts_at_once_and_lasts() {
    let root = Folder::new("lights-tap");
    let board = Arc::new(Board::default());
    let tap = |on| {
        let ways = Ways {
            board: board.clone(),
            root: Arc::new(root.0.clone()),
            writes: Arc::default(),
        };
        let from = ConnectInfo(([127, 0, 0, 1], 1).into());
        choose(Shared(ways), from, Json(LightsWish { on }))
    };
    let refused = tap(false).await.unwrap_err();
    assert!(matches!(refused, Refused::Wrong(why) if why.contains("[lights]")));
    assert_eq!(left(&root.0), Ok(true), "there is nothing to choose");
    board.lights.change(|state| state.is_there = true);
    for on in [false, true] {
        let Json(lights) = tap(on).await.unwrap();
        assert_eq!(lights.map(|lights| lights.on), Some(on));
        assert_eq!((board.lights.is_on(), left(&root.0)), (on, Ok(on)));
    }
}

#[test]
fn a_page_hears_only_of_a_change() {
    let lights = Lights::default();
    let mut page = lights.page();
    let mut is_told = |change: fn(&mut State)| {
        lights.change(change);
        let is_told = page.has_changed().unwrap();
        page.mark_unchanged();
        is_told
    };
    assert!(
        !is_told(|state| state.error = Some("x".into())),
        "no lights"
    );
    assert!(is_told(|state| state.is_there = true));
    assert!(!is_told(|_| {}));
    assert!(is_told(|state| state.error = None));
}

#[test]
fn a_choice_lasts_and_a_broken_one_lets_the_lights_alone() {
    let root = Folder::new("lights-choice");
    assert_eq!(left(&root.0), Ok(true), "nobody has turned it off");
    for on in [false, true] {
        keep(&root.0, on).unwrap();
        assert_eq!(left(&root.0), Ok(on));
    }
    root.write(FILE, "{ \"on\": 1 }");
    assert!(left(&root.0).unwrap_err().starts_with("lights.json: "));
    // It is there and cannot be read.
    std::fs::remove_file(root.0.join(FILE)).unwrap();
    std::fs::create_dir(root.0.join(FILE)).unwrap();
    assert!(left(&root.0).unwrap_err().starts_with("lights.json: "));
    let board = Arc::new(Board::default());
    let _ = router(board.clone(), root.0.clone());
    assert!(!board.lights.is_on());
}
