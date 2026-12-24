//! The real sound of the film: where it is known, the piece of it that the service gives, and the
//! player, which is then the clock of the film.

use super::view::Desk;
use super::view::sound::Sound;
use super::{TRY_AGAIN, address, ask, read, sleep};
use crate::prepare::takes::{Real, taken};
use crate::prepare::words::Trouble;
use crate::prepare::work::Work;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortController, AbortSignal, Blob, DomException, HtmlAudioElement, Url};
use ws_api::prepare::Question;
use ws_api::prepare::takes::{Lack, Takes};

/// Asks where the phrases of the song are in a recording, with `before` those of the version
/// before the one that is saved. What was known stays until then.
pub fn find(sound: Sound, number: u16, before: bool) {
    let turn = sound.asked.with_value(|asked| asked + 1);
    sound.asked.set_value(turn);
    spawn_local(async move {
        let what = if before {
            "/takes?before=true"
        } else {
            "/takes"
        };
        let address = address(number, what);
        let takes = loop {
            let answer = match ask::<()>("GET", &address, None, None).await {
                Ok(answer) => read::<Takes>(answer).await,
                Err(e) => Err(e),
            };
            if sound.asked.get_value() != turn {
                return;
            }
            match answer {
                Ok(takes) => break takes,
                Err(Trouble::Lost) => sleep(TRY_AGAIN).await,
                // What is wrong with the song is told by whoever opens it.
                Err(_) => break Takes::default(),
            }
        };
        let is_new = |now: &Option<Takes>| now.as_ref() != Some(&takes);
        if sound.takes.with_untracked(is_new) {
            sound.takes.set(Some(takes));
        }
    });
}

/// A film has come that was drawn for a question about a phrase of the song `number`. Returns
/// whether it is of another place than the one before.
pub fn shown(
    sound: Sound,
    number: u16,
    question: Option<&Question>,
    pictures: u32,
    lack: Option<Lack>,
) -> bool {
    if let (Some(Lack::Phrase), Some(question)) = (lack, question) {
        // The band has played the song again meanwhile: the newest recording is another one.
        find(sound, number, question.draft.before);
    }
    let real = question.filter(|_| lack.is_none()).and_then(|question| {
        let its = |takes: &Takes| {
            let mut places = taken(takes, question)?.places.iter();
            places.find(|take| Some(take.at) == question.take).copied()
        };
        let take = sound.takes.with_untracked(|takes| its(takes.as_ref()?))?;
        let question = question.clone();
        Some(Real {
            take,
            question,
            pictures,
        })
    });
    let place = |real: &Option<Real>| real.as_ref().map(|real| real.take.at);
    let is_other = place(&real) != sound.real.with_untracked(place);
    sound.failed.set(false);
    sound.lack.set(lack);
    sound.real.set(real);
    is_other
}

/// The second of the film by the player, while it leads.
pub fn time(sound: Sound) -> Option<f64> {
    let leads = untrack(|| sound.leads());
    let player = sound.player.get_untracked().filter(|_| leads)?;
    Some(player.current_time())
}

/// Gets the sound of the film once somebody wants to hear it, and plays it as long as the film
/// plays and the page is seen.
pub fn play(desk: Desk, number: u16) {
    let sound = desk.sound;
    let running = StoredValue::new_local(None::<AbortController>);
    // What is wanted and not there yet.
    let missing = Memo::new(move |_| {
        let real = sound.real.get().filter(|_| sound.on.get())?;
        (sound.loaded.get() != Some(real.key())).then_some(real)
    });
    Effect::new(move |before: Option<Option<_>>| {
        let missing = missing.get();
        // Another motion does not change what is heard, but the version that is not the newest
        // any more is refused.
        let key = missing.as_ref().map(|real| {
            let version = real.question.draft.version.clone();
            (real.key(), version)
        });
        if before.as_ref() == Some(&key) {
            return key;
        }
        running.update_value(|running| {
            if let Some(running) = running.take() {
                running.abort();
            }
        });
        if let (Some(real), Ok(control)) = (missing, AbortController::new()) {
            let signal = control.signal();
            running.set_value(Some(control));
            spawn_local(async move { load(desk, number, &real, &signal).await });
        }
        key
    });

    let seen = RwSignal::new(true);
    window_event_listener_untyped("visibilitychange", move |_| {
        seen.set(!document().hidden());
    });
    let runs = Memo::new(move |_| sound.leads() && desk.playing.get() && seen.get());
    Effect::new(move |_| {
        let Some(player) = sound.player.get() else {
            return;
        };
        if runs.get() {
            start(sound, &player, desk.time.get_untracked());
        } else if let Err(e) = player.pause() {
            leptos::logging::warn!("the sound cannot be stopped: {e:?}");
        }
    });
}

fn start(sound: Sound, player: &HtmlAudioElement, time: f64) {
    player.set_current_time(time);
    let playing = player.play();
    spawn_local(async move {
        let refused = match playing {
            Ok(playing) => JsFuture::from(playing).await.err(),
            Err(e) => Some(e),
        };
        let name = |e: JsValue| e.dyn_into::<DomException>().ok().map(|e| e.name());
        // It was stopped before it had begun.
        if refused.is_some_and(|e| name(e).as_deref() != Some("AbortError")) {
            // The browser wants another tap.
            sound.on.set(false);
        }
    });
}

async fn load(desk: Desk, number: u16, real: &Real, signal: &AbortSignal) {
    let address = address(number, "/sound");
    let answer = ask("POST", &address, Some(&real.question), Some(signal)).await;
    if signal.aborted() {
        return;
    }
    let sound = desk.sound;
    let file = match answer {
        Ok(answer) => file(&answer).await,
        Err(Trouble::Stale) => {
            let version = |work: &Option<Work>| Some(work.as_ref()?.draft().version);
            let now = desk.work.with_untracked(version);
            let is_saved = now.as_ref() != Some(&real.question.draft.version);
            // Saved on this page meanwhile: the next film brings its own question.
            if !is_saved && !desk.busy.get_untracked() {
                sound.on.set(false);
                desk.trouble.set(Some(Trouble::Stale));
            }
            return;
        }
        // The band has played the song again since the film was drawn.
        Err(Trouble::Unheard(lack)) => {
            sound.forget();
            sound.lack.set(Some(lack));
            return find(sound, number, real.question.draft.before);
        }
        Err(trouble) => Err(JsValue::from_str(&trouble.text())),
    };
    if signal.aborted() {
        return;
    }
    let (Ok(file), Some(player)) = (&file, sound.player.get_untracked()) else {
        leptos::logging::warn!("the sound did not come: {file:?}");
        sound.on.set(false);
        return sound.failed.set(true);
    };
    let old = player.src();
    player.set_src(file);
    player.set_loop(true);
    // The browser would keep it as long as the page is open.
    if !old.is_empty()
        && let Err(e) = Url::revoke_object_url(&old)
    {
        leptos::logging::warn!("the old sound stays: {e:?}");
    }
    sound.loaded.set(Some(real.key()));
}

/// The sound in the memory of the browser, by its address there.
async fn file(answer: &web_sys::Response) -> Result<String, JsValue> {
    let blob: Blob = JsFuture::from(answer.blob()?).await?.dyn_into()?;
    Url::create_object_url_with_blob(&blob)
}
