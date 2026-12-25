//! The motions of a phrase as blocks, and the finger that moves them.

use super::Desk;
use crate::prepare::timeline::{Grip, beats, dragged, grips, longer, numbers, percent, shown};
use crate::prepare::words;
use crate::prepare::work::Work;
use leptos::ev::{PointerEvent, TouchEvent};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;
use ws_api::prepare::{Block, Kind, Phrase, Used};

/// A finger that only taps moves a little. In pixels.
const TAP: f64 = 6.0;

/// What is held now.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Held {
    Motion(usize, Grip),
    /// The end of the phrase.
    Phrase,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    held: Held,
    /// Where the finger came down, in pixels.
    start: f64,
    /// Of the timeline, in pixels.
    width: f64,
    /// `None` while it may still be a tap.
    beats: Option<f64>,
}

/// The timeline of one phrase and the finger on it.
#[derive(Clone, Copy)]
struct Board {
    desk: Desk,
    phrase: Memo<Phrase>,
    /// How many beats there are from the left to the right.
    shown: Memo<f64>,
    drag: RwSignal<Option<Drag>>,
}

impl Board {
    fn hold(self, event: &PointerEvent, held: Held) {
        // One finger, or the left button of a mouse.
        if !event.is_primary() || event.button() != 0 {
            return;
        }
        event.stop_propagation();
        let target = event.current_target();
        let Some(target) = target.and_then(|target| target.dyn_into::<Element>().ok()) else {
            return;
        };
        let rail = target.closest(".rail").ok().flatten();
        let width = rail.map_or(0.0, |rail| rail.get_bounding_client_rect().width());
        // A finger that leaves the block still holds it.
        if let Err(e) = target.set_pointer_capture(event.pointer_id()) {
            leptos::logging::warn!("the finger cannot be followed: {e:?}");
        }
        if let Held::Motion(motion, _) = held {
            self.desk.motion.set(Some(motion));
        }
        self.drag.set(Some(Drag {
            held,
            start: f64::from(event.client_x()),
            width,
            beats: None,
        }));
    }

    fn follow(self, event: &PointerEvent) {
        let shown = self.shown.get_untracked();
        let Some(mut drag) = self.drag.get_untracked() else {
            return;
        };
        let by = f64::from(event.client_x()) - drag.start;
        if drag.beats.is_some() || by.abs() >= TAP {
            drag.beats = Some(beats(by, drag.width, shown));
            self.drag.set(Some(drag));
        }
    }

    /// The finger is up: what is seen is what counts.
    fn release(self) {
        let drag = self.drag.get_untracked();
        let Some(Drag {
            held,
            beats: Some(by),
            ..
        }) = drag
        else {
            return self.drag.set(None);
        };
        match held {
            Held::Phrase => {
                let length = self.phrase.with_untracked(|phrase| phrase.shape.length);
                let now = longer(length, by, self.shown.get_untracked());
                if now != length {
                    self.desk.change(|work, place| work.stretch(place, now));
                }
            }
            Held::Motion(motion, _) => {
                let old = self
                    .phrase
                    .with_untracked(|phrase| motion_of(phrase, motion));
                if let (Some((old, _)), Some((used, block))) = (old, self.motion(motion))
                    && used != old
                {
                    let change = |work: &mut Work, place| {
                        work.change(place, motion, used, block);
                    };
                    self.desk.change(change);
                }
            }
        }
        self.drag.set(None);
    }

    /// A motion as it would be if the finger went up now.
    fn motion(self, motion: usize) -> Option<(Used, Option<Block>)> {
        let (used, block) = self.phrase.with(|phrase| motion_of(phrase, motion))?;
        let drag = self.drag.get();
        let by = drag.and_then(|drag| match drag.held {
            Held::Motion(held, grip) if held == motion => Some((grip, drag.beats?)),
            _ => None,
        });
        match (block, by) {
            (Some(block), Some((grip, by))) => {
                let length = self.phrase.with(|phrase| phrase.shape.length);
                let all = (length, self.shown.get());
                let (used, block) = dragged(&used, &block, grip, by, all);
                Some((used, Some(block)))
            }
            _ => Some((used, block)),
        }
    }

    /// The length of the phrase, in the same way.
    fn length(self) -> f64 {
        let length = self.phrase.with(|phrase| phrase.shape.length);
        match self.drag.get() {
            Some(Drag {
                held: Held::Phrase,
                beats: Some(by),
                ..
            }) => longer(length, by, self.shown.get()),
            _ => length,
        }
    }

    fn at(self, beats: f64) -> String {
        format!("{}%", percent(beats, self.shown.get()))
    }
}

/// The movement of the finger belongs to the page. Else the browser takes a quick one for a throw,
/// and the next tap, wherever it is, only for the end of that.
fn mine(event: &TouchEvent) {
    if event.cancelable() {
        event.prevent_default();
    }
}

pub fn motion_of(phrase: &Phrase, motion: usize) -> Option<(Used, Option<Block>)> {
    let used = phrase.motion.get(motion)?.clone();
    let block = phrase.shape.blocks.get(motion).copied().flatten();
    Some((used, block))
}

#[component]
pub fn Timeline(desk: Desk) -> impl IntoView {
    let phrase = desk.phrase();
    let board = Board {
        desk,
        phrase,
        shown: Memo::new(move |_| phrase.with(|phrase| shown(&phrase.shape))),
        drag: RwSignal::new(None),
    };
    // A block that is made again under a finger would be lost, so a row stays as long as its
    // motion does.
    let rows = Memo::new(move |_| {
        let place = desk.place.get();
        phrase.with(|phrase| {
            let names = phrase.motion.iter().enumerate();
            let names = names.map(|(i, used)| (place, i, used.name.clone()));
            names.collect::<Vec<_>>()
        })
    });
    let own = move || {
        let own = phrase.with(|phrase| phrase.shape.own)?;
        Some(view! {
            <div class="lane" data-testid="own">
                <span class="name">"vlastné"</span>
                <div class="rail">
                    <div
                        class="block fixed"
                        style:left=move || board.at(own.from)
                        style:width=move || width(board, &own)
                    ></div>
                </div>
            </div>
        })
    };
    let marks = move || {
        let marks = numbers(board.shown.get()).into_iter();
        let mark = |at: f64| view! { <span style:left=board.at(at)>{at}</span> };
        marks.map(mark).collect_view()
    };
    let usual = Memo::new(move |_| {
        desk.work.with(|work| {
            let work = work.as_ref()?;
            let [was, now] = [work.song().phrases.as_slice(), work.phrases()]
                .map(|phrases| phrases.get(desk.place.get()));
            Some(now?.usual && was?.motion == now?.motion)
        }) == Some(true)
    });
    let bpm = desk.part(|work| work.song().bpm);
    let now = move || board.at(desk.time.get() * desk.sound.faster() * bpm.get() / 60.0);
    let ends = move || match phrase.with(|phrase| phrase.beats) {
        Some(_) => format!("Fráza trvá {}.", words::beats(board.length())),
        None => "Frázu ukončí tá, čo príde po nej. Potiahnutím konca dostane vlastnú dĺžku, \
                 a až potom môže text aj odísť."
            .into(),
    };
    let beat = move || format!("{}%", 100.0 / board.shown.get());
    view! {
        <section class="timeline" data-testid="timeline" style=("--beat", beat)>
            <div class="lane marks">
                <span class="name">"doby"</span>
                <div class="rail">
                    {marks}
                    <span
                        class="grip phrase-end"
                        title="Koniec frázy"
                        data-testid="phrase-end"
                        style:left=move || board.at(board.length())
                        on:pointerdown=move |event| board.hold(&event, Held::Phrase)
                        on:pointermove=move |event| board.follow(&event)
                        on:pointerup=move |_| board.release()
                        on:pointercancel=move |_| board.drag.set(None)
                        on:touchmove=move |event| mine(&event)
                    ></span>
                </div>
            </div>
            <For each=move || rows.get() key=Clone::clone let:row>
                <Row board=board motion=row.1 name=row.2/>
            </For>
            {own}
            <div class="over" aria-hidden="true">
                <div class="after" style:left=move || board.at(board.length())></div>
                <div class="now" style:left=now></div>
            </div>
            <p class="remark" data-testid="length">{ends}</p>
            <Show when=move || phrase.with(|phrase| phrase.shape.own.is_some())>
                <p class="remark">"Vlastné pohyby slov a písmen tu mení len AI."</p>
            </Show>
            <Show when=move || usual.get()>
                <p class="remark">
                    "Tieto pohyby má celá skladba. Zmena tu platí len pre túto frázu."
                </p>
            </Show>
        </section>
    }
}

fn width(board: Board, block: &Block) -> String {
    let shown = board.shown.get();
    let [from, to] = [block.from, block.to].map(|at| percent(at, shown));
    format!("{}%", to - from)
}

/// One motion with its block.
#[component]
fn Row(board: Board, motion: usize, name: String) -> impl IntoView {
    let chosen = move || board.desk.motion.get() == Some(motion);
    let block = Memo::new(move |_| board.motion(motion).and_then(|(_, block)| block));
    let dark = Memo::new(move |_| {
        let dark = |phrase: &Phrase| phrase.shape.dark.get(motion) == Some(&true);
        board.phrase.with(dark)
    });
    // Only what can be held is made again when that changes, not at every step of a finger.
    let held = Memo::new(move |_| block.get().map(|block| (block.kind, grips(&block))));
    let grip = move |grip: Grip| {
        let class = match grip {
            Grip::Whole => return None,
            Grip::Start => "grip start",
            Grip::End => "grip end",
        };
        Some(view! {
            <span
                class=class
                on:pointerdown=move |event| board.hold(&event, Held::Motion(motion, grip))
                on:touchmove=move |event| mine(&event)
            ></span>
        })
    };
    let inside = move || match held.get() {
        None => {
            let why = move || words::nothing(dark.get());
            view! { <span class="nothing">{why}</span> }.into_any()
        }
        Some((kind, grips)) => {
            let whole = grips.contains(&Grip::Whole);
            let class = match kind {
                Kind::Comes => "block",
                Kind::Lasts => "block lasts",
                Kind::Leaves => "block leaves",
            };
            let hold = move |event: PointerEvent| {
                if whole {
                    board.hold(&event, Held::Motion(motion, Grip::Whole));
                }
            };
            let left = move || block.get().map(|block| board.at(block.from));
            let width = move || block.get().map(|block| width(board, &block));
            let grips = grips.into_iter().filter_map(grip).collect_view();
            view! {
                <div
                    class=class
                    class:fixed=!whole
                    style:left=left
                    style:width=width
                    on:pointerdown=hold
                    on:pointermove=move |event| board.follow(&event)
                    on:pointerup=move |_| board.release()
                    on:pointercancel=move |_| board.drag.set(None)
                    on:touchmove=move |event| {
                        if whole {
                            mine(&event);
                        }
                    }
                    on:click=move |_| board.desk.motion.set(Some(motion))
                >
                    {grips}
                </div>
            }
            .into_any()
        }
    };
    let test_id = format!("lane-{name}");
    let label = board.desk.part(move |work| work.label(&name));
    view! {
        <div class="lane" class:chosen=chosen data-testid=test_id>
            <button
                class="name"
                aria-pressed=move || chosen().to_string()
                on:click=move |_| board.desk.motion.set(Some(motion))
            >
                {move || label.get()}
            </button>
            <div class="rail">{inside}</div>
        </div>
    }
}
