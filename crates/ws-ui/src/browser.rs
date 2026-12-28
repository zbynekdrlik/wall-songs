//! The start of the page in the browser, what the service pushes over its WebSockets, and the way
//! of a tap to it, also of the one that turns it on.

mod hall;
mod prepare;

use crate::live::LivePage;
use crate::prepare::{Page as Prepared, page_of};
use crate::{Asked, LOST, Page, refusal};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::time::Duration;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{MessageEvent, RequestInit, Response, WebSocket};
use ws_api::{LightsWish, Live, Show, Status, Tap};

const TRY_AGAIN: Duration = Duration::from_secs(2);
/// The service speaks every second. A connection that is silent this long is dead even when the
/// browser does not know yet.
const SILENCE: Duration = Duration::from_secs(5);
/// The previews are smooth enough with this and easy for a tablet.
const PREVIEW: Duration = Duration::from_millis(40);

/// What one address pushes.
trait Pushed: DeserializeOwned + Send + Sync + 'static {
    const PATH: &str;
    fn version(&self) -> &str;
}

impl Pushed for Status {
    const PATH: &str = "/api/ws";
    fn version(&self) -> &str {
        &self.version
    }
}

impl Pushed for Live {
    const PATH: &str = "/api/live/ws";
    fn version(&self) -> &str {
        &self.version
    }
}

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    let path = window().location().pathname().unwrap_or_default();
    // These pages follow no state: a page that loads itself again would lose what is not saved.
    match page_of(&path) {
        Some(Prepared::Song(number)) => return prepare::song(number),
        Some(Prepared::Songs) => return prepare::songs(),
        Some(Prepared::Style) => return prepare::style::page(),
        None => {}
    }
    let (status, set_status) = signal(None);
    connect::<Status>(set_status, StoredValue::new(None));
    let show = |show: Show| send("PUT", "/api/wall", serde_json::json!({ "show": show }));
    let show = Callback::new(show);
    let follow = |on: bool| send("PUT", "/api/lights", LightsWish { on });
    let follow = Callback::new(follow);
    if path.trim_end_matches('/') == "/live" {
        let (live, set_live) = signal(None);
        connect::<Live>(set_live, StoredValue::new(None));
        let now = clock();
        let tap = Callback::new(|tap: Tap| send("POST", "/api/live/tap", tap));
        let senses = hall::senses();
        mount_to_body(move || {
            view! {
                <LivePage
                    status=status
                    live=live
                    senses=senses
                    now=now
                    tap=tap
                    show=show
                    follow=follow
                />
            }
        });
    } else {
        let asked = RwSignal::new(Asked::default());
        let on = Callback::new(move |()| turn_on(asked));
        mount_to_body(move || {
            view! { <Page status=status asked=asked on=on show=show follow=follow/> }
        });
    }
}

/// Seconds that run; they stand still, with the text on, for who does not want moving pictures.
fn clock() -> ReadSignal<f64> {
    let (now, set_now) = signal(2.0);
    if !stands_still() {
        let seconds = PREVIEW.as_secs_f64();
        set_interval(move || set_now.update(|now| *now += seconds), PREVIEW);
    }
    now
}

/// Somebody does not want moving pictures.
fn stands_still() -> bool {
    let still = window().match_media("(prefers-reduced-motion: reduce)");
    still.ok().flatten().is_some_and(|query| query.matches())
}

fn send(method: &'static str, path: &'static str, tap: impl Serialize + 'static) {
    leptos::task::spawn_local(async move {
        if let Err(e) = arrives(method, path, &tap).await {
            leptos::logging::error!("the tap did not arrive: {e:?}");
        }
    });
}

async fn arrives(method: &str, path: &str, tap: &impl Serialize) -> Result<(), JsValue> {
    let body = serde_json::to_string(tap).map_err(|e| e.to_string())?;
    let answer = ask(method, path, &body).await?;
    match answer.ok() {
        true => Ok(()),
        false => Err(format!("the service answered {}", answer.status()).into()),
    }
}

fn turn_on(asked: RwSignal<Asked>) {
    asked.set(Asked::Waiting);
    leptos::task::spawn_local(async move {
        asked.set(turned_on().await.map_or(Asked::Nothing, Asked::Refused));
    });
}

/// Turns wall-songs on. Returns why it was refused.
async fn turned_on() -> Option<String> {
    match ask("PUT", "/api/state", r#"{"state":"on"}"#).await {
        Ok(answer) if answer.ok() => None,
        Ok(answer) => {
            let text = async { JsFuture::from(answer.text().ok()?).await.ok()?.as_string() };
            let text = text.await.unwrap_or_default();
            Some(refusal(answer.status(), &text))
        }
        Err(_) => Some(LOST.into()),
    }
}

async fn ask(method: &str, path: &str, body: &str) -> Result<Response, JsValue> {
    let init = RequestInit::new();
    init.set_method(method);
    init.set_body(&body.into());
    let headers = web_sys::Headers::new()?;
    headers.set("content-type", "application/json")?;
    init.set_headers(&headers);
    let answer = window().fetch_with_str_and_init(path, &init);
    JsFuture::from(answer).await?.dyn_into()
}

async fn sleep(time: Duration) {
    let time = i32::try_from(time.as_millis()).unwrap_or(i32::MAX);
    let promise = js_sys::Promise::new(&mut |done, _| {
        // Without a timer it goes on at once, which is still right.
        if window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&done, time)
            .is_err()
        {
            let _ = done.call0(&JsValue::NULL);
        }
    });
    let _ = JsFuture::from(promise).await;
}

/// Until the browser draws the page again. It does not while nobody sees it.
async fn frame() {
    let promise = js_sys::Promise::new(&mut |done, _| {
        if window().request_animation_frame(&done).is_err() {
            let _ = done.call0(&JsValue::NULL);
        }
    });
    let _ = JsFuture::from(promise).await;
}

/// The address of a WebSocket of the service.
fn at(path: &str) -> String {
    let location = window().location();
    let host = location.host().unwrap_or_default();
    let secure = location.protocol().is_ok_and(|p| p == "https:");
    let scheme = if secure { "wss" } else { "ws" };
    format!("{scheme}://{host}{path}")
}

/// Opens one connection; when it ends, the next one is opened after a pause.
fn connect<T: Pushed>(set: WriteSignal<Option<T>>, version: StoredValue<Option<String>>) {
    let again = move || {
        set.set(None);
        set_timeout(move || connect(set, version), TRY_AGAIN);
    };
    let Ok(socket) = WebSocket::new(&at(T::PATH)) else {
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
        if text.is_empty() {
            // Nothing changed, the service is there.
            return;
        }
        match serde_json::from_str::<T>(&text) {
            Ok(news) => {
                let known = version.get_value();
                if known.is_some_and(|known| known != news.version()) {
                    // The service was updated while this page was open: get its new page.
                    let _ = window().location().reload();
                }
                version.set_value(Some(news.version().into()));
                set.set(Some(news));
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
