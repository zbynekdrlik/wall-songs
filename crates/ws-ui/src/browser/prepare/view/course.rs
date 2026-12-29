//! The side of the page with the whole song: its passages, how loud the hall was, and under it
//! which background and which text is on when. A line goes through it with the sound, and a finger
//! moves where each of them begins.

use super::behind::small;
use super::ideas::Wishes;
use super::sung::BySinging;
use super::timeline::mine;
use super::{Act, Desk, Side, Work, words};
use crate::browser::prepare::course::{day, failed, sounding};
use crate::prepare::sung::State;
use crate::prepare::timeline::{TAP, beats, percent};
use crate::prepare::work::course::{
    Item, Row, Step, ZOOMS, dragged, is_unsure, on, passage, played, seen, time, unheard, wave,
    whole,
};
use leptos::ev::{Event, MouseEvent, PointerEvent};
use leptos::html::{Audio, Canvas, Div};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;
use ws_api::prepare::course::Known;
use ws_api::prepare::{Track, What};

/// What the page knows of the song as a whole, and the line that goes through it.
/// Seconds that the letters of a text have to come before it is seen.
const COMES: f64 = 1.5;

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
    /// The picture of the place. It is `drawn` when the song has something at some place, and
    /// `late` when the picture that is seen is of another place.
    pub canvas: NodeRef<Canvas>,
    pub drawn: RwSignal<bool>,
    pub late: RwSignal<bool>,
    /// The beat that is seen when it is not the one of the line: a text that was chosen is seen
    /// when it has come, and not in the moment when it begins to come.
    pub look: RwSignal<Option<f64>>,
    /// Counts the questions, so that an older answer is not taken for the newest.
    pub asked: StoredValue<u32>,
    /// How far it is with the texts timed by the singing.
    pub sung: RwSignal<State>,
    /// The texts of it that were not heard well, by their beats.
    pub unsure: RwSignal<Vec<(Track, f64)>>,
    /// Counts these questions.
    pub listens: StoredValue<u32>,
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
            canvas: NodeRef::new(),
            drawn: RwSignal::new(false),
            late: RwSignal::new(false),
            look: RwSignal::new(None),
            asked: StoredValue::new(0),
            sung: RwSignal::new(State::Idle),
            unsure: RwSignal::new(Vec::new()),
            listens: StoredValue::new(0),
        }
    }

    /// The moment of beat 0 of the time whose sound there is.
    pub fn heard(self) -> Option<u64> {
        self.known
            .with(|known| sounding(known.as_ref()).map(|heard| heard.zero))
    }

    pub fn jump(self, beat: f64) {
        self.look.set(None);
        self.beat.set(beat.max(0.0));
        self.jumps.update(|jumps| *jumps += 1);
    }
}

impl Desk {
    /// Something of the song that depends on how it was played, too.
    pub fn seen_as<T>(self, get: impl Fn(&Work, &Known) -> T + Send + Sync + 'static) -> Memo<T>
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
    pub fn conduct(self, change: impl FnOnce(&mut Work, &Known)) {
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
pub struct Board {
    pub desk: Desk,
    pub line: Line,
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
                let step = steps.get(drag.place)?;
                Some((drag.place, step.from + drag.by?))
            });
            match to {
                Some((place, to)) => dragged(&steps, row, place, to),
                None => steps,
            }
        })
    }

    /// The step of a row that is on where the line is.
    fn now(self, row: Row) -> Memo<Option<(usize, Item)>> {
        let steps = self.steps(row);
        let now = Memo::new(move |_| {
            steps.with(|steps| {
                let place = on(steps, self.line.beat.get())?;
                Some((place, *steps.get(place)?))
            })
        });
        Memo::new(move |_| {
            let (place, step) = now.get()?;
            let until = step.from + self.stays(step.item);
            (self.line.beat.get() < until).then_some((place, step.item))
        })
    }

    /// How many beats something stays at most.
    fn stays(self, item: Item) -> f64 {
        let its = |work: &Option<Work>| work.as_ref()?.stays(item);
        self.desk.work.with(its).unwrap_or(f64::INFINITY)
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
                let from = work.steps(known, row).get(place).map(|step| step.from);
                if let Some(from) = from {
                    work.drag(known, row, place, from + by);
                }
            });
        }
        self.drag.set(None);
    }

    /// Chooses a step. The line goes there, unless it is playing.
    pub fn choose(self, row: Row, place: usize) {
        self.line.step.set(Some((row, place)));
        let most = COMES * self.bpm.get_untracked() / 60.0;
        let its = |work: &Option<Work>| {
            let known = self.line.known.get_untracked()?;
            let work = work.as_ref()?;
            let steps = work.steps(&known, row);
            let step = steps.get(place)?;
            let stays = work.stays(step.item).unwrap_or(f64::INFINITY);
            Some((step.from, seen(&steps, place, stays, most)))
        };
        if !self.line.playing.get_untracked()
            && let Some((from, look)) = self.desk.work.with_untracked(its)
        {
            self.line.jump(from);
            self.line.look.set(look);
        }
    }
}

#[component]
pub fn Course(desk: Desk, number: u16, act: Callback<Act>) -> impl IntoView {
    let line = desk.line;
    on_cleanup(move || line.playing.set(false));
    let there = Memo::new(move |_| line.known.with(Option::is_some));
    let board = Board {
        desk,
        line,
        whole: desk.whole(),
        bpm: desk.bpm(),
        drag: RwSignal::new(None),
    };
    let rows = desk.part(Work::rows);
    view! {
        <main class="desk course" prop:inert=move || desk.busy.get()>
            <Show
                when=move || there.get()
                fallback=|| view! { <p class="remark">"Priebeh sa načítava…"</p> }
            >
                <Wall board=board/>
                <Playing board=board number=number/>
                <div class="at-line">
                    <Now board=board/>
                    <Begin board=board/>
                </div>
                <Song board=board rows=rows/>
                <BySinging board=board number=number/>
                <Chosen board=board/>
                <New board=board rows=rows/>
                <Moving board=board/>
                <Leads board=board/>
                <Wishes desk=desk act=act/>
            </Show>
        </main>
    }
}

/// What the LED wall shows where the line is.
#[component]
fn Wall(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let wall = desk.part(|work| work.song().event.wall);
    let shape = move || {
        let wall = wall.get();
        format!("--wall: {} / {}", wall.width, wall.height)
    };
    // The first picture of a loop takes some seconds. In trouble nothing is drawn.
    let is_awaited = move || line.late.get() && desk.trouble.with(Option::is_none);
    view! {
        <Show when=move || line.drawn.get()>
            <div class="on-wall">
                <canvas
                    node_ref=line.canvas
                    data-testid="wall-picture"
                    aria-label="Obraz na LED stene"
                    style=shape
                    class:old=move || line.late.get()
                ></canvas>
                <Show when=is_awaited>
                    <p class="awaited" data-testid="wall-drawing">"Kreslí sa…"</p>
                </Show>
            </div>
        </Show>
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

/// Which time of the song this is, and what was not in it.
#[component]
fn Played(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let state = move || {
        if line.failed.get() {
            return "Zvuk sa nepodarilo načítať, skús to ešte raz.".to_string();
        }
        line.known.with(|known| {
            let heard = known.as_ref().and_then(|known| known.heard.as_ref());
            played(heard, day)
        })
    };
    // Once the song leads itself, that is what a person made of it.
    let by_notes = desk.part(|work| !(work.is_led(Row::Texts) && work.is_led(Row::Background)));
    let missing = move || {
        let missing = line.known.with(|known| {
            let missing = known.as_ref().map(unheard).unwrap_or_default().into_iter();
            let missing = missing.map(|one| format!("{} od {}", one.name, board.time(one.beat)));
            missing.collect::<Vec<_>>().join(", ")
        });
        Some(missing).filter(|missing| by_notes.get() && !missing.is_empty())
    };
    view! {
        <p class="remark" data-testid="played">{state}</p>
        <Show when=move || missing().is_some()>
            <p class="remark" data-testid="unheard">
                "Tieto časti kapela za posledných 30 dní nehrala, preto tu nemajú texty ani pozadia: "
                {missing} ". Doplň ich skôr, než skladba pôjde podľa tejto osi."
            </p>
        </Show>
    }
}

/// What is on the wall where the line is.
#[component]
fn Now(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let behind = board.now(Row::Background);
    let lights = desk.part(move |work| behind.get().map(|(_, item)| lights(work, item)));
    let texts = [Row::Texts, Row::Below].map(|row| {
        let now = board.now(row);
        let text = desk.part(move |work| now.get().map(|(_, item)| said(work, item)));
        view! {
            <Show when=move || text.with(|text| text.as_ref().is_some_and(|text| !text.is_empty()))>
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
            <span class="strip">{move || pictures(desk, lights.get().unwrap_or_default())}</span>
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
        let step = steps.get(place).filter(|step| !work.is_by_set(step))?;
        Some((row, place, called(work, step.item), steps.len()))
    });
    let begin = move |_| {
        let Some((row, mut place, _, count)) = its.get_untracked() else {
            return;
        };
        let beat = line.beat.get_untracked();
        desk.conduct(|work, known| place = work.begin_at(known, row, place, beat));
        // The next one waits for its tap.
        if line.playing.get_untracked() {
            place += 1;
        }
        line.step.set((place < count).then_some((row, place)));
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

/// Whether the band's set says when a text is sung; then it cannot be moved here.
fn by_set(desk: Desk, step: impl Fn() -> Option<Step> + Send + Sync + 'static) -> Memo<bool> {
    desk.part(move |work| step().is_some_and(|step| work.is_by_set(&step)))
}

/// What a person calls that which begins with a step.
fn called(work: &Work, item: Item) -> String {
    match item {
        Item::End => "koniec textu".into(),
        Item::Calm => "pokoj".into(),
        Item::Background(number) => format!("pozadie {number}"),
        Item::Phrase(..) => {
            let text = said(work, item);
            text.lines().collect::<Vec<_>>().join(" / ")
        }
    }
}

/// What shines in a background.
fn lights(work: &Work, item: Item) -> Vec<What> {
    let one = match item {
        Item::Background(number) => work.background(number),
        Item::Phrase(..) | Item::End | Item::Calm => None,
    };
    let loops = one.map(|one| one.loops.iter().map(|lit| lit.what.clone()));
    loops.into_iter().flatten().collect()
}

fn pictures(desk: Desk, lights: Vec<What>) -> impl IntoView {
    let pictures = lights.into_iter().map(|what| small(desk, what));
    pictures.collect_view()
}

/// The words of a phrase.
fn said(work: &Work, item: Item) -> String {
    let place = match item {
        Item::Phrase(track, number) => work.place_of(track, number),
        Item::Background(_) | Item::End | Item::Calm => None,
    };
    let phrase = place.and_then(|place| work.phrases().get(place));
    phrase.map(|phrase| phrase.text.clone()).unwrap_or_default()
}

/// The whole song from the left to the right.
#[component]
fn Song(board: Board, rows: Memo<Vec<Row>>) -> impl IntoView {
    let Board { line, .. } = board;
    let scroller = NodeRef::<Div>::new();
    let wide = move || ZOOMS[line.zoom.get().min(ZOOMS.len() - 1)];
    // Where the line goes, the page goes too.
    Effect::new(move |_| {
        let _ = wide();
        let part = line.beat.get() / board.whole.get();
        request_animation_frame(move || {
            // Somebody may have left this side before the next picture.
            let Some(scroller) = scroller.try_get_untracked().flatten() else {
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
                <Played board=board/>
                {zoom(-1, "Oddialiť", "−", "zoom-out")} {zoom(1, "Priblížiť", "+", "zoom-in")}
            </div>
            <div class="scroller" node_ref=scroller>
                <div class="long" style:width=move || format!("{}%", wide() * 100.0)>
                    <div class="passages" data-testid="passages" on:click=jump>{passages}</div>
                    <div class="wave" data-testid="wave" on:click=jump>{sound}</div>
                    {move || {
                        let rows = rows.get().into_iter();
                        rows.map(|row| view! { <Steps board=board row=row/> }).collect_view()
                    }}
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
        Row::Texts => "steps-texts",
        Row::Below => "steps-below",
    }
}

/// One row of the song.
#[component]
fn Steps(board: Board, row: Row) -> impl IntoView {
    let steps = board.steps(row);
    let count = Memo::new(move |_| steps.with(Vec::len));
    let now = board.now(row);
    // A step stays while a finger holds its beginning: only what is in it changes.
    let all = move || {
        let all = 0..count.get();
        all.map(|place| view! { <Begins board=board row=row place=place steps=steps now=now/> })
            .collect_view()
    };
    let name = match row {
        Row::Background => "Pozadia",
        Row::Texts => "Texty",
        Row::Below => "Texty dole",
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
    now: Memo<Option<(usize, Item)>>,
) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let its = Memo::new(move |_| {
        steps.with(|steps| {
            let step = *steps.get(place)?;
            Some((step, steps.get(place + 1).map(|next| next.from)))
        })
    });
    let item = Memo::new(move |_| its.get().map_or(Item::End, |(step, _)| step.item));
    let left = move || its.get().map(|(step, _)| board.at(step.from));
    let width = move || {
        let (step, next) = its.get()?;
        let whole = board.whole.get();
        let long = next.unwrap_or(whole) - step.from;
        let width = percent(long.min(board.stays(step.item)), whole);
        Some(format!("{width}%"))
    };
    let is_chosen = Memo::new(move |_| line.step.get() == Some((row, place)));
    let inside = if row == Row::Background {
        let lights = desk.part(move |work| lights(work, item.get()));
        let number = move || match item.get() {
            Item::Background(number) => number.to_string(),
            Item::Calm => "pokoj".into(),
            Item::Phrase(..) | Item::End => String::new(),
        };
        view! {
            <span class="strip">{move || pictures(desk, lights.get())}</span>
            <span>{number}</span>
        }
        .into_any()
    } else {
        let text = desk.part(move |work| said(work, item.get()));
        view! { <span>{move || text.get()}</span> }.into_any()
    };
    let is_doubtful = desk.part(move |work| {
        let Some((step, _)) = its.get() else {
            return false;
        };
        match &work.song().by_set {
            Some(missing) => is_unsure(&step, missing),
            None => line.unsure.with(|unsure| is_unsure(&step, unsure)),
        }
    });
    let is_by_set = by_set(desk, move || its.get().map(|(step, _)| step));
    let is_missing = desk.part(|work| work.song().by_set.is_some());
    let name = move || {
        let from = its.get().map(|(step, _)| board.time(step.from));
        let what = match item.get() {
            Item::End => "bez textu".to_string(),
            Item::Calm => "pokoj".to_string(),
            Item::Background(number) => format!("pozadie {number}"),
            Item::Phrase(Track::Main, number) => format!("fráza {number}"),
            Item::Phrase(Track::Second, number) => format!("druhá fráza {number}"),
        };
        let doubt = match (is_doubtful.get(), is_missing.get()) {
            (true, true) => ", v Abletone nie je",
            (true, false) => ", nebolo dobre počuť",
            (false, _) => "",
        };
        format!("{what} od {}{doubt}", from.unwrap_or_default())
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
            class:on=move || now.get().is_some_and(|(now, _)| now == place)
            class:none=move || item.get().is_rest()
            class:unsure=is_doubtful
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
            <Show when=move || is_chosen.get() && !is_by_set.get()>{grip}</Show>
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
    let is_by_set = by_set(desk, move || step.get());
    let item = Memo::new(move |_| step.get().map_or(Item::End, |step| step.item));
    let title = move || {
        let from = step.get().map(|step| board.time(step.from));
        let what = match row {
            Row::Background => "Pozadie",
            Row::Texts | Row::Below => "Text",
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
    let turn = Callback::new(move |item: Item| {
        change(&|work, known, place| work.turn_into(known, row, place, item));
    });
    let nudge = move |by: f64| {
        move |_| {
            if let Some(step) = step.get_untracked() {
                change(&|work, known, place| work.drag(known, row, place, step.from + by));
            }
        }
    };
    let is_last = desk.seen_as(move |work, known| work.is_last_step(known, row));
    let away = move |_| {
        change(&|work, known, place| work.drop_step(known, row, place));
        line.step.set(None);
    };
    // What is on there is changed on its own side of the page.
    let work_on = move |_| match item.get_untracked() {
        Item::Background(number) => {
            desk.number.set(number);
            desk.side.set(Side::Backgrounds);
        }
        Item::Phrase(track, number) => {
            let place = |work: &Option<Work>| work.as_ref()?.place_of(track, number);
            if let Some(place) = desk.work.with_untracked(place) {
                desk.place.set(place);
                desk.motion.set(None);
                desk.side.set(Side::Texts);
            }
        }
        Item::End | Item::Calm => {}
    };
    let choice = move || match row {
        Row::Background => view! { <Behind desk=desk item=item turn=turn/> }.into_any(),
        Row::Texts | Row::Below => {
            view! { <Text desk=desk row=row item=item turn=turn/> }.into_any()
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
                <Show
                    when=move || !is_by_set.get()
                    fallback=|| {
                        view! {
                            <p class="remark" data-testid="by-set">
                                "Kedy sa tento text spieva, hovoria slová v Abletone. Zmeň to tam."
                            </p>
                        }
                    }
                >
                    {choice}
                </Show>
                <div class="switches">
                    <button
                        data-testid="earlier-step"
                        disabled=is_by_set
                        on:click=nudge(-row.grain())
                    >
                        "◂ Skôr"
                    </button>
                    <button
                        data-testid="later-step"
                        disabled=is_by_set
                        on:click=nudge(row.grain())
                    >
                        "Neskôr ▸"
                    </button>
                    <button
                        data-testid="work-on"
                        disabled=move || item.get().is_rest()
                        on:click=work_on
                    >
                        {match row {
                            Row::Background => "Upraviť pozadie",
                            Row::Texts | Row::Below => "Upraviť text",
                        }}
                    </button>
                    <button
                        data-testid="drop-step"
                        disabled=move || is_last.get() || is_by_set.get()
                        on:click=away
                    >
                        "Odobrať"
                    </button>
                </div>
            </section>
        </Show>
    }
}

/// The backgrounds of the song to choose from, and the calm of the one before.
#[component]
fn Behind(desk: Desk, item: Memo<Item>, turn: Callback<Item>) -> impl IntoView {
    let all = desk.part(|work| {
        let all = work.items(Row::Background).into_iter().chain([Item::Calm]);
        let all = all.map(|item| (item, called(work, item), lights(work, item)));
        all.collect::<Vec<_>>()
    });
    let one = move |(its, name, lights): (Item, String, Vec<What>)| {
        view! {
            <button
                class="tile"
                aria-pressed=move || (item.get() == its).to_string()
                on:click=move |_| turn.run(its)
            >
                <span class="strip">{pictures(desk, lights)}</span>
                <span>{name}</span>
            </button>
        }
    };
    let all = move || all.get().into_iter().map(one).collect_view();
    view! { <div class="wall-of-loops" data-testid="step-behind">{all}</div> }
}

/// The phrases of a row to choose from.
#[component]
fn Text(desk: Desk, row: Row, item: Memo<Item>, turn: Callback<Item>) -> impl IntoView {
    let all = desk.part(move |work| {
        let all = work.items(row).into_iter();
        all.map(|item| (item, called(work, item)))
            .collect::<Vec<_>>()
    });
    let one = move |(place, (its, text)): (usize, (Item, String))| {
        let number = match its {
            Item::Phrase(Track::Main, number) => number.to_string(),
            Item::Phrase(Track::Second, number) => format!("druhá {number}"),
            Item::Background(_) | Item::End | Item::Calm => String::new(),
        };
        view! {
            <option value=place.to_string() prop:selected=move || item.get() == its>
                {format!("{number} · {text}")}
            </option>
        }
    };
    let choose = move |event: Event| {
        let place = event_target_value(&event).parse::<usize>();
        let its = all.with_untracked(|all| Some(all.get(place.ok()?)?.0));
        turn.run(its.unwrap_or(Item::End));
    };
    let options = move || all.get().into_iter().enumerate().map(one).collect_view();
    view! {
        <select aria-label="Čo sa tu začne" data-testid="step-text" on:change=choose>
            <option value="" prop:selected=move || item.get() == Item::End>
                "Bez textu"
            </option>
            {options}
        </select>
    }
}

/// The buttons that put something new where the line is.
#[component]
fn New(board: Board, rows: Memo<Vec<Row>>) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let one = move |row: Row| {
        let (name, id) = match row {
            Row::Background => ("+ Pozadie na čiaru", "new-behind"),
            Row::Texts => ("+ Text na čiaru", "new-text"),
            Row::Below => ("+ Text dole na čiaru", "new-below"),
        };
        let none = desk.part(move |work| work.items(row).is_empty());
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
            {move || rows.get().into_iter().map(one).collect_view()}
        </div>
    }
}

/// The passages in which the texts move otherwise than they say themselves.
#[component]
fn Moving(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let parts = desk.seen_as(|work, known| {
        let parts = work.parts().iter();
        let told = parts.map(|part| {
            // A text can begin a little before its passage.
            let middle = f64::midpoint(part.from, part.to);
            let begin = passage(known, (part.from + 4.0).min(middle));
            let motions = part.motion.iter().map(|used| work.label(&used.name));
            let motions: Vec<String> = motions.collect();
            let name = begin.unwrap_or("Časť skladby").to_string();
            (name, part.from, part.to, motions.join(" + "))
        });
        told.collect::<Vec<_>>()
    });
    let list = move || {
        let parts = parts.get().into_iter().enumerate();
        let one = |(place, (name, from, to, motions)): (usize, (String, f64, f64, String))| {
            let time = format!("{name}, {} až {}", board.time(from), board.time(to));
            view! {
                <li class="reach">
                    <p class="remark">{time} ": " <strong>{motions}</strong></p>
                    <button on:click=move |_| line.jump(from)>"Ísť tam"</button>
                    <button on:click=move |_| desk.edit(|work| work.drop_part(place))>
                        "Nechať podľa fráz"
                    </button>
                </li>
            }
        };
        parts.map(one).collect_view()
    };
    view! {
        <Show when=move || !parts.with(Vec::is_empty)>
            <section data-testid="moving">
                <h2>"Kde prídu texty inak"</h2>
                <ul class="moving">{list}</ul>
            </section>
        </Show>
    }
}

/// Who says when the texts and the backgrounds begin, and the way back to who did before.
#[component]
fn Leads(board: Board) -> impl IntoView {
    let Board { desk, line, .. } = board;
    let by_slides = desk.part(|work| work.song().by_slides);
    let one = move |row: Row, name: &'static str, id: &'static str| {
        let is_led = desk.part(move |work| work.is_led(row));
        // The slides have nothing to do with what is behind the texts.
        let slides = move || row != Row::Background && by_slides.get();
        let said = move || words::led(name, is_led.get(), slides());
        let back = move |_| {
            line.step.set(None);
            desk.edit(|work| work.leave(row));
        };
        view! {
            <div class="reach" data-testid=id>
                <p class="remark">{said}</p>
                <Show when=move || is_led.get()>
                    <button on:click=back>{move || words::back(slides())}</button>
                </Show>
            </div>
        }
    };
    view! {
        <section>
            {one(Row::Background, "Pozadia", "led-behind")}
            {one(Row::Texts, "Texty", "led-texts")}
        </section>
    }
}
