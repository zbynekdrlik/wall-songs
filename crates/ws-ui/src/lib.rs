//! The pages of wall-songs: `/` shows the state, `/live` is for the operator during a song, and
//! `/prepare` for whoever works on the songs before.
//! The picture is drawn and sent whether a page is open or not.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod event;
pub mod live;
pub mod prepare;
pub mod preview;
pub mod rows;

use event::EventPart;
use leptos::prelude::*;
use ws_api::{Health, Status, Trouble};

pub const LOST: &str = "Služba neodpovedá";

/// The colour of the state; `None` while the service does not answer.
pub(crate) fn state_class(status: Option<&Status>) -> &'static str {
    match status.map(Status::health) {
        Some(Health::Ok) => "state good",
        Some(Health::Warn) => "state attention",
        Some(Health::Bad) | None => "state bad",
    }
}

/// The reason of the worst trouble, which is the headline, and then all the others.
fn beside_the_headline(status: &Status) -> Vec<String> {
    let troubles = status.troubles();
    let (worst, others) = troubles.split_at(troubles.len().min(1));
    let why = worst.iter().filter_map(|trouble| trouble.why.clone());
    why.chain(others.iter().map(Trouble::sentence)).collect()
}

/// The whole page. `status` is `None` while the service does not answer.
#[component]
pub fn Page(#[prop(into)] status: Signal<Option<Status>>) -> impl IntoView {
    let version = move || {
        status.with(|status| match status {
            Some(status) => format!("v{}", status.version),
            None => format!("v{}", env!("CARGO_PKG_VERSION")),
        })
    };
    let class = move || status.with(|status| state_class(status.as_ref()));
    let headline = move || status.with(|s| s.as_ref().map_or(LOST, Status::headline));
    let errors = move || {
        status.with(|status| {
            let lines = status.iter().flat_map(beside_the_headline);
            lines.map(|line| view! { <p>{line}</p> }).collect_view()
        })
    };
    // The state comes every second, the list is made again only when it changes.
    let event = Memo::new(move |_| status.with(|status| status.as_ref().map(|s| s.event.clone())));
    let event = move || event.get().map(|event| view! { <EventPart event=event/> });
    let table = move || {
        status.with(|status| {
            let rows = status.iter().flat_map(rows::rows);
            rows.map(|(name, value)| view! { <div><dt>{name}</dt><dd>{value}</dd></div> })
                .collect_view()
        })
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
        </section>
        {event}
        <dl data-testid="rows">{table}</dl>
        <footer>
            "Obraz ide cez NDI®. NDI® je registrovaná ochranná známka Vizrt NDI AB, "
            <a href="https://ndi.video">"ndi.video"</a>
            "."
        </footer>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::{Engine, EngineState, Midi, MidiState, Output, OutputState};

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
