//! The page of wall-songs. It only shows the state: the picture is drawn and sent whether a page
//! is open or not.

#[cfg(target_arch = "wasm32")]
mod live;
pub mod rows;

use leptos::prelude::*;
use ws_api::{Health, Status};

pub const LOST: &str = "Služba neodpovedá";

/// The whole page. `status` is `None` while the service does not answer.
#[component]
pub fn Page(#[prop(into)] status: Signal<Option<Status>>) -> impl IntoView {
    let version = move || {
        status.with(|status| match status {
            Some(status) => format!("v{}", status.version),
            None => format!("v{}", env!("CARGO_PKG_VERSION")),
        })
    };
    let class = move || {
        status.with(|status| match status.as_ref().map(Status::health) {
            Some(Health::Good) => "state good",
            Some(Health::Attention) => "state attention",
            Some(Health::Bad) | None => "state bad",
        })
    };
    let headline = move || status.with(|s| s.as_ref().map_or(LOST, Status::headline));
    let errors = move || {
        status.with(|status| {
            let errors = status.iter().flat_map(Status::errors);
            errors
                .map(|e| view! { <p>{e.to_string()}</p> })
                .collect_view()
        })
    };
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
        </header>
        <section class=class data-testid="state" aria-live="polite">
            <strong>{headline}</strong>
            {errors}
        </section>
        <dl data-testid="rows">{table}</dl>
        <footer>
            "Obraz ide cez NDI®. NDI® je registrovaná ochranná známka Vizrt NDI AB, "
            <a href="https://ndi.video">"ndi.video"</a>
            "."
        </footer>
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    let status = live::follow();
    mount_to_body(move || view! { <Page status=status/> });
}
