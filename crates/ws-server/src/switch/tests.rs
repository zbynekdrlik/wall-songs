//! The rest is asked of the whole program (`tests/service/contract.rs`).

use super::*;
use crate::testing::Folder;
use serde_json::json;
use std::future::poll_fn;
use std::task::Poll;
use ws_wire::Settings;

const FROM: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 1);

fn switch(root: &Folder) -> Arc<Switch> {
    let bench = Arc::new(Bench::new(root.0.clone()));
    let service = Arc::new(Service::default());
    Switch::new(root.0.clone(), None, Arc::default(), bench, service)
}

#[tokio::test]
async fn nobody_waits_for_another_change() {
    let root = Folder::new("busy");
    let switch = switch(&root);
    let change = switch.work.clone().lock_owned().await;
    let turned = switch.turn(PowerState::Off, FROM).await;
    assert_eq!(turned, Err(Refused::Busy));
    let configured = switch.configure(json!({}), Some("*".into()), FROM).await;
    assert_eq!(configured, Err(Refused::Busy));
    assert_eq!(power::read(&root.0), Ok(PowerState::On), "nothing is kept");
    drop(change);
    switch.turn(PowerState::Off, FROM).await.unwrap();
    assert_eq!(power::read(&root.0), Ok(PowerState::Off));
}

#[tokio::test]
async fn a_change_comes_to_its_end_without_who_asked_for_it() {
    let root = Folder::new("gone");
    let switch = switch(&root);
    let mut asked = Box::pin(switch.turn(PowerState::Off, FROM));
    let begun = poll_fn(|context| Poll::Ready(asked.as_mut().poll(context))).await;
    assert!(
        begun.is_pending(),
        "the change is made by a task of its own"
    );
    drop(asked);
    drop(switch.work.lock().await);
    assert_eq!(switch.board.state(), PowerState::Off);
}

#[tokio::test]
async fn what_cannot_be_kept_is_not_done() {
    let root = Folder::new("kept");
    let switch = switch(&root);
    // Nobody could write there.
    std::fs::create_dir(root.0.join("state.json.new")).unwrap();
    let refused = switch.turn(PowerState::Off, FROM).await;
    let Err(Refused::Failed(why)) = &refused else {
        panic!("{refused:?}");
    };
    assert!(why.starts_with("state.json: "), "{why}");
    assert_eq!(switch.board.state(), PowerState::On);

    std::fs::create_dir(root.0.join("config.toml.new")).unwrap();
    let told = settings::told(&Config::default()).unwrap();
    let mut body: Value = serde_json::from_str(&told).unwrap();
    body["fps"] = json!(50);
    let refused = switch.configure(body, Some("*".into()), FROM).await;
    let Err(Refused::Failed(why)) = &refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains("config.toml: "), "{why}");
}

/// Where nothing of the band can be recorded, so that it does not start.
fn without_logs(name: &str) -> Folder {
    let root = Folder::new(name);
    root.write("logs", "a file");
    root
}

#[tokio::test]
async fn off_ends_the_wish_to_start_again() {
    let root = without_logs("mend");
    let switch = switch(&root);
    let refused = switch.turn(PowerState::On, FROM).await;
    assert!(matches!(refused, Err(Refused::Failed(_))), "{refused:?}");
    assert!(switch.is_missing(&*switch.work.lock().await));
    let status = switch.board.status();
    assert_eq!(status.engine.state, ws_api::EngineState::Failed);
    switch.turn(PowerState::Off, FROM).await.unwrap();
    assert!(!switch.is_missing(&*switch.work.lock().await));
    let _ = tokio::time::timeout(AGAIN + Duration::from_secs(1), switch.mend()).await;
    assert_eq!(switch.board.state(), PowerState::Off);
}

#[tokio::test]
async fn the_page_tells_why_it_does_not_start_now() {
    let root = without_logs("reason");
    let switch = switch(&root);
    switch.turn(PowerState::On, FROM).await.unwrap_err();
    root.write("config.toml", "fps = 0");
    let _ = tokio::time::timeout(AGAIN + Duration::from_secs(3), switch.mend()).await;
    let error = switch.board.status().engine.error.unwrap();
    assert!(error.contains("fps = 0"), "{error}");
}

#[tokio::test]
async fn the_switch_of_the_wall_hears_what_the_next_try_starts_with() {
    let root = without_logs("names");
    let switch = switch(&root);
    switch.turn(PowerState::On, FROM).await.unwrap_err();
    assert_eq!(switch.board.status().wall, None);
    root.write("config.toml", "[wall]");
    let _ = tokio::time::timeout(AGAIN + Duration::from_secs(3), switch.mend()).await;
    assert!(switch.board.status().wall.is_some());
}

#[test]
fn the_picture_begins_again_only_for_what_it_depends_on() {
    let now = Config::default();
    assert!(!differs(&now, &now));
    let mut new = now.clone();
    new.sound = Some(Settings {
        device: "wall".into(),
        interface: "Dante".into(),
        channels: vec![],
        own: vec![],
        record: vec![],
        rate: 48_000,
        slot: None,
        early_ms: None,
    });
    new.machine = Some(rig_service::Machine {
        name: "songs".into(),
        addresses: vec![],
    });
    new.tls = Some(crate::config::TlsConfig {
        name: "songs.example.org".into(),
        port: 443,
    });
    new.wall = Some(ws_wire::wall::Sources::default());
    assert!(!differs(&now, &new));
    new.midi.port = "x".into();
    assert!(differs(&now, &new));
}

/// The clock jumps ahead while everybody waits, but not while a card is being opened.
#[tokio::test(start_paused = true)]
async fn the_page_gets_its_card_once_the_wall_is_drawn() {
    let root = Folder::new("after");
    let bench = Arc::new(Bench::new(root.0.clone()));
    let board = Arc::new(Board::default());
    let ready = || get_ready(board.clone(), bench.clone());
    let minute = Duration::from_secs(60);
    for state in [EngineState::Starting, EngineState::Failed] {
        board.engine(|engine| engine.state = state);
        let early = tokio::time::timeout(minute, ready()).await;
        assert!(early.is_err(), "{state:?}: the wall comes first");
    }
    board.engine(|engine| engine.state = EngineState::Drawing);
    ready().await;
    // Off meanwhile: nobody will ever draw.
    board.clear(PowerState::Off);
    ready().await;
}
