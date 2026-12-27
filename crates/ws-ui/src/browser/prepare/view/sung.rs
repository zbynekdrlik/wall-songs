//! The button that times the texts by the singing, and what is told about it.

use super::Desk;
use super::course::Board;
use crate::browser::prepare::sung::{begin, end};
use crate::prepare::sung::State;
use crate::prepare::work::course::{Row, next_of};
use leptos::prelude::*;

#[component]
pub fn BySinging(board: Board, number: u16) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let there = move || {
        let listens = line
            .known
            .with(|known| known.as_ref().is_some_and(|known| known.listens));
        listens && line.heard().is_some()
    };
    let is_busy = Memo::new(move |_| line.sung.get().is_busy());
    let start = move || {
        view! {
            <button data-testid="time-by-singing" on:click=move |_| begin(desk, number)>
                "Časovať texty podľa spevu"
            </button>
        }
    };
    let next = unsure(desk);
    let go = move |_| {
        if let Some((row, place)) = next.get_untracked() {
            board.choose(row, place);
        }
    };
    view! {
        <Show when=there>
            <div class="reach by-singing" data-testid="by-singing">
                <p class="remark" aria-live="polite">{move || line.sung.get().text()}</p>
                <Show when=move || next.with(Option::is_some)>
                    <button data-testid="next-unsure" on:click=go>"Ďalší označený"</button>
                </Show>
                <Show when=move || is_busy.get() fallback=start>
                    <button
                        data-testid="end-listening"
                        disabled=move || line.sung.get() == State::Asked
                        on:click=move |_| end(desk, number)
                    >
                        "Zrušiť"
                    </button>
                </Show>
            </div>
        </Show>
    }
}

/// The next text behind the line that a person has to look at.
fn unsure(desk: Desk) -> Memo<Option<(Row, usize)>> {
    let line = desk.line;
    desk.seen_as(move |work, known| {
        let beat = line.beat.get();
        line.unsure
            .with(|unsure| next_of(work, known, unsure, beat))
    })
}
