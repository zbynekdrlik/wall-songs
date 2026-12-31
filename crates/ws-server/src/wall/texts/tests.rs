use super::*;
use axum::Router;
use axum::extract::{Json, Path};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::time::timeout;
use ws_api::Show;
use ws_wire::wall::{Sources, Told};

const PATH: &str = "/integrations/resolume/hosts";

const QUICK: Patience = Patience {
    look: Duration::from_millis(5),
    gone: Duration::from_millis(400),
    again: Duration::from_millis(20),
};

fn place(presenter: &str) -> Place {
    let text = format!(
        "[presenter]\nurl = \"{presenter}\"\n\
         [machine]\nname = \"songs-pc\"\naddresses = [\"10.0.0.7\"]"
    );
    Place::of(&Config::parse(&text).unwrap()).unwrap()
}

#[test]
fn this_computer_is_known_by_its_name_and_its_addresses() {
    let place = place("http://presenter");
    for host in ["songs-pc", "songs-pc.lan", "SONGS-PC.lan", "10.0.0.7"] {
        assert!(place.is_here(host), "{host}");
    }
    for host in ["songs-pc-2.lan", "songs", "pc.songs-pc", "10.0.0.70", "10"] {
        assert!(!place.is_here(host), "{host}");
    }
    let machine = "[machine]\nname = \"x\"\naddresses = []";
    for part in ["[presenter]\nurl = \"http://x\"", machine] {
        let config = Config::parse(part).unwrap();
        assert_eq!(Place::of(&config), None, "{part}");
    }
}

/// The Arena there is another one's, and Presenter has it under the name of the same computer.
#[test]
fn a_computer_without_resolume_for_the_songs_has_no_place_in_presenter() {
    let place = |wall: &str| {
        let text = format!(
            "[presenter]\nurl = \"http://x\"\n[machine]\nname = \"x\"\naddresses = []\n{wall}"
        );
        Place::of(&Config::parse(&text).unwrap())
    };
    assert!(place("[wall]\nresolume = true").is_some());
    assert_eq!(place("[wall]\nresolume = false"), None);
}

#[test]
fn resolume_is_off_when_its_pictures_are_missing_for_a_while() {
    let start = Instant::now();
    let mut runs = Runs::default();
    let mut look = |sends, seconds| {
        let now = start + Duration::from_secs(seconds);
        runs.look(sends, now, Duration::from_secs(30))
    };
    assert_eq!(look(None, 0), None, "nobody knows yet");
    assert_eq!(look(Some(false), 1), None);
    assert_eq!(look(Some(false), 30), None);
    assert_eq!(look(Some(false), 31), Some(false));
    assert_eq!(look(Some(true), 32), Some(true), "at once");
    assert_eq!(look(Some(false), 40), Some(true));
    assert_eq!(look(Some(true), 60), Some(true), "it only stood still");
    assert_eq!(look(Some(false), 71), Some(true));
    assert_eq!(look(None, 80), Some(true));
    assert_eq!(look(None, 200), Some(true), "nobody can say it");
    assert_eq!(look(Some(false), 201), Some(true));
    assert_eq!(look(Some(false), 230), Some(true));
    assert_eq!(look(Some(false), 231), Some(false));
}

/// What Presenter has in its settings, and how often somebody changed it.
#[derive(Default)]
struct Settings {
    walls: Vec<Value>,
    changes: usize,
}

type Desk = Arc<Mutex<Settings>>;

fn entry(id: &str, host: &str, on: bool) -> Value {
    json!({ "id": id, "label": id, "host": host, "port": 8090, "isEnabled": on })
}

/// A small Presenter. Returns its address.
async fn presenter(desk: &Desk) -> String {
    let (all, one) = (desk.clone(), desk.clone());
    let list = async move || Json(all.lock().unwrap().walls.clone());
    let change = async move |Path(id): Path<String>, Json(new): Json<Value>| {
        let mut desk = one.lock().unwrap();
        desk.changes += 1;
        let wall = desk.walls.iter_mut().find(|wall| wall["id"] == *id);
        let Some(wall) = wall else {
            return StatusCode::NOT_FOUND.into_response();
        };
        *wall = new;
        wall["id"] = json!(id);
        Json(wall.clone()).into_response()
    };
    let router = Router::new()
        .route(PATH, get(list))
        .route(&format!("{PATH}/{{id}}"), put(change));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async { axum::serve(listener, router).await });
    address
}

/// A wall whose switch says this about Resolume.
fn wall() -> Wall {
    let wall = Wall::default();
    let names = Sources::default().names("TXT".into(), None, None);
    wall.sources(Some(names), Vec::new());
    wall
}

fn sends(wall: &Wall, resolume: Option<bool>) {
    wall.told(Some(Told {
        shows: Some(Show::WallSongs),
        resolume,
        ..Told::default()
    }));
}

fn textless(wall: &Wall) -> Option<String> {
    wall.page().borrow().as_ref().unwrap().textless.clone()
}

async fn until(holds: impl Fn() -> bool) {
    while !holds() {
        sleep(Duration::from_millis(2)).await;
    }
}

/// Follows the wall until the test is over.
async fn beside(wall: &Wall, test: impl Future<Output = ()>) {
    tokio::select! {
        never = follow_with(wall, QUICK) => match never {},
        done = timeout(Duration::from_secs(20), test) => done.expect("in time"),
    }
}

#[tokio::test]
async fn nobody_misses_a_computer_that_is_to_be_off() {
    let desk = Desk::default();
    let place = place(&presenter(&desk).await);
    for names in [&[][..], &["songs-pc", "songs-pc.lan"]] {
        let walls = names.iter().map(|name| entry(name, name, true));
        let walls: Vec<Value> = walls.collect();
        desk.lock().unwrap().walls = walls.clone();
        assert_eq!(place.tell(false).await, Ok(()));
        assert!(place.tell(true).await.is_err());
        assert_eq!(desk.lock().unwrap().walls, walls);
    }
}

#[test]
fn a_reason_is_new_once() {
    let wall = wall();
    sends(&wall, Some(true));
    let why = Some("x".to_string());
    assert!(!wall.textless(None));
    assert!(wall.textless(why.clone()) && !wall.textless(why.clone()));
    assert_eq!(textless(&wall), why);
    assert!(wall.textless(None));
    assert_eq!(textless(&wall), None);
}

#[tokio::test]
async fn presenter_writes_into_resolume_while_that_runs() {
    let desk = Desk::default();
    let bridge = entry("bridge", "bridge.lan", true);
    // It was left on, and Resolume is off.
    desk.lock().unwrap().walls = vec![bridge.clone(), entry("songs", "songs-pc.lan", true)];
    let wall = wall();
    wall.place(Some(place(&presenter(&desk).await)));
    let is_on = || desk.lock().unwrap().walls[1]["isEnabled"] == true;
    let changes = || desk.lock().unwrap().changes;
    let test = async {
        // Nobody says anything about Resolume yet.
        sleep(QUICK.gone * 2).await;
        assert!(is_on() && changes() == 0);
        sends(&wall, Some(false));
        until(|| !is_on()).await;
        sends(&wall, Some(true));
        until(is_on).await;
        assert_eq!(changes(), 2);
        // Somebody switches it off there: that stays.
        desk.lock().unwrap().walls[1]["isEnabled"] = json!(false);
        sleep(QUICK.look * 20).await;
        assert!(!is_on() && changes() == 2);
        // After the next start it is on again.
        sends(&wall, Some(false));
        sleep(QUICK.gone + QUICK.look * 20).await;
        assert_eq!(changes(), 2, "it was off already");
        sends(&wall, Some(true));
        until(is_on).await;
        assert_eq!(textless(&wall), None);
    };
    beside(&wall, test).await;
    let walls = desk.lock().unwrap().walls.clone();
    assert_eq!(walls, [bridge, entry("songs", "songs-pc.lan", true)]);
}

#[tokio::test]
async fn it_is_told_why_resolume_has_no_words_and_tried_again() {
    let desk = Desk::default();
    let wall = wall();
    let nobody = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", nobody.local_addr().unwrap());
    drop(nobody);
    wall.place(Some(place(&address)));
    let test = async {
        // While Resolume is off nobody misses the texts.
        sends(&wall, Some(false));
        sleep(QUICK.gone + QUICK.again * 5).await;
        assert_eq!(textless(&wall), None);
        sends(&wall, Some(true));
        until(|| textless(&wall).is_some()).await;
        let why = textless(&wall).unwrap();
        assert!(why.contains("error sending request"), "{why}");

        wall.place(Some(place(&presenter(&desk).await)));
        let missing = "nemá v nastaveniach počítač songs-pc";
        until(|| textless(&wall).as_deref() == Some(missing)).await;
        // It has gone meanwhile, so nobody has to do anything.
        sends(&wall, None);
        assert_eq!(textless(&wall), None);
        sends(&wall, Some(true));
        let two = ["songs-pc.lan", "10.0.0.7"].map(|host| entry(host, host, false));
        desk.lock().unwrap().walls = two.to_vec();
        let twice = "má v nastaveniach počítač songs-pc viackrát";
        until(|| textless(&wall).as_deref() == Some(twice)).await;
        assert_eq!(desk.lock().unwrap().walls, two, "nobody knows which one");
        desk.lock().unwrap().walls.pop();
        until(|| textless(&wall).is_none()).await;
        assert_eq!(desk.lock().unwrap().walls[0]["isEnabled"], true);
    };
    beside(&wall, test).await;
}

#[tokio::test]
async fn without_presenter_nobody_is_told() {
    let desk = Desk::default();
    let wall = wall();
    let place = place(&presenter(&desk).await);
    wall.place(Some(place.clone()));
    sends(&wall, Some(true));
    let test = async {
        until(|| textless(&wall).is_some()).await;
        wall.place(None);
        until(|| textless(&wall).is_none()).await;
        desk.lock().unwrap().walls = vec![entry("songs", "songs-pc", false)];
        sleep(QUICK.again * 5).await;
        assert_eq!(desk.lock().unwrap().changes, 0);
        wall.place(Some(place));
        until(|| desk.lock().unwrap().changes == 1).await;
    };
    beside(&wall, test).await;
}
