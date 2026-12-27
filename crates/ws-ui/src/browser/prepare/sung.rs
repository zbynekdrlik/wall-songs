//! Asks the service to find when the texts are sung, waits for it, and puts them there.

use super::course::sounding;
use super::view::Desk;
use super::{address, ask, read, sleep};
use crate::prepare::sung::State;
use crate::prepare::words::Trouble;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;
use ws_api::prepare::sung::{Ask, Sung, Timed, Why};

/// It takes minutes, so nobody needs to know it sooner.
const EVERY: Duration = Duration::from_secs(1);

pub fn begin(desk: Desk, number: u16) {
    let line = desk.line;
    let asked = desk.work.with_untracked(|work| {
        let known = line.known.get_untracked()?;
        Some(Ask {
            zero: sounding(Some(&known))?.zero,
            course: work.as_ref()?.course(&known),
        })
    });
    let Some(asked) = asked else {
        return;
    };
    let turn = turn(desk);
    line.unsure.set(Vec::new());
    line.sung.set(State::Asked);
    let address = address(number, "/sung");
    spawn_local(async move {
        let mut answer = match ask("POST", &address, Some(&asked), None).await {
            Ok(answer) => read::<Sung>(answer).await.map(Some),
            Err(e) => Err(e),
        };
        loop {
            if line.listens.get_value() != turn {
                return;
            }
            match answer {
                Ok(Some(Sung::Heard(part))) => line.sung.set(State::Heard(part)),
                Ok(Some(Sung::Timed(timed))) => return take(desk, &asked, timed),
                Ok(Some(Sung::Failed(why))) => return line.sung.set(State::Failed(why)),
                // Somebody has asked about another song, or the service was started again.
                Ok(None) => return line.sung.set(State::Failed(Why::Broken)),
                Err(Trouble::Lost) => {}
                Err(trouble) => {
                    line.sung.set(State::Idle);
                    return desk.trouble.set(Some(trouble));
                }
            }
            sleep(EVERY).await;
            answer = match ask::<()>("GET", &address, None, None).await {
                Ok(answer) => read::<Option<Sung>>(answer).await,
                Err(e) => Err(e),
            };
        }
    });
}

/// Nobody waits for it any more. Until the service has let it go nobody can ask again, else this
/// could end the next one.
pub fn end(desk: Desk, number: u16) {
    let line = desk.line;
    let turn = turn(desk);
    let address = address(number, "/sung");
    spawn_local(async move {
        let answer = ask::<()>("DELETE", &address, None, None).await;
        if line.listens.get_value() != turn {
            return;
        }
        line.sung.set(State::Idle);
        if let Err(trouble) = answer {
            desk.trouble.set(Some(trouble));
        }
    });
}

/// A new question: whoever waits for the one before finds another number.
fn turn(desk: Desk) -> u32 {
    let turn = desk.line.listens.with_value(|turn| turn + 1);
    desk.line.listens.set_value(turn);
    turn
}

fn take(desk: Desk, asked: &Ask, timed: Timed) {
    let line = desk.line;
    let mut is_taken = false;
    desk.conduct(|work, known| {
        is_taken = work.take_timed(known, &asked.course, &timed.course);
    });
    if is_taken {
        line.step.set(None);
        line.sung.set(State::Timed(timed.unsure.len()));
        line.unsure.set(timed.unsure);
    } else {
        line.sung.set(State::Changed);
    }
}
