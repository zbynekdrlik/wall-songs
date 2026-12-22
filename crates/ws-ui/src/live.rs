//! The start of the page in the browser, and the state as the service pushes it over its
//! WebSocket.

use crate::Page;
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{MessageEvent, WebSocket};
use ws_api::Status;

const TRY_AGAIN: Duration = Duration::from_secs(2);
/// The service speaks every second. A connection that is silent this long is dead even when the
/// browser does not know yet.
const SILENCE: Duration = Duration::from_secs(5);

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    let (status, set_status) = signal(None);
    connect(set_status, StoredValue::new(None));
    mount_to_body(move || view! { <Page status=status/> });
}

/// Opens one connection; when it ends, the next one is opened after a pause.
fn connect(set: WriteSignal<Option<Status>>, version: StoredValue<Option<String>>) {
    let location = window().location();
    let host = location.host().unwrap_or_default();
    let secure = location.protocol().is_ok_and(|p| p == "https:");
    let scheme = if secure { "wss" } else { "ws" };
    let again = move || {
        set.set(None);
        set_timeout(move || connect(set, version), TRY_AGAIN);
    };
    let Ok(socket) = WebSocket::new(&format!("{scheme}://{host}/api/ws")) else {
        return again();
    };

    let heard = StoredValue::new(true);
    let watched = socket.clone();
    let watch = set_interval_with_handle(
        move || {
            if !heard.get_value() {
                // This ends in `onclose` like every other end.
                let _ = watched.close();
            }
            heard.set_value(false);
        },
        SILENCE,
    );

    let message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        heard.set_value(true);
        let text = event.data().as_string().unwrap_or_default();
        match serde_json::from_str::<Status>(&text) {
            Ok(status) => {
                let known = version.get_value();
                if known.is_some_and(|known| known != status.version) {
                    // The service was updated while this page was open: get its new page.
                    let _ = window().location().reload();
                }
                version.set_value(Some(status.version.clone()));
                set.set(Some(status));
            }
            Err(e) => leptos::logging::error!("the state cannot be read: {e}"),
        }
    });
    socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
    let closed = Closure::once_into_js(move || {
        // Kept alive until the connection ends.
        drop(message);
        if let Ok(watch) = watch {
            watch.clear();
        }
        again();
    });
    socket.set_onclose(Some(closed.unchecked_ref()));
}
