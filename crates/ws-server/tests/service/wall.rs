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
    assert_eq!(status.wall, Some(Wall::default()));
    let answer = ask(&service, "PUT", "/api/wall", "", &ours);
    let expected = Wall {
        wish: Show::WallSongs,
        waits: true,
        ..Wall::default()
    };
    assert_eq!(answer.code, 202);
    assert_eq!(answer.body, serde_json::to_value(&expected).unwrap());
    drop(service);

    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.wall, Some(expected));
    let told = status.troubles();
    assert!(told.iter().any(|one| one.what == "Prepínač steny nebeží"));
}
