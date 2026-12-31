//! What the wall shows, chosen the way the page chooses it. There is no NDI here, so the streams
//! never go out and the wall stays with Resolume.

use super::contract::ask;
use super::*;
use ws_api::{Show, Wall};

#[test]
fn what_somebody_chose_for_the_wall_lasts_over_a_restart() {
    let root = Root::new("wall");
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.wall, None);
    let ours = json!({ "show": "wall-songs" }).to_string();
    let refused = ask(&service, "PUT", "/api/wall", "", &ours);
    assert!(refused.error(400).contains("[wall]"));
    drop(service);

    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    root.write("config.toml", &format!("{config}\n[wall]"));
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    let quiet = Wall {
        ours: Some(false),
        ..Wall::default()
    };
    assert_eq!(status.wall, Some(quiet.clone()));
    let answer = ask(&service, "PUT", "/api/wall", "", &ours);
    let expected = Wall {
        wish: Show::WallSongs,
        waits: true,
        ..quiet
    };
    assert_eq!(answer.code, 202);
    assert_eq!(answer.body, serde_json::to_value(&expected).unwrap());
    drop(service);

    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.wall, Some(expected));
    let told = status.troubles();
    assert!(told.iter().any(|one| one.what == "Prepínač steny nebeží"));

    // The Map of the rig has every way that the names of the configuration say.
    let link = |id: &str| {
        let status = ask(&service, "GET", "/api/status", "", "").body;
        let links = status["links"].as_array().unwrap();
        let named = links.iter().find(|link| link["id"] == id);
        named
            .unwrap_or_else(|| panic!("no {id}: {links:?}"))
            .clone()
    };
    let wall = link("wall-texts");
    assert!(wall["to"].as_str().unwrap().ends_with(" (Arena - TXT)"));
    assert_eq!(wall["problems"], json!(["Prepínač steny nebeží"]));
    assert_eq!(
        (&wall["state"], &wall["health"]),
        (&json!("on"), &json!("warn"))
    );
    assert_eq!(link("resolume-texts")["direction"], "up");
    // Also while nothing is sent.
    let ours = link("texts");
    let off = json!({ "state": "off" }).to_string();
    assert_eq!(ask(&service, "PUT", "/api/state", "", &off).code, 202);
    let named = link("texts");
    assert!(ours["to"].as_str().unwrap().ends_with(')'));
    assert_eq!(
        (&named["to"], &named["state"]),
        (&ours["to"], &json!("off"))
    );
}

/// Another Arena runs on this computer, so that the one with the songs cannot
/// (zbynekdrlik/wall-songs#115).
#[test]
fn without_resolume_for_the_songs_the_wall_belongs_to_wall_songs() {
    let root = Root::new("wall-alone");
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    root.write(
        "config.toml",
        &format!("{config}\n[wall]\nresolume = false"),
    );
    root.write("wall.json", "{\"show\":\"resolume\"}");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let status = || ask(&service, "GET", "/api/status", "", "").body;
    let wall = status()["wall"].clone();
    // The songs change the lights only while somebody wants wall-songs.
    assert_eq!(wall["wish"], "wall-songs", "what was chosen before is over");
    assert_eq!(
        (&wall["waits"], &wall["start"]),
        (&json!(false), &json!("never"))
    );
    let tap = |show: &str| {
        let body = json!({ "show": show }).to_string();
        ask(&service, "PUT", "/api/wall", "", &body)
    };
    assert!(tap("resolume").error(400).contains("[wall]"));
    assert_eq!(status()["wall"], wall);
    assert_eq!(tap("wall-songs").code, 202);
    let links = status()["links"].to_string();
    assert!(links.contains("wall-texts"), "{links}");
    assert!(!links.contains("resolume-"), "{links}");
}

/// Whoever ends the service sees no hole on the wall either.
#[cfg(unix)]
#[test]
fn at_its_end_the_wall_leaves_before_the_streams_stop() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;
    use ws_wire::wall::{PATH, Told};

    let root = Root::new("wall-end");
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    root.write("config.toml", &format!("{config}\n[wall]"));
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let shows = |show| {
        let told = Told {
            shows: Some(show),
            receivers: [1, 1],
            resolume: None,
            direct: false,
            error: None,
        };
        Message::text(serde_json::to_string(&told).unwrap())
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let url = format!("ws://127.0.0.1:{}{PATH}", service.port);
    // A switch that takes its time to leave.
    let mut switch = runtime.block_on(async {
        let (mut switch, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        switch.send(shows(Show::WallSongs)).await.unwrap();
        switch
    });
    service.until(|s| {
        s.wall
            .as_ref()
            .is_some_and(|wall| wall.shows == Some(Show::WallSongs))
    });
    service.interrupt().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let before = log_of(&root.path);
    assert!(!before.contains("engine stopped"), "{before}");
    runtime
        .block_on(switch.send(shows(Show::Resolume)))
        .unwrap();
    assert_eq!(service.child.wait().unwrap().code(), Some(0));
    let log = log_of(&root.path);
    assert!(log.contains("engine stopped"), "{log}");
    assert!(!log.contains("the wall still has them"), "{log}");
}
