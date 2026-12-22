//! The page in a real browser (`wasm-bindgen-test`, headless Chrome in CI).
#![cfg(target_arch = "wasm32")]

use leptos::prelude::*;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use ws_api::{Engine, EngineState, Event, Midi, Output, OutputState, Songs, Status};
use ws_ui::{LOST, Page};

wasm_bindgen_test_configure!(run_in_browser);

fn part(name: &str) -> leptos::web_sys::Element {
    let found = document().query_selector(&format!("[data-testid={name}]"));
    found.unwrap().unwrap_or_else(|| panic!("no {name}"))
}

fn text(name: &str) -> String {
    part(name).text_content().unwrap_or_default()
}

#[wasm_bindgen_test]
async fn the_page_follows_the_state() {
    // Leptos updates the page on its async executor; without one nothing would change.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let (status, set_status) = signal(None);
    mount_to_body(move || view! { <Page status=status/> });
    leptos::task::tick().await;
    assert_eq!(text("state"), LOST);
    assert_eq!(part("state").class_name(), "state bad");
    assert!(text("version").starts_with('v'));
    assert_eq!(text("rows"), "");

    set_status.set(Some(Status {
        version: "9.8.7".into(),
        uptime_s: 1,
        engine: Engine {
            state: EngineState::Drawing,
            showing: vec!["Radujme sa!".into()],
            ..Engine::default()
        },
        output: Output {
            state: OutputState::Unavailable,
            error: Some("no NDI <b>here</b>".into()),
            ..Output::default()
        },
        midi: Midi::default(),
        songs: Songs::default(),
        event: Event::default(),
    }));
    leptos::task::tick().await;
    assert_eq!(text("version"), "v9.8.7");
    assert_eq!(
        text("state"),
        "Kreslí, ale nevysiela".to_owned() + "no NDI <b>here</b>"
    );
    assert_eq!(part("state").class_name(), "state attention");
    assert!(text("rows").contains("Radujme sa!"));

    set_status.set(None);
    leptos::task::tick().await;
    assert_eq!(text("state"), LOST);
}
