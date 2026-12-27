//! The picture of the wall and the sound of the hall in the browser.

use super::{at, frame, sleep};
use crate::live::hall::Senses;
use futures_util::StreamExt;
use futures_util::future::{AbortHandle, Either, abortable, select};
use gloo_net::websocket::{Message, futures::WebSocket};
use leptos::html::Canvas;
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};
use std::time::Duration;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortSignal, Blob, CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap, RequestInit,
    Response,
};
use wstack_listen::play;
use wstack_listen::rules::{AGAIN_MS, Act, Listen, OPENING_MS, SILENT_MS, VOLUME, gain};

/// So often a picture is asked for at most, in milliseconds. The service has no more of them.
const EVERY: f64 = 80.0;
/// The picture stands for so long before it is said.
const STANDS: f64 = 2_000.0;
/// Without an answer for so long it is asked again.
const ANSWER: u32 = 5_000;
/// The pause after no picture.
const PAUSE: Duration = Duration::from_millis(250);

/// What the page needs. The pictures come as long as somebody looks, the sound after a tap.
pub fn senses() -> Senses {
    let (canvas, seen) = (NodeRef::new(), RwSignal::new(false));
    spawn_local(look(canvas, seen));
    let hearing = Hearing {
        rules: RwSignal::default(),
        connection: StoredValue::default(),
    };
    play::set_gain(gain(VOLUME));
    // The page is the only one, so this goes on as long as it is open.
    for event in ["visibilitychange", "pointerup"] {
        let _always = window_event_listener_untyped(event, |_| play::resume());
    }
    let listen = Callback::new(move |()| {
        let acts = hearing.rules.try_update(|rules| rules.press(play::can()));
        hearing.act(acts.unwrap_or_default());
    });
    Senses {
        canvas,
        seen,
        sound: hearing.rules,
        listen,
    }
}

/// Asks for one picture after another. On a slow line there are fewer of them, and none waits.
async fn look(canvas: NodeRef<Canvas>, seen: RwSignal<bool>) {
    let mut last = f64::NEG_INFINITY;
    loop {
        // A page that nobody sees has none.
        frame().await;
        let begin = now();
        let shown = match canvas.get_untracked() {
            Some(canvas) => show(&canvas).await.unwrap_or(false),
            None => false,
        };
        if shown {
            last = now();
        }
        let is_seen = now() - last < STANDS;
        if seen.get_untracked() != is_seen {
            seen.set(is_seen);
        }
        let rest = EVERY - (now() - begin);
        sleep(match shown {
            true => Duration::from_millis(rest.max(0.0) as u64),
            false => PAUSE,
        })
        .await;
    }
}

/// `false` when there is none now.
async fn show(canvas: &HtmlCanvasElement) -> Result<bool, JsValue> {
    let init = RequestInit::new();
    init.set_signal(Some(&AbortSignal::timeout_with_u32(ANSWER)));
    let answer = window().fetch_with_str_and_init("/api/live/picture", &init);
    let answer: Response = JsFuture::from(answer).await?.dyn_into()?;
    if answer.status() != 200 {
        return Ok(false);
    }
    let blob: Blob = JsFuture::from(answer.blob()?).await?.dyn_into()?;
    let picture = window().create_image_bitmap_with_blob(&blob)?;
    let picture: ImageBitmap = JsFuture::from(picture).await?.dyn_into()?;
    let size = [picture.width(), picture.height()];
    // Setting it makes the canvas empty.
    if size != [canvas.width(), canvas.height()] {
        canvas.set_width(size[0]);
        canvas.set_height(size[1]);
    }
    let context = canvas.get_context("2d")?.ok_or("no canvas")?;
    let context: CanvasRenderingContext2d = context.dyn_into()?;
    let drawn = context.draw_image_with_image_bitmap(&picture, 0.0, 0.0);
    picture.close();
    drawn.map(|()| true)
}

/// Milliseconds since the page was opened.
fn now() -> f64 {
    window().performance().map_or(0.0, |clock| clock.now())
}

#[derive(Clone, Copy)]
struct Hearing {
    rules: RwSignal<Listen>,
    connection: StoredValue<Option<AbortHandle>>,
}

impl Hearing {
    fn act(self, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Play => play::start(),
                Act::Silence => play::stop(),
                Act::Open => self.open(),
                Act::OpenAgain(turn) => spawn_local(async move {
                    sleep(milliseconds(AGAIN_MS)).await;
                    if self.rules.with_untracked(|rules| rules.is_due(turn)) {
                        self.open();
                    }
                }),
                Act::Close => {
                    if let Some(connection) = self.connection.get_value() {
                        connection.abort();
                    }
                }
            }
        }
    }

    fn open(self) {
        let (follow, connection) = abortable(self.follow());
        self.connection.set_value(Some(connection));
        spawn_local(async move {
            // Nobody wants it any more when it was aborted.
            if follow.await.is_ok() {
                let acts = self.rules.try_update(Listen::closed);
                self.act(acts.unwrap_or_default());
            }
        });
    }

    async fn follow(self) {
        let Ok(mut socket) = WebSocket::open(&at("/api/live/sound")) else {
            return;
        };
        let mut most = OPENING_MS;
        loop {
            let silence = std::pin::pin!(sleep(milliseconds(most)));
            let Either::Left((Some(Ok(message)), _)) = select(socket.next(), silence).await else {
                return;
            };
            most = SILENT_MS;
            if let Message::Bytes(packet) = &message {
                play::feed(packet);
            }
            // Fifty come in a second, and the page changes only when something is new.
            self.rules.maybe_update(|rules| {
                let before = rules.clone();
                rules.opened();
                match message {
                    Message::Bytes(_) => rules.packet(play::player()),
                    Message::Text(why) => rules.told(why),
                }
                *rules != before
            });
        }
    }
}

fn milliseconds(count: u32) -> Duration {
    Duration::from_millis(count.into())
}
