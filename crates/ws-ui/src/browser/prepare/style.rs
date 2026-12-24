//! The page `/prepare/style` in the browser: what it asks the service, and the pictures of the
//! songs after every change.

use super::view::Act;
use super::view::style::{StylePage, Table};
use super::{PAUSE, TURN, ask, guard, read, sleep, turned_on};
use crate::browser::TRY_AGAIN;
use crate::prepare::film::Sheet;
use crate::prepare::look::Styling;
use crate::prepare::words::Trouble;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::wasm_bindgen::{JsCast, JsValue};
use std::time::Duration;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortController, AbortSignal, Blob, Response, Url};
use ws_api::prepare::{EventStyle, Posters};

const STYLE: &str = "/api/prepare/style";

pub fn page() {
    let table = Table::new();
    let unsaved = move || {
        let styling = table.styling;
        styling.with_untracked(|styling| styling.as_ref().is_some_and(Styling::unsaved))
    };
    let (sure, leave) = guard(unsaved);
    let act = Callback::new(move |act| match act {
        Act::Save => save(table),
        Act::Again => {
            if sure() {
                open(table, false);
            }
        }
        Act::Before => open(table, true),
        // Nothing here is possible only in the file, and an AI makes no styles here.
        Act::Restore(_) | Act::Wish => {}
        // The pictures that wait for it come by themselves.
        Act::TurnOn => spawn_local(async move {
            if let Some(why) = turned_on().await {
                table.trouble.set(Some(Trouble::Refused(why)));
            }
        }),
    });
    mount_to_body(move || {
        open(table, false);
        follow(table);
        view! { <StylePage table=table act=act leave=leave/> }
    });
}

/// Reads the style; with `before` the version before the one that counts.
fn open(table: Table, before: bool) {
    table.busy.set(true);
    spawn_local(async move {
        let address = match before {
            true => format!("{STYLE}?before=true"),
            false => STYLE.into(),
        };
        let told = loop {
            let answer = match ask::<()>("GET", &address, None, None).await {
                Ok(answer) => read::<EventStyle>(answer).await,
                Err(e) => Err(e),
            };
            match answer {
                Err(Trouble::Lost) => {
                    table.trouble.set(Some(Trouble::Lost));
                    sleep(TRY_AGAIN).await;
                }
                answer => break answer,
            }
        };
        match told {
            Ok(told) => {
                table.trouble.set(None);
                let styling = match before {
                    true => Styling::before(told),
                    false => Styling::new(told),
                };
                table.styling.set(Some(styling));
            }
            Err(trouble) => table.trouble.set(Some(trouble)),
        }
        table.busy.set(false);
    });
}

fn save(table: Table) {
    let draft = table.styling;
    let Some(draft) = draft.with_untracked(|styling| Some(styling.as_ref()?.draft())) else {
        return;
    };
    table.busy.set(true);
    spawn_local(async move {
        let answer = match ask("PUT", STYLE, Some(&draft), None).await {
            Ok(answer) => read::<EventStyle>(answer).await,
            Err(e) => Err(e),
        };
        match answer {
            Ok(told) => {
                table.trouble.set(None);
                table.styling.set(Some(Styling::new(told)));
            }
            // Nothing is saved, and nothing is lost: the changes are still on the page.
            Err(Trouble::Lost) => {
                let why = "služba neodpovedá, skús to ešte raz".into();
                table.trouble.set(Some(Trouble::Refused(why)));
            }
            Err(trouble) => table.trouble.set(Some(trouble)),
        }
        table.busy.set(false);
    });
}

/// Draws the songs again after every change of the style.
fn follow(table: Table) {
    let question = Memo::new(move |_| {
        table
            .styling
            .with(|styling| styling.as_ref().and_then(Styling::question))
    });
    // Counts the questions, so that an answer to an old one is not taken for the newest.
    let newest = StoredValue::new(0_u32);
    let running = StoredValue::new_local(None::<AbortController>);
    Effect::new(move |asked: Option<bool>| {
        let question = question.get();
        let turn = newest.with_value(|turn| turn + 1);
        newest.set_value(turn);
        running.update_value(|running| {
            if let Some(running) = running.take() {
                running.abort();
            }
        });
        table.waiting.set(question.is_some());
        let (Some(question), Ok(control)) = (question, AbortController::new()) else {
            return false;
        };
        let signal = control.signal();
        running.set_value(Some(control));
        // What was wrong before this change need not be wrong any more.
        let refused = |trouble: &Option<Trouble>| matches!(trouble, Some(Trouble::Refused(_)));
        if table.trouble.with_untracked(refused) {
            table.trouble.set(None);
        }
        let is_newest = move || newest.get_value() == turn;
        let pause = if asked == Some(true) {
            PAUSE
        } else {
            Duration::ZERO
        };
        set_timeout(
            move || {
                if !is_newest() {
                    return;
                }
                spawn_local(async move {
                    let drawn = drawn(table, &question, &signal, is_newest).await;
                    if !is_newest() {
                        return;
                    }
                    match drawn {
                        Ok(sheet) => show(table, sheet),
                        Err(trouble) => table.trouble.set(Some(trouble)),
                    }
                    table.waiting.set(false);
                });
            },
            pause,
        );
        true
    });
}

fn show(table: Table, sheet: (Sheet, String)) {
    let old = table.sheet.try_update(|now| now.replace(sheet)).flatten();
    if let Some((_, old)) = old {
        // It is large: the browser would keep it as long as the page is open.
        let _ = Url::revoke_object_url(&old);
    }
    let is_over = |trouble: &Option<Trouble>| matches!(trouble, Some(Trouble::Off | Trouble::Lost));
    if table.trouble.with_untracked(is_over) {
        table.trouble.set(None);
    }
}

/// The sheet with the pictures. It waits as long as wall-songs is off or does not answer.
async fn drawn(
    table: Table,
    question: &Posters,
    signal: &AbortSignal,
    is_newest: impl Fn() -> bool,
) -> Result<(Sheet, String), Trouble> {
    let mut address = format!("{STYLE}/look");
    loop {
        let answer = ask("POST", &address, Some(question), Some(signal)).await;
        if !is_newest() {
            return Err(Trouble::Lost);
        }
        let pause = match answer {
            // Somebody else has asked for a newer film: this one waits its turn.
            Ok(answer) if answer.status() == 204 => {
                address = format!("{STYLE}/look?wait=true");
                TURN
            }
            Ok(answer) => {
                return picture(&answer)
                    .await
                    .map_err(|e| Trouble::Refused(format!("obraz sa nedá ukázať ({e:?})")));
            }
            Err(trouble @ (Trouble::Off | Trouble::Lost)) => {
                table.trouble.set(Some(trouble));
                TRY_AGAIN
            }
            Err(trouble) => return Err(trouble),
        };
        sleep(pause).await;
        if !is_newest() {
            return Err(Trouble::Lost);
        }
    }
}

async fn picture(answer: &Response) -> Result<(Sheet, String), JsValue> {
    let headers = answer.headers();
    let fact = |name: &str| headers.get(name).ok().flatten()?.parse().ok();
    let sheet = Sheet::new(fact).ok_or("no facts about the pictures")?;
    let blob: Blob = JsFuture::from(answer.blob()?).await?.dyn_into()?;
    Ok((sheet, Url::create_object_url_with_blob(&blob)?))
}
