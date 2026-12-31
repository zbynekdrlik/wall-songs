//! The page in a real browser (`wasm-bindgen-test`, headless Chrome in CI).
#![cfg(target_arch = "wasm32")]

use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use ws_api::{
    Engine, EngineState, Event, EventSong, EventState, Lights, LightsTempo, Midi, Output,
    OutputState, PowerState, Presenter, Readiness, Show, Songs, Sound, Start, Status, Wall,
};
use ws_ui::{Asked, LOST, Page};

wasm_bindgen_test_configure!(run_in_browser);

fn there(name: &str) -> Option<leptos::web_sys::Element> {
    document()
        .query_selector(&format!("[data-testid={name}]"))
        .unwrap()
}

fn part(name: &str) -> leptos::web_sys::Element {
    there(name).unwrap_or_else(|| panic!("no {name}"))
}

fn text(name: &str) -> String {
    part(name).text_content().unwrap_or_default()
}

#[wasm_bindgen_test]
async fn the_page_follows_the_state() {
    // Leptos updates the page on its async executor; without one nothing would change.
    let _ = any_spawner::Executor::init_wasm_bindgen();
    let (status, set_status) = signal(None);
    let asked = RwSignal::new(Asked::default());
    let taps = RwSignal::new(0);
    let on = Callback::new(move |()| taps.update(|taps| *taps += 1));
    let chosen = RwSignal::new(None);
    let show = Callback::new(move |one: Show| chosen.set(Some(one)));
    let followed = RwSignal::new(None);
    let follow = Callback::new(move |on: bool| followed.set(Some(on)));
    mount_to_body(move || {
        view! { <Page status=status asked=asked on=on show=show follow=follow/> }
    });
    leptos::task::tick().await;
    assert_eq!(text("state"), LOST);
    assert_eq!(part("state").class_name(), "state bad");
    assert!(text("version").starts_with('v'));
    assert_eq!(text("rows"), "");

    let song = |number, title: &str, readiness| EventSong {
        number,
        title: title.into(),
        bpm: None,
        readiness,
    };
    set_status.set(Some(Status {
        version: "9.8.7".into(),
        uptime_s: 1,
        state: PowerState::On,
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
        sound: Sound::default(),
        backgrounds: None,
        presenter: Presenter::default(),
        songs: Songs::default(),
        event: Event {
            state: EventState::Known,
            error: None,
            slides_error: None,
            words_error: None,
            songs: vec![
                song(900, "Koleda", Readiness::Ready { compared: true }),
                song(54, "Nová <i>", Readiness::Textless),
            ],
            unknown: vec!["Bez čísla".into()],
        },
        https: None,
        wall: None,
        lights: None,
    }));
    leptos::task::tick().await;
    assert_eq!(text("version"), "v9.8.7");
    // The headline, its reason, and then everything else that is wrong.
    let state = [
        "Obraz sa kreslí, ale nevysiela",
        "no NDI <b>here</b>",
        "Skladba akcie nie je pripravená: 054 Nová <i>",
    ];
    assert_eq!(text("state"), state.concat());
    assert_eq!(part("state").class_name(), "state bad");
    assert!(text("rows").contains("Radujme sa!"));
    // The worst first above, the order of the event below.
    assert_eq!(text("kinds"), "Bez textu: 054Pripravené: 900");
    let songs = part("songs").children();
    assert_eq!(songs.length(), 2);
    let song = |i| songs.item(i).unwrap();
    assert_eq!(song(0).class_name(), "good");
    assert_eq!(song(0).text_content().unwrap(), "900KoledaPripravená.");
    assert_eq!(song(1).class_name(), "bad");
    let without = "054Nová <i>Nemá text: ani frázy pre noty z Abletonu, ani slajdy v Presenteri.";
    assert_eq!(song(1).text_content().unwrap(), without);
    assert!(text("event").contains("bez čísla skladby: Bez čísla"));

    assert!(there("on").is_none(), "it is on");

    // Off: one line and the way back, and nothing about what is not there.
    let turned = |state| {
        set_status.update(|status| status.as_mut().unwrap().state = state);
        leptos::task::tick()
    };
    turned(PowerState::Off).await;
    assert_eq!(text("state"), "VypnutéZapnúť");
    assert_eq!(part("state").class_name(), "state off");
    assert_eq!(text("rows"), "");
    assert!(there("event").is_none());
    let button: leptos::web_sys::HtmlButtonElement = part("on").dyn_into().unwrap();
    button.click();
    assert_eq!(taps.get_untracked(), 1);
    asked.set(Asked::Waiting);
    leptos::task::tick().await;
    assert!(button.disabled(), "one tap is enough");
    asked.set(Asked::Refused("fps: x".into()));
    leptos::task::tick().await;
    assert!(!button.disabled());
    assert_eq!(text("state"), "VypnutéNedá sa zapnúť: fps: xZapnúť");
    turned(PowerState::On).await;
    assert_eq!(text("state"), state.concat());
    turned(PowerState::Off).await;
    assert_eq!(text("state"), "VypnutéZapnúť", "the old reason is over");

    assert!(there("wall").is_none(), "there is nothing to choose from");
    set_status.update(|status| {
        status.as_mut().unwrap().wall = Some(Wall {
            shows: Some(Show::WallSongs),
            receivers: [1, 1],
            resolume: Some(true),
            ours: Some(false),
            ..Wall::default()
        });
    });
    leptos::task::tick().await;
    let wall = ["Na stene", "Resolumevysiela", "wall-songsnevysiela"].concat();
    assert_eq!(
        text("wall"),
        format!(
            "{wall}Na stene je wall-songs. Resolume beží popri ňom a berie výkon počítača, zavri ho, keď ho netreba."
        )
    );
    let first = part("wall").query_selector("button").unwrap().unwrap();
    first
        .dyn_into::<leptos::web_sys::HtmlElement>()
        .unwrap()
        .click();
    assert_eq!(chosen.get_untracked(), Some(Show::Resolume));
    set_status.update(|status| {
        let wall = status.as_mut().unwrap().wall.as_mut().unwrap();
        wall.start = Start::Never;
    });
    leptos::task::tick().await;
    assert_eq!(
        text("wall"),
        "Na steneNa stene je wall-songs. Resolume pre piesne na tomto počítači nie je.",
        "without a button"
    );

    assert!(there("lights").is_none(), "nobody follows the lights");
    let lights = |on, allowed| {
        let lights = Lights {
            on,
            allowed: Some(allowed),
            scene: Some("Zlatá".into()),
            ours: true,
            tempo: Some(LightsTempo {
                bpm: 128.0,
                ours: true,
            }),
            closed: false,
            error: None,
        };
        set_status.update(|status| status.as_mut().unwrap().lights = Some(lights));
        leptos::task::tick()
    };
    lights(true, false).await;
    let button = part("lights").query_selector("button").unwrap().unwrap();
    let button: leptos::web_sys::HtmlElement = button.dyn_into().unwrap();
    let pressed = || button.get_attribute("aria-pressed").unwrap();
    assert_eq!(pressed(), "true");
    let told = "Svieti Zlatá, spustila ju skladba. Tempo 128 majú zo skladby. \
                Osvetľovač má skladby na svojom pulte vypnuté.";
    assert!(text("lights").ends_with(told), "{}", text("lights"));
    button.click();
    assert_eq!(followed.get_untracked(), Some(false));
    lights(false, true).await;
    // The same button: a finger may still be on it.
    assert_eq!(pressed(), "false");
    button.click();
    assert_eq!(followed.get_untracked(), Some(true));

    set_status.set(None);
    leptos::task::tick().await;
    assert!(there("wall").is_none());
    assert_eq!(text("state"), LOST);
    assert!(there("event").is_none(), "nobody knows it now");
}
