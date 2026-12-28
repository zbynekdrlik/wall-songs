//! The pages of wall-songs: `/` shows the state, `/live` is for the operator during a song, and
//! `/prepare` for whoever works on the songs before.
//! The picture is drawn and sent whether a page is open or not.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod event;
pub mod lights;
pub mod live;
pub mod prepare;
pub mod preview;
pub mod rows;
pub mod wall;

use event::EventPart;
use leptos::prelude::*;
use lights::TheLights;
use wall::OnTheWall;
use ws_api::{Health, Show, Status, Trouble};

pub const LOST: &str = "Služba neodpovedá";

/// What became of the wish to turn it on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Asked {
    #[default]
    Nothing,
    Waiting,
    /// With the reason that the service gave.
    Refused(String),
}

/// Why the service did not turn it on, from the number and the text of its answer. Another change
/// is an ordinary case, so a person can read it; the rest is for whoever repairs it.
pub fn refusal(number: u16, text: &str) -> String {
    if number == 409 {
        return "práve sa robí iná zmena, skús to o chvíľu".into();
    }
    let said: Option<serde_json::Value> = serde_json::from_str(text).ok();
    let said = said.and_then(|said| said["error"].as_str().map(String::from));
    said.unwrap_or_else(|| number.to_string())
}

/// The colour of the state; `None` while the service does not answer.
pub(crate) fn state_class(status: Option<&Status>) -> &'static str {
    if status.is_some_and(Status::is_off) {
        return "state off";
    }
    match status.map(Status::health) {
        Some(Health::Ok) => "state good",
        Some(Health::Warn) => "state attention",
        Some(Health::Bad) | None => "state bad",
    }
}

/// The state while it is on. Without it everything would only say that nothing is there.
fn working(status: Option<&Status>) -> Option<Status> {
    status.filter(|status| !status.is_off()).cloned()
}

/// The reason of the worst trouble, which is the headline, and then all the others.
fn beside_the_headline(status: &Status) -> Vec<String> {
    let troubles = status.troubles();
    let (worst, others) = troubles.split_at(troubles.len().min(1));
    let why = worst.iter().filter_map(|trouble| trouble.why.clone());
    why.chain(others.iter().map(Trouble::sentence)).collect()
}

/// The whole page. `status` is `None` while the service does not answer. `on` turns wall-songs on
/// and tells about it in `asked`; `show` chooses what is on the wall, and `follow` whether the
/// songs change the lights.
#[component]
pub fn Page(
    #[prop(into)] status: Signal<Option<Status>>,
    asked: RwSignal<Asked>,
    on: Callback<()>,
    show: Callback<Show>,
    follow: Callback<bool>,
) -> impl IntoView {
    let version = move || {
        status.with(|status| match status {
            Some(status) => format!("v{}", status.version),
            None => format!("v{}", env!("CARGO_PKG_VERSION")),
        })
    };
    let class = move || status.with(|status| state_class(status.as_ref()));
    let headline = move || status.with(|s| s.as_ref().map_or(LOST, Status::headline));
    let off = Memo::new(move |_| status.with(|s| s.as_ref().is_some_and(Status::is_off)));
    let working = move || status.with(|status| working(status.as_ref()));
    let turn_on = move || off.get().then(|| view! { <TurnOn asked=asked on=on/> });
    let errors = move || {
        status.with(|status| {
            let lines = status.iter().flat_map(beside_the_headline);
            lines.map(|line| view! { <p>{line}</p> }).collect_view()
        })
    };
    // The state comes every second, the list is made again only when it changes.
    let event = Memo::new(move |_| working().map(|status| status.event));
    let event = move || event.get().map(|event| view! { <EventPart event=event/> });
    let table = move || {
        let rows = working().iter().flat_map(rows::rows).collect::<Vec<_>>();
        let row = |(name, value)| view! { <div><dt>{name}</dt><dd>{value}</dd></div> };
        rows.into_iter().map(row).collect_view()
    };
    view! {
        <header>
            <h1>"wall-songs"</h1>
            <span class="version" data-testid="version">{version}</span>
            <nav>
                <a href="/prepare">"príprava skladieb"</a>
                <a href="/live">"živé ovládanie"</a>
            </nav>
        </header>
        <section class=class data-testid="state" aria-live="polite">
            <strong>{headline}</strong>
            {errors}
            {turn_on}
        </section>
        <div class="controls">
            <OnTheWall status=status show=show/>
            <TheLights status=status follow=follow/>
        </div>
        {event}
        <dl data-testid="rows">{table}</dl>
        <footer>
            "Obraz ide cez NDI®. NDI® je registrovaná ochranná známka Vizrt NDI AB, "
            <a href="https://ndi.video">"ndi.video"</a>
            "."
        </footer>
    }
}

/// The way back for whoever stands at the wall. Off is only for dcontroller: a wrong tap here
/// would cost the picture in the middle of an event.
#[component]
pub(crate) fn TurnOn(asked: RwSignal<Asked>, on: Callback<()>) -> impl IntoView {
    // What was refused the last time it was off is over.
    asked.set(Asked::Nothing);
    let refused = move || match asked.get() {
        Asked::Refused(why) => Some(view! { <p>{format!("Nedá sa zapnúť: {why}")}</p> }),
        Asked::Nothing | Asked::Waiting => None,
    };
    view! {
        {refused}
        <button
            data-testid="on"
            disabled=move || asked.get() == Asked::Waiting
            on:click=move |_| on.run(())
        >
            "Zapnúť"
        </button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::{Engine, EngineState, Midi, MidiState, Output, OutputState, PowerState};

    #[test]
    fn a_refusal_says_why() {
        let busy = refusal(409, r#"{"error":"another change is being made"}"#);
        assert_eq!(busy, "práve sa robí iná zmena, skús to o chvíľu");
        assert_eq!(refusal(400, r#"{"error":"fps: x"}"#), "fps: x");
        for text in ["", "{}", "<html>"] {
            assert_eq!(refusal(500, text), "500");
        }
    }

    #[test]
    fn the_colour_says_how_the_service_is() {
        assert_eq!(state_class(None), "state bad");
        let class = |engine, output| {
            let status = Status {
                engine: Engine {
                    state: engine,
                    ..Engine::default()
                },
                output: Output {
                    state: output,
                    rate: Some(60.0),
                    ..Output::default()
                },
                ..Status::default()
            };
            state_class(Some(&status))
        };
        let drawing = EngineState::Drawing;
        assert_eq!(class(drawing, OutputState::Sending), "state good");
        let waiting = class(drawing, OutputState::Starting);
        assert_eq!(waiting, "state attention");
        assert_eq!(class(drawing, OutputState::Unavailable), "state bad");
        let failed = class(EngineState::Failed, OutputState::Sending);
        assert_eq!(failed, "state bad");
        let off = Status {
            state: PowerState::Off,
            ..Status::default()
        };
        assert_eq!(state_class(Some(&off)), "state off");
        assert_eq!(working(Some(&off)), None);
        let on = Status::default();
        assert_eq!(working(Some(&on)), Some(on));
    }

    #[test]
    fn beside_the_headline_stands_its_reason_and_everything_else() {
        let mut status = Status {
            engine: Engine {
                state: EngineState::Drawing,
                ..Engine::default()
            },
            output: Output {
                state: OutputState::Sending,
                rate: Some(60.0),
                ..Output::default()
            },
            ..Status::default()
        };
        assert!(beside_the_headline(&status).is_empty());
        status.midi = Midi {
            state: MidiState::Missing,
            ..Midi::default()
        };
        assert!(
            beside_the_headline(&status).is_empty(),
            "there is no reason"
        );
        status.midi.error = Some("no port".into());
        assert_eq!(beside_the_headline(&status), ["no port"]);
        status.output.state = OutputState::Unavailable;
        status.output.error = Some("no NDI".into());
        let expected = ["no NDI", "Chýba MIDI port: no port"];
        assert_eq!(beside_the_headline(&status), expected);
    }
}
