//! The rest is asked of the whole program (`tests/service/contract.rs`).

use super::*;
use crate::testing::Folder;
use serde_json::json;
use ws_wire::Settings;

const FROM: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 1);

fn switch(root: &Folder) -> Arc<Switch> {
    let bench = Arc::new(Bench::new(root.0.clone()));
    let service = Arc::new(Service::new(None));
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
    let asked = switch.turn(PowerState::Off, FROM);
    let gone = tokio::time::timeout(std::time::Duration::ZERO, asked).await;
    assert!(gone.is_err(), "it goes away while the change is made");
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

#[test]
fn the_picture_begins_again_only_for_what_it_depends_on() {
    let now = Config::default();
    assert!(!differs(&now, &now));
    let mut new = now.clone();
    new.sound = Some(Settings {
        device: "wall".into(),
        interface: "Dante".into(),
        channels: vec![],
        rate: 48_000,
        slot: None,
    });
    new.machine = Some(rig_service::Machine {
        name: "songs".into(),
        addresses: vec![],
    });
    assert!(!differs(&now, &new));
    new.midi.port = "x".into();
    assert!(differs(&now, &new));
}
