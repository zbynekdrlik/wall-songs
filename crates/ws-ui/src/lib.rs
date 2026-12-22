//! The two pages of wall-songs: `/` shows the state, `/live` is for the operator during a song.
//! The picture is drawn and sent whether a page is open or not.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod event;
pub mod live;
pub mod preview;
pub mod rows;

use event::EventPart;
use leptos::prelude::*;
use ws_api::{Health, Status};

pub const LOST: &str = "Služba neodpovedá";

/// The colour of the state; `None` while the service does not answer.
pub(crate) fn state_class(status: Option<&Status>) -> &'static str {
    match status.map(Status::health) {
        Some(Health::Good) => "state good",
        Some(Health::Attention) => "state attention",
        Some(Health::Bad) | None => "state bad",
    }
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
            let errors = status.iter().flat_map(Status::errors);
            errors
                .map(|e| view! { <p>{e.to_string()}</p> })
                .collect_view()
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
            <a href="/live">"živé ovládanie"</a>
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
