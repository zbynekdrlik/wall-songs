//! The pictures over Spout, as far as they go without Windows and without a real graphics card:
//! the program says why nothing goes out there, and everything else works as before.

use super::*;
use ws_api::Spout;

#[test]
fn it_is_told_why_nothing_goes_out_over_spout() {
    let root = Root::new("spout");
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.output.spout, None);
    drop(service);

    let name = format!("wall-songs test {}", std::process::id());
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    let spout = format!("{config}\n[spout]\ntexts = \"{name}\"");
    root.write("config.toml", &spout);
    let mut service = root.start();
    let told = |s: &Status| s.output.spout.clone().unwrap_or_default();
    let status = service.until(|s| told(s).state != OutputState::Starting);
    let spout: Spout = told(&status);
    assert_eq!(spout.name, name);
    let sentence = |status: &Status| {
        let troubles = status.troubles();
        let mut spout = troubles.iter().filter(|one| one.what.contains("Spout"));
        spout.next().map(|one| one.sentence())
    };
    if spout.state == OutputState::Unavailable {
        let why = spout.error.unwrap();
        let expected = format!("Cez Spout sa nevysiela: {name}: {why}");
        assert_eq!(sentence(&status), Some(expected));
    }
    if cfg!(not(windows)) {
        assert_eq!(spout.state, OutputState::Unavailable);
    }
    let pictures = status.engine.pictures;
    service.until(|s| s.engine.pictures > pictures + 30);
    // What draws and sends is watched, and nothing stands still for 4 seconds.
    service.until(|s| s.uptime_s >= 8);
}
