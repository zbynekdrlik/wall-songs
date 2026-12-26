//! The side of the page with the whole song: its passages, how loud the hall was, and under it
//! which background and which text is on when. A line goes through it with the sound, and a finger
//! moves where each of them begins.

use super::behind::small;
use super::timeline::mine;
use super::{Desk, Side, Work, words};
use crate::browser::prepare::course::{day, failed, sounding};
use crate::prepare::timeline::{TAP, beats, percent};
use crate::prepare::work::course::{Row, ZOOMS, dragged, on, passage, time, wave, whole};
use leptos::ev::{Event, MouseEvent, PointerEvent};
use leptos::html::{Audio, Div};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;
use ws_api::prepare::course::{Known, Step};
use ws_api::prepare::{Track, What};

/// What the page knows of the song as a whole, and the line that goes through it.
#[derive(Clone, Copy)]
pub struct Line {
    /// `None` until the service has told it.
    pub known: RwSignal<Option<Known>>,
    /// The beat at which the line is.
    pub beat: RwSignal<f64>,
    pub playing: RwSignal<bool>,
    /// Counts how often somebody has put the line somewhere else.
    pub jumps: RwSignal<u32>,
    /// The line goes with the sound.
    pub by_sound: StoredValue<bool>,
    /// The step that is chosen, by its place in the row.
    pub step: RwSignal<Option<(Row, usize)>>,
    /// The place in [`ZOOMS`].
    pub zoom: RwSignal<usize>,
    /// The sound did not come.
    pub failed: RwSignal<bool>,
    pub player: NodeRef<Audio>,
    /// Counts the questions, so that an older answer is not taken for the newest.
    pub asked: StoredValue<u32>,
}

impl Line {
    pub fn new() -> Line {
        Line {
            known: RwSignal::new(None),
            beat: RwSignal::new(0.0),
            playing: RwSignal::new(false),
            jumps: RwSignal::new(0),
            by_sound: StoredValue::new(false),
            step: RwSignal::new(None),
            zoom: RwSignal::new(2),
            failed: RwSignal::new(false),
            player: NodeRef::new(),
            asked: StoredValue::new(0),
        }
    }

    /// The moment of beat 0 of the time whose sound there is.
    fn heard(self) -> Option<u64> {
        self.known
            .with(|known| sounding(known.as_ref()).map(|heard| heard.zero))
    }

    pub fn jump(self, beat: f64) {
        self.beat.set(beat.max(0.0));
        self.jumps.update(|jumps| *jumps += 1);
    }
}

impl Desk {
    /// Something of the song that depends on how it was played, too.
    fn seen_as<T>(self, get: impl Fn(&Work, &Known) -> T + Send + Sync + 'static) -> Memo<T>
    where
        T: Default + PartialEq + Send + Sync + 'static,
    {
        Memo::new(move |_| {
            self.work.with(|work| {
                let of = |known: &Option<Known>| Some(get(work.as_ref()?, known.as_ref()?));
                self.line.known.with(of).unwrap_or_default()
            })
        })
    }

    /// How many beats there are from the left to the right.
    pub fn whole(self) -> Memo<f64> {
        self.seen_as(|work, known| whole(known, &work.course(known)))
    }

    /// Beats a minute, as the song was played.
    pub fn bpm(self) -> Memo<f64> {
        self.seen_as(|work, known| {
            let heard = known.heard.as_ref();
            heard.map_or(work.song().bpm, |heard| heard.bpm)
        })
    }

    /// A change of the course. Until it is known nothing of it is on the page.
    fn conduct(self, change: impl FnOnce(&mut Work, &Known)) {
        self.line.known.with_untracked(|known| {
            if let Some(known) = known {
                self.edit(|work| change(work, known));
            }
        });
    }
}

/// The beginning of a step under a finger.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    row: Row,
    place: usize,
    /// Where the finger came down, and how wide the whole song is, in pixels.
    start: f64,
    width: f64,
    /// `None` while it may still be a tap.
    by: Option<f64>,
}

/// What the parts of this side share.
#[derive(Clone, Copy)]
struct Board {
    desk: Desk,
    line: Line,
    whole: Memo<f64>,
    bpm: Memo<f64>,
    drag: RwSignal<Option<Drag>>,
}

impl Board {
    /// The steps of a row as they are seen, also under a finger.
    fn steps(self, row: Row) -> Memo<Vec<Step>> {
        let steps = self.desk.seen_as(move |work, known| work.steps(known, row));
        Memo::new(move |_| {
            let drag = self.drag.get().filter(|drag| drag.row == row);
            let steps = steps.get();
            let to = drag.and_then(|drag| {
                let (from, _) = steps.get(drag.place)?;
                Some((drag.place, from + drag.by?))
            });
            match to {
                Some((place, to)) => dragged(&steps, row, place, to),
                None => steps,
            }
        })
    }

    fn at(self, beat: f64) -> String {
        format!("{}%", percent(beat, self.whole.get()))
    }

    fn time(self, beat: f64) -> String {
        time(beat, self.bpm.get())
    }

    fn hold(self, event: &PointerEvent, row: Row, place: usize) {
        if !event.is_primary() || event.button() != 0 {
            return;
        }
        let target = event.current_target();
        let Some(target) = target.and_then(|target| target.dyn_into::<Element>().ok()) else {
            return;
        };
        let all = target.closest(".long").ok().flatten();
        // A finger that leaves the grip still holds it.
        if let Err(e) = target.set_pointer_capture(event.pointer_id()) {
            leptos::logging::warn!("the finger cannot be followed: {e:?}");
        }
        self.drag.set(Some(Drag {
            row,
            place,
            start: f64::from(event.client_x()),
            width: all.map_or(0.0, |all| all.get_bounding_client_rect().width()),
            by: None,
        }));
    }

    fn follow(self, event: &PointerEvent) {
        let Some(mut drag) = self.drag.get_untracked() else {
            return;
        };
        let by = f64::from(event.client_x()) - drag.start;
        if drag.by.is_some() || by.abs() >= TAP {
            drag.by = Some(beats(by, drag.width, self.whole.get_untracked()));
            self.drag.set(Some(drag));
        }
    }

    /// The finger is up: what is seen is what counts.
    fn release(self) {
        let drag = self.drag.get_untracked();
        if let Some((by, Drag { row, place, .. })) = drag.and_then(|drag| Some((drag.by?, drag))) {
            self.desk.conduct(|work, known| {
                let from = work.steps(known, row).get(place).map(|(from, _)| *from);
                if let Some(from) = from {
                    work.drag(known, row, place, from + by);
                }
            });
        }
        self.drag.set(None);
    }

    /// Chooses a step. The line goes there, unless it is playing.
    fn choose(self, row: Row, place: usize) {
        self.line.step.set(Some((row, place)));
        let its = |work: &Option<Work>| {
            let known = self.line.known.get_untracked()?;
            let steps = work.as_ref()?.steps(&known, row);
            steps.get(place).map(|(from, _)| *from)
        };
        if !self.line.playing.get_untracked()
            && let Some(from) = self.desk.work.with_untracked(its)
        {
            self.line.jump(from);
        }
    }
}

#[component]
pub fn Course(desk: Desk, number: u16) -> impl IntoView {
    let line = desk.line;
    on_cleanup(move || line.playing.set(false));
    let by_slides = desk.part(|work| work.song().by_slides);
    let there = Memo::new(move |_| line.known.with(Option::is_some));
    let board = Board {
        desk,
        line,
        whole: desk.whole(),
        bpm: desk.bpm(),
        drag: RwSignal::new(None),
    };
    let second = Row::Text(Track::Second);
    let has_second = desk.seen_as(move |work, known| {
        !(work.numbers(second).is_empty() && work.steps(known, second).is_empty())
    });
    view! {
        <main class="desk course" prop:inert=move || desk.busy.get()>
            <Show
                when=move || !by_slides.get()
                fallback=|| {
                    view! {
                        <p class="remark" data-testid="by-slides">
                            "Texty tejto skladby spúšťajú slajdy z Presentera, preto nemá priebeh."
                        </p>
                    }
                }
            >
                <Show
                    when=move || there.get()
                    fallback=|| view! { <p class="remark">"Priebeh sa načítava…"</p> }
                >
                    <Playing board=board number=number/>
                    <div class="at-line">
                        <Now board=board/>
                        <Begin board=board/>
                    </div>
                    <Song board=board has_second=has_second/>
                    <Chosen board=board/>
                    <New board=board has_second=has_second/>
                    <Leads board=board/>
                </Show>
            </Show>
        </main>
    }
}

/// The player and what it plays.
#[component]
fn Playing(board: Board, number: u16) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let sound = move || {
        let zero = line.heard()?;
        Some(format!("/api/prepare/songs/{number}/heard?zero={zero}"))
    };
    let name = move || match line.playing.get() {
        true => "Zastaviť",
        false => "Prehrať",
    };
    let turn = move |_| {
        let playing = line.playing.get_untracked();
        // From the end it can only go from the beginning.
        if !playing && line.beat.get_untracked() >= board.whole.get_untracked() {
            line.jump(0.0);
        }
        line.playing.set(!playing);
    };
    let seek = move |event: Event| {
        if let Ok(beat) = event_target_value(&event).parse() {
            line.jump(beat);
        }
    };
    view! {
        <audio
            node_ref=line.player
            data-testid="song-player"
            preload="none"
            src=sound
            on:error=move |_| failed(desk, number)
        ></audio>
        <div class="play">
            <button data-testid="play-song" on:click=turn>{name}</button>
            <input
                type="range"
                aria-label="Miesto v skladbe"
                data-testid="line"
                min="0"
                step="any"
                max=move || board.whole.get()
                prop:value=move || line.beat.get().to_string()
                on:input=seek
            />
            <output data-testid="line-time">{move || board.time(line.beat.get())}</output>
        </div>
    }
}

/// Which time of the song this is.
#[component]
fn Played(line: Line) -> impl IntoView {
    let state = move || {
        if line.failed.get() {
            return "Zvuk sa nepodarilo načítať, skús to ešte raz.".to_string();
        }
        let played = line.known.with(|known| {
            let heard = known.as_ref()?.heard.as_ref()?;
            Some(heard.zero)
        });
        match (line.heard(), played) {
            (Some(zero), _) => format!("Takto skladba hrala naposledy, {}.", day(zero)),
            (None, Some(zero)) => format!(
                "Skladba hrala naposledy {}, zvuk z toho nie je. Čiara ide v jej tempe.",
                day(zero)
            ),
            (None, None) => "Skladba za posledných 30 dní nehrala, preto tu nie je jej zvuk ani \
                             to, čo v nej spustili noty. Čiara ide v jej tempe."
                .into(),
        }
    };
    view! { <p class="remark" data-testid="played">{state}</p> }
}

/// What is on the wall where the line is.
#[component]
fn Now(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let number = move |row: Row| {
        let steps = board.steps(row);
        Memo::new(move |_| {
            steps.with(|steps| {
                let (_, number) = steps.get(on(steps, line.beat.get())?)?;
                Some(*number)
            })
        })
    };
    let behind = number(Row::Background);
    let lights = desk.part(move |work| lights(work, behind.get().unwrap_or_default()));
    let texts = [Track::Main, Track::Second].map(|track| {
        let number = number(Row::Text(track));
        let text = desk.part(move |work| said(work, track, number.get().unwrap_or_default()));
        view! {
            <Show when=move || text.with(|text| !text.is_empty())>
                <p class="words">{move || text.get()}</p>
            </Show>
        }
    });
    let passage = Memo::new(move |_| {
        let beat = line.beat.get();
        line.known
            .with(|known| passage(known.as_ref()?, beat).map(str::to_string))
    });
    view! {
        <section class="on-now" data-testid="on-now">
            <span class="strip">{move || pictures(desk, lights.get())}</span>
            <div>
                <p class="facts" data-testid="passage-now">{move || passage.get()}</p>
                {texts.into_iter().collect_view()}
            </div>
        </section>
    }
}

/// Lets the step that is chosen begin where the line is. It is near the player and says what will
/// begin: whoever goes along with the singing sees only this.
#[component]
fn Begin(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let its = desk.seen_as(move |work, known| {
        let (row, place) = line.step.get()?;
        let steps = work.steps(known, row);
        let (_, number) = steps.get(place)?;
        let next = (place + 1 < steps.len()).then_some((row, place + 1));
        Some((row, place, called(work, row, *number), next))
    });
    let begin = move |_| {
        let Some((row, place, _, next)) = its.get_untracked() else {
            return;
        };
        let beat = line.beat.get_untracked();
        desk.conduct(|work, known| work.begin_at(known, row, place, beat));
        if line.playing.get_untracked() {
            line.step.set(next);
        }
    };
    let name = move || match (its.get(), line.playing.get()) {
        (None, _) => "Vyber text alebo pozadie, ktorému chceš zmeniť začiatok".to_string(),
        (Some((.., what, _)), true) => format!("Začať teraz: {what}"),
        (Some((.., what, _)), false) => format!("Začať na čiare: {what}"),
    };
    view! {
        <button
            class="begin-here"
            data-testid="begin-here"
            disabled=move || its.with(Option::is_none)
            on:click=begin
        >
            {name}
        </button>
    }
}

/// What a person calls that which begins with a step.
fn called(work: &Work, row: Row, number: u16) -> String {
    match row {
        _ if number == 0 => "koniec textu".into(),
        Row::Background => format!("pozadie {number}"),
        Row::Text(track) => {
            let text = said(work, track, number);
            text.lines().collect::<Vec<_>>().join(" / ")
        }
    }
}

/// What shines in a background.
fn lights(work: &Work, number: u16) -> Vec<What> {
    let one = work.background(number);
    let loops = one.map(|one| one.loops.iter().map(|lit| lit.what.clone()));
    loops.into_iter().flatten().collect()
}

fn pictures(desk: Desk, lights: Vec<What>) -> impl IntoView {
    let pictures = lights.into_iter().map(|what| small(desk, what));
    pictures.collect_view()
}

/// The words of a phrase.
fn said(work: &Work, track: Track, number: u16) -> String {
    let place = work.place_of(track, number);
    let phrase = place.and_then(|place| work.phrases().get(place));
    phrase.map(|phrase| phrase.text.clone()).unwrap_or_default()
}

/// The whole song from the left to the right.
#[component]
fn Song(board: Board, has_second: Memo<bool>) -> impl IntoView {
    let Board { line, .. } = board;
    let scroller = NodeRef::<Div>::new();
    let wide = move || ZOOMS[line.zoom.get().min(ZOOMS.len() - 1)];
    // Where the line goes, the page goes too.
    Effect::new(move |_| {
        let _ = wide();
        let part = line.beat.get() / board.whole.get();
        request_animation_frame(move || {
            let Some(scroller) = scroller.get_untracked() else {
                return;
            };
            let seen = f64::from(scroller.client_width());
            let at = part * f64::from(scroller.scroll_width());
            let from_left = at - f64::from(scroller.scroll_left());
            if from_left < 0.0 || from_left > seen * 0.9 {
                scroller.set_scroll_left((at - seen * 0.2) as i32);
            }
        });
    });
    let jump = move |event: MouseEvent| {
        let target = event.current_target();
        let Some(target) = target.and_then(|target| target.dyn_into::<Element>().ok()) else {
            return;
        };
        let its = target.get_bounding_client_rect();
        let from_left = f64::from(event.client_x()) - its.left();
        line.jump(beats(from_left, its.width(), board.whole.get_untracked()));
    };
    let passages = move || {
        let passages = line.known.with(|known| {
            let passages = known.as_ref().map(|known| known.passages.clone());
            passages.unwrap_or_default()
        });
        let ends = passages.iter().skip(1).map(|passage| passage.beat);
        let ends: Vec<f64> = ends.chain([board.whole.get()]).collect();
        let passages = passages.into_iter().zip(ends).map(|(passage, end)| {
            let width = percent(end - passage.beat, board.whole.get());
            view! {
                <span style:left=board.at(passage.beat) style:width=format!("{width}%")>
                    {passage.name}
                </span>
            }
        });
        passages.collect_view()
    };
    let sound = move || {
        line.known.with(|known| {
            let heard = sounding(known.as_ref())?;
            let width = percent(heard.to - heard.from, board.whole.get());
            Some(view! {
                <svg
                    viewBox=format!("0 0 {} 200", heard.wave.len().saturating_sub(1))
                    preserveAspectRatio="none"
                    aria-hidden="true"
                    style:left=board.at(heard.from)
                    style:width=format!("{width}%")
                >
                    <polygon points=wave(&heard.wave)></polygon>
                </svg>
            })
        })
    };
    let zoom = move |by: isize, name: &'static str, sign: &'static str, id: &'static str| {
        let to = move || {
            let to = line.zoom.get().checked_add_signed(by)?;
            (to < ZOOMS.len()).then_some(to)
        };
        view! {
            <button
                data-testid=id
                aria-label=name
                disabled=move || to().is_none()
                on:click=move |_| {
                    if let Some(to) = untrack(to) {
                        line.zoom.set(to);
                    }
                }
            >
                {sign}
            </button>
        }
    };
    view! {
        <section class="whole-song" data-testid="whole-song">
            <div class="zoom">
                <Played line=line/>
                {zoom(-1, "Oddialiť", "−", "zoom-out")} {zoom(1, "Priblížiť", "+", "zoom-in")}
            </div>
            <div class="scroller" node_ref=scroller>
                <div class="long" style:width=move || format!("{}%", wide() * 100.0)>
                    <div class="passages" data-testid="passages" on:click=jump>{passages}</div>
                    <div class="wave" data-testid="wave" on:click=jump>{sound}</div>
                    <Steps board=board row=Row::Background/>
                    <Steps board=board row=Row::Text(Track::Main)/>
                    <Show when=move || has_second.get()>
                        <Steps board=board row=Row::Text(Track::Second)/>
                    </Show>
                    <div class="now" style:left=move || board.at(line.beat.get())></div>
                </div>
            </div>
        </section>
    }
}

/// The name of a row for whoever looks for it.
fn id(row: Row) -> &'static str {
    match row {
        Row::Background => "steps-behind",
        Row::Text(Track::Main) => "steps-main",
        Row::Text(Track::Second) => "steps-second",
    }
}

/// One row of the song.
#[component]
fn Steps(board: Board, row: Row) -> impl IntoView {
    let steps = board.steps(row);
    let count = Memo::new(move |_| steps.with(Vec::len));
    let line = board.line;
    let now = Memo::new(move |_| steps.with(|steps| on(steps, line.beat.get())));
    // A step stays while a finger holds its beginning: only what is in it changes.
    let all = move || {
        let all = 0..count.get();
        all.map(|place| view! { <Begins board=board row=row place=place steps=steps now=now/> })
            .collect_view()
    };
    let name = match row {
        Row::Background => "Pozadia",
        Row::Text(Track::Main) => "Texty",
        Row::Text(Track::Second) => "Druhý text",
    };
    view! {
        <div class="steps" class:behind-row=row == Row::Background>
            <span class="facts">{name}</span>
            <div class="row" data-testid=id(row)>{all}</div>
        </div>
    }
}

/// What begins at one place, up to the next one.
#[component]
fn Begins(
    board: Board,
    row: Row,
    place: usize,
    steps: Memo<Vec<Step>>,
    now: Memo<Option<usize>>,
) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let its = Memo::new(move |_| {
        steps.with(|steps| {
            let (from, number) = *steps.get(place)?;
            let next = steps.get(place + 1).map(|(next, _)| *next);
            Some((from, next, number))
        })
    });
    let number = Memo::new(move |_| its.get().map_or(0, |(.., number)| number));
    let left = move || its.get().map(|(from, ..)| board.at(from));
    let width = move || {
        let (from, next, _) = its.get()?;
        let whole = board.whole.get();
        let width = percent(next.unwrap_or(whole) - from, whole);
        Some(format!("{width}%"))
    };
    let is_chosen = Memo::new(move |_| line.step.get() == Some((row, place)));
    let inside = match row {
        Row::Background => {
            let lights = desk.part(move |work| lights(work, number.get()));
            view! {
                <span class="strip">{move || pictures(desk, lights.get())}</span>
                <span>{move || number.get()}</span>
            }
            .into_any()
        }
        Row::Text(track) => {
            let text = desk.part(move |work| said(work, track, number.get()));
            view! { <span>{move || text.get()}</span> }.into_any()
        }
    };
    let name = move || {
        let from = its.get().map(|(from, ..)| board.time(from));
        let what = match (row, number.get()) {
            (_, 0) => "bez textu".to_string(),
            (Row::Background, number) => format!("pozadie {number}"),
            (Row::Text(_), number) => format!("fráza {number}"),
        };
        format!("{what} od {}", from.unwrap_or_default())
    };
    let grip = move || {
        view! {
            <span
                class="grip start"
                data-testid="grip"
                on:pointerdown=move |event| board.hold(&event, row, place)
                on:pointermove=move |event| board.follow(&event)
                on:pointerup=move |_| board.release()
                on:pointercancel=move |_| board.drag.set(None)
                on:touchmove=move |event| mine(&event)
            ></span>
        }
    };
    view! {
        <div
            class="step"
            class:chosen=is_chosen
            class:on=move || now.get() == Some(place)
            class:none=move || number.get() == 0
            style:left=left
            style:width=width
        >
            <button
                title=name
                aria-label=name
                aria-pressed=move || is_chosen.get().to_string()
                on:click=move |_| board.choose(row, place)
            >
                {inside}
            </button>
            <Show when=move || is_chosen.get()>{grip}</Show>
        </div>
    }
}

/// The step that is chosen: what begins there, and when.
#[component]
fn Chosen(board: Board) -> impl IntoView {
    let row = Memo::new(move |_| board.line.step.get().map(|(row, _)| row));
    // It is made anew only for another row, so a finger can go on tapping.
    move || row.get().map(|row| view! { <One board=board row=row/> })
}

#[component]
fn One(board: Board, row: Row) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let steps = board.steps(row);
    let place = Memo::new(move |_| {
        let (its, place) = line.step.get()?;
        (its == row && place < steps.with(Vec::len)).then_some(place)
    });
    let step = Memo::new(move |_| steps.with(|steps| steps.get(place.get()?).copied()));
    let there = Memo::new(move |_| step.get().is_some());
    let number = Memo::new(move |_| step.get().map_or(0, |(_, number)| number));
    let title = move || {
        let from = step.get().map(|(from, _)| board.time(from));
        let what = match row {
            Row::Background => "Pozadie",
            Row::Text(_) => "Text",
        };
        format!("{what} od {}", from.unwrap_or_default())
    };
    let beside = move |by: isize| {
        let to = place.get()?.checked_add_signed(by)?;
        (to < steps.with(Vec::len)).then_some(to)
    };
    let walk = move |by: isize, name: &'static str, sign: &'static str, id: &'static str| {
        view! {
            <button
                data-testid=id
                aria-label=name
                disabled=move || beside(by).is_none()
                on:click=move |_| {
                    if let Some(to) = untrack(|| beside(by)) {
                        board.choose(row, to);
                    }
                }
            >
                {sign}
            </button>
        }
    };
    let change = move |change: &dyn Fn(&mut Work, &Known, usize)| {
        if let Some(place) = place.get_untracked() {
            desk.conduct(|work, known| change(work, known, place));
        }
    };
    let turn = Callback::new(move |number: u16| {
        change(&|work, known, place| work.turn_into(known, row, place, number));
    });
    let nudge = move |by: f64| {
        move |_| {
            if let Some((from, _)) = step.get_untracked() {
                change(&|work, known, place| work.drag(known, row, place, from + by));
            }
        }
    };
    let is_last = desk.seen_as(move |work, known| work.is_last_step(known, row));
    let away = move |_| {
        change(&|work, known, place| work.drop_step(known, row, place));
        line.step.set(None);
    };
    // What is on there is changed on its own side of the page.
    let work_on = move |_| {
        let number = number.get_untracked();
        match row {
            Row::Background => {
                desk.number.set(number);
                desk.side.set(Side::Backgrounds);
            }
            Row::Text(track) => {
                let place = |work: &Option<Work>| work.as_ref()?.place_of(track, number);
                if let Some(place) = desk.work.with_untracked(place) {
                    desk.place.set(place);
                    desk.motion.set(None);
                    desk.side.set(Side::Texts);
                }
            }
        }
    };
    let choice = move || match row {
        Row::Background => view! { <Behind desk=desk number=number turn=turn/> }.into_any(),
        Row::Text(track) => {
            view! { <Text desk=desk track=track number=number turn=turn/> }.into_any()
        }
    };
    view! {
        <Show when=move || there.get()>
            <section class="motion" data-testid="step">
                <div class="places">
                    {walk(-1, "Predošlý", "‹", "step-before")}
                    <output data-testid="step-from">{title}</output>
                    {walk(1, "Ďalší", "›", "step-after")}
                </div>
                {choice}
                <div class="switches">
                    <button data-testid="earlier-step" on:click=nudge(-row.grain())>
                        "◂ Skôr"
                    </button>
                    <button data-testid="later-step" on:click=nudge(row.grain())>
                        "Neskôr ▸"
                    </button>
                    <button
                        data-testid="work-on"
                        disabled=move || number.get() == 0
                        on:click=work_on
                    >
                        {match row {
                            Row::Background => "Upraviť pozadie",
                            Row::Text(_) => "Upraviť text",
                        }}
                    </button>
                    <button data-testid="drop-step" disabled=is_last on:click=away>
                        "Odobrať"
                    </button>
                </div>
            </section>
        </Show>
    }
}

/// The backgrounds of the song to choose from.
#[component]
fn Behind(desk: Desk, number: Memo<u16>, turn: Callback<u16>) -> impl IntoView {
    let all = desk.part(|work| {
        let numbers = work.numbers(Row::Background).into_iter();
        let all = numbers.map(|number| (number, lights(work, number)));
        all.collect::<Vec<_>>()
    });
    let one = move |(its, lights): (u16, Vec<What>)| {
        view! {
            <button
                class="tile"
                aria-pressed=move || (number.get() == its).to_string()
                on:click=move |_| turn.run(its)
            >
                <span class="strip">{pictures(desk, lights)}</span>
                <span>{format!("Pozadie {its}")}</span>
            </button>
        }
    };
    let all = move || all.get().into_iter().map(one).collect_view();
    view! { <div class="wall-of-loops" data-testid="step-behind">{all}</div> }
}

/// The phrases of a track to choose from.
#[component]
fn Text(desk: Desk, track: Track, number: Memo<u16>, turn: Callback<u16>) -> impl IntoView {
    let all = desk.part(move |work| {
        let numbers = work.numbers(Row::Text(track)).into_iter();
        let all = numbers.map(|number| (number, called(work, Row::Text(track), number)));
        all.collect::<Vec<_>>()
    });
    let one = move |(its, text): (u16, String)| {
        view! {
            <option value=its.to_string() prop:selected=move || number.get() == its>
                {format!("{its} {text}")}
            </option>
        }
    };
    let choose = move |event: Event| {
        if let Ok(number) = event_target_value(&event).parse() {
            turn.run(number);
        }
    };
    let all = move || all.get().into_iter().map(one).collect_view();
    view! {
        <select aria-label="Čo sa tu začne" data-testid="step-text" on:change=choose>
            <option value="0" prop:selected=move || number.get() == 0>
                "Bez textu"
            </option>
            {all}
        </select>
    }
}

/// The buttons that put something new where the line is.
#[component]
fn New(board: Board, has_second: Memo<bool>) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let one = move |row: Row, name: &'static str, id: &'static str| {
        let none = desk.part(move |work| work.numbers(row).is_empty());
        let put = move |_| {
            let mut place = None;
            let beat = line.beat.get_untracked();
            desk.conduct(|work, known| place = work.put(known, row, beat));
            if let Some(place) = place {
                line.step.set(Some((row, place)));
            }
        };
        view! { <button data-testid=id disabled=none on:click=put>{name}</button> }
    };
    view! {
        <div class="switches">
            {one(Row::Background, "+ Pozadie na čiaru", "new-behind")}
            {one(Row::Text(Track::Main), "+ Text na čiaru", "new-main")}
            <Show when=move || has_second.get()>
                {one(Row::Text(Track::Second), "+ Druhý text na čiaru", "new-second")}
            </Show>
        </div>
    }
}

/// Who says when the texts and the backgrounds begin, and the way back to the notes.
#[component]
fn Leads(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let one = move |row: Row, name: &'static str, id: &'static str| {
        let is_led = desk.part(move |work| work.is_led(row));
        let said = move || words::led(name, is_led.get());
        let back = move |_| {
            line.step.set(None);
            desk.edit(|work| work.leave_to_notes(row));
        };
        view! {
            <div class="reach" data-testid=id>
                <p class="remark">{said}</p>
                <Show when=move || is_led.get()>
                    <button on:click=back>"Vrátiť na noty"</button>
                </Show>
            </div>
        }
    };
    view! {
        <section>
            {one(Row::Background, "Pozadia", "led-behind")}
            {one(Row::Text(Track::Main), "Texty", "led-texts")}
        </section>
    }
}
