//! What is known of the course of the song, and the line that goes through it: with the sound of
//! the hall where there is a recording, else in the tempo of the song.

use super::view::Desk;
use super::view::course::Line;
use super::{TRY_AGAIN, address, ask, read, sleep};
use crate::prepare::words::Trouble;
use crate::prepare::work::Side;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{DomException, HtmlAudioElement};
use ws_api::prepare::course::{Heard, Known};

/// Asks for the course whenever somebody comes to it, and again when the song was saved: other
/// phrases can be found in what was played.
pub fn follow(desk: Desk, number: u16) {
    let wanted = Memo::new(move |_| {
        let version = desk.work.with(|work| {
            let song = work.as_ref()?.song();
            (!song.by_slides).then(|| song.version.clone())
        })?;
        (desk.side.get() == Side::Course).then_some(version)
    });
    Effect::new(move |_| {
        if wanted.with(Option::is_some) {
            find(desk, number);
        }
    });
}

/// Asks for it once. What was known stays until then.
pub fn find(desk: Desk, number: u16) {
    let line = desk.line;
    let turn = line.asked.with_value(|asked| asked + 1);
    line.asked.set_value(turn);
    let address = address(number, "/course");
    spawn_local(async move {
        loop {
            let answer = match ask::<()>("GET", &address, None, None).await {
                Ok(answer) => read::<Known>(answer).await,
                Err(e) => Err(e),
            };
            if line.asked.get_value() != turn {
                return;
            }
            match answer {
                Ok(known) => {
                    if line
                        .known
                        .with_untracked(|now| now.as_ref() != Some(&known))
                    {
                        line.known.set(Some(known));
                    }
                    return;
                }
                Err(Trouble::Lost) => sleep(TRY_AGAIN).await,
                Err(trouble) => return desk.trouble.set(Some(trouble)),
            }
        }
    });
}

/// The time that the song was played whose sound there is.
pub fn sounding(known: Option<&Known>) -> Option<&Heard> {
    known?.heard.as_ref().filter(|heard| !heard.wave.is_empty())
}

/// Starts the player where the line is, and stops it.
pub fn play(desk: Desk) {
    let line = desk.line;
    Effect::new(move |_| {
        line.jumps.track();
        let playing = line.playing.get();
        let Some(player) = line.player.get() else {
            return;
        };
        let beat = line.beat.get_untracked();
        let place = line.known.with_untracked(|known| {
            let heard = sounding(known.as_ref()).filter(|heard| beat < heard.to)?;
            Some((beat - heard.from).max(0.0) * 60.0 / heard.bpm)
        });
        line.by_sound.set_value(playing && place.is_some());
        match place {
            Some(place) if playing => start(line, &player, place),
            _ => {
                if let Err(e) = player.pause() {
                    leptos::logging::warn!("the sound cannot be stopped: {e:?}");
                }
            }
        }
    });
}

fn start(line: Line, player: &HtmlAudioElement, place: f64) {
    if line.failed.get_untracked() {
        line.failed.set(false);
        player.load();
    }
    player.set_current_time(place);
    let playing = player.play();
    spawn_local(async move {
        let refused = match playing {
            Ok(playing) => JsFuture::from(playing).await.err(),
            Err(e) => Some(e),
        };
        let name = refused.map(|e| e.dyn_into::<DomException>().map(|e| e.name()));
        // It was stopped before it had begun, or the browser wants another tap.
        if name.is_some_and(|name| name.as_deref() != Ok("AbortError")) {
            line.playing.set(false);
        }
    });
}

/// Moves the line by so many seconds, or to where the sound is.
pub fn step(line: Line, passed: f64, bpm: f64, whole: f64) {
    if !line.playing.get_untracked() {
        return;
    }
    let player = line.player.get_untracked();
    let player = player.filter(|_| line.by_sound.get_value());
    let Some(player) = player else {
        let beat = line.beat.get_untracked() + passed * bpm / 60.0;
        line.beat.set(beat.min(whole));
        if beat >= whole {
            line.playing.set(false);
        }
        return;
    };
    let heard = line.known.with_untracked(|known| {
        let heard = sounding(known.as_ref())?;
        Some((heard.from, heard.bpm))
    });
    if let Some((from, bpm)) = heard {
        line.beat.set(from + player.current_time() * bpm / 60.0);
    }
    if player.ended() {
        line.playing.set(false);
    }
}

/// The sound did not come. The band can have played the song again since it was asked for.
pub fn failed(desk: Desk, number: u16) {
    desk.line.failed.set(true);
    desk.line.playing.set(false);
    find(desk, number);
}

/// The day and the time of a moment, as people here write them.
pub fn day(micros: u64) -> String {
    let at = js_sys::Date::new(&(micros as f64 / 1_000.0).into());
    let options = js_sys::Object::new();
    for (name, value) in [
        ("day", "numeric"),
        ("month", "numeric"),
        ("hour", "2-digit"),
        ("minute", "2-digit"),
    ] {
        let set = js_sys::Reflect::set(&options, &name.into(), &value.into());
        if let Err(e) = set {
            leptos::logging::warn!("a time cannot be written: {e:?}");
        }
    }
    at.to_locale_string("sk-SK", &options).into()
}
