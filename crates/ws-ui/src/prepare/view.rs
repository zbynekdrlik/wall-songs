//! The page `/prepare/<number>`: the phrases of a song, a film of one of them, and its motions as
//! blocks that a finger moves.

use super::film::Sheet;
use super::timeline::{Grip, beats, dragged, grips, longer, numbers, percent, shown};
use super::words::{self, Trouble};
use super::work::Work;
use leptos::ev::{Event, MouseEvent, PointerEvent};
use leptos::html::Canvas;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;
use ws_api::prepare::{Block, Kind, Motion, Phrase, Track, Used};

/// A finger that only taps moves a little. In pixels.
const TAP: f64 = 6.0;

/// What a person asks for beside the changes themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Save,
    /// The song as it is saved now, without what was changed here.
    Again,
    /// The version before the one that is saved.
    Before,
}

/// Everything that the page shows and the browser keeps up to date.
#[derive(Clone, Copy)]
pub struct Desk {
    pub work: RwSignal<Option<Work>>,
    /// The phrase that is chosen, by its place.
    pub place: RwSignal<usize>,
    /// The motion of it that is chosen.
    pub motion: RwSignal<Option<usize>>,
    pub trouble: RwSignal<Option<Trouble>>,
    /// What the service does differently than the phrase asks.
    pub notes: RwSignal<Vec<String>>,
    /// The song is being saved or opened: nothing can be changed.
    pub busy: RwSignal<bool>,
    pub sheet: RwSignal<Option<Sheet>>,
    /// A newer film is being drawn.
    pub waiting: RwSignal<bool>,
    /// Where the film is, in seconds.
    pub time: RwSignal<f64>,
    pub playing: RwSignal<bool>,
    pub canvas: NodeRef<Canvas>,
}

impl Desk {
    pub fn new(playing: bool) -> Desk {
        Desk {
            work: RwSignal::new(None),
            place: RwSignal::new(0),
            motion: RwSignal::new(None),
            trouble: RwSignal::new(None),
            notes: RwSignal::new(Vec::new()),
            busy: RwSignal::new(true),
            sheet: RwSignal::new(None),
            waiting: RwSignal::new(false),
            time: RwSignal::new(0.0),
            playing: RwSignal::new(playing),
            canvas: NodeRef::new(),
        }
    }

    fn change(self, change: impl FnOnce(&mut Work, usize)) {
        let place = self.place.get_untracked();
        self.work.update(|work| {
            if let Some(work) = work {
                change(work, place);
            }
        });
    }

    fn part<T>(self, get: impl Fn(&Work) -> T + Send + Sync + 'static) -> Memo<T>
    where
        T: Default + PartialEq + Send + Sync + 'static,
    {
        Memo::new(move |_| {
            self.work
                .with(|work| work.as_ref().map(&get).unwrap_or_default())
        })
    }

    /// The phrase that is chosen.
    fn phrase(self) -> Memo<Phrase> {
        self.part(move |work| {
            let phrase = work.phrases().get(self.place.get());
            phrase.cloned().unwrap_or_default()
        })
    }
}

/// The head of both pages. `leave` says whether the page may be left now.
#[component]
pub fn Head(
    #[prop(into)] title: Signal<String>,
    /// Where the link leads, and its words.
    #[prop(default = ("/", "stav"))]
    link: (&'static str, &'static str),
    #[prop(optional)] leave: Option<Callback<(), bool>>,
) -> impl IntoView {
    let click = move |event: MouseEvent| {
        if leave.is_some_and(|leave| !leave.run(())) {
            event.prevent_default();
        }
    };
    view! {
        <header>
            <h1>{title}</h1>
            <span class="version" data-testid="version">
                {concat!("v", env!("CARGO_PKG_VERSION"))}
            </span>
            <a href=link.0 on:click=click>{link.1}</a>
        </header>
    }
}

#[component]
pub fn SongPage(
    number: u16,
    desk: Desk,
    act: Callback<Act>,
    leave: Callback<(), bool>,
) -> impl IntoView {
    let title = desk.part(|work| work.song().title.clone());
    let title = Signal::derive(move || format!("{number:03} {}", title.get()));
    let there = desk.part(|work| !work.phrases().is_empty());
    let empty = desk.part(|work| work.phrases().is_empty());
    let opening = move || desk.work.with(Option::is_none) && desk.trouble.with(Option::is_none);
    let trouble = move || {
        desk.trouble.get().map(|trouble| {
            let again = (trouble == Trouble::Stale).then(|| {
                let again = move |_| act.run(Act::Again);
                view! { <button on:click=again>"Načítať znova"</button> }
            });
            view! {
                <section class="state bad" role="alert" data-testid="trouble">
                    <p>{trouble.text()}</p>
                    {again}
                </section>
            }
        })
    };
    view! {
        <Head title=title link=("/prepare", "všetky skladby") leave=leave/>
        {trouble}
        <Show when=opening><p class="remark">"Skladba sa otvára…"</p></Show>
        <Show when=move || empty.get()>
            <p class="remark">"Skladba nemá žiadnu frázu."</p>
        </Show>
        <Show when=move || there.get()>
            <main class="desk" prop:inert=move || desk.busy.get()>
                <Phrases desk=desk/>
                <div class="work">
                    <Film desk=desk/>
                    <Text desk=desk/>
                    <Timeline desk=desk/>
                    <Chosen desk=desk/>
                </div>
            </main>
            <Saving desk=desk act=act/>
        </Show>
    }
}

/// All phrases of both tracks by their numbers.
#[component]
fn Phrases(desk: Desk) -> impl IntoView {
    let lines = desk.part(|work| {
        let lines = work.phrases().iter().enumerate();
        let mut lines: Vec<_> = lines
            .map(|(place, phrase)| {
                let motion = phrase.motion.iter();
                let names: Vec<&str> = motion.map(|used| used.name.as_str()).collect();
                let facts = [words::length(phrase), names.join(", ")];
                let facts = facts.into_iter().filter(|fact| !fact.is_empty());
                let facts: Vec<String> = facts.collect();
                let facts = facts.join(" · ");
                (
                    phrase.number,
                    phrase.track,
                    place,
                    phrase.text.clone(),
                    facts,
                )
            })
            .collect();
        lines.sort_by_key(|(number, track, ..)| (*number, *track));
        lines
    });
    let choose = move |place| {
        desk.place.set(place);
        desk.motion.set(None);
    };
    let lines = move || {
        let lines = lines.get().into_iter();
        let lines = lines.map(|(number, track, place, text, facts)| {
            let second = track == Track::Second;
            view! {
                <li>
                    <button
                        class="line"
                        class:second=second
                        class:on=move || desk.place.get() == place
                        aria-pressed=move || (desk.place.get() == place).to_string()
                        on:click=move |_| choose(place)
                    >
                        <span class="number">{number}</span>
                        <span>
                            <span class="words">{text}</span>
                            <span class="facts">{facts}</span>
                        </span>
                    </button>
                </li>
            }
        });
        lines.collect_view()
    };
    view! { <ol class="lines phrases" data-testid="phrases">{lines}</ol> }
}

#[component]
fn Film(desk: Desk) -> impl IntoView {
    let shape = move || {
        let sheet = desk.sheet.get();
        sheet.map(|sheet| format!("{} / {}", sheet.width, sheet.height))
    };
    let end = move || desk.sheet.get().map_or(0.0, |sheet| sheet.seconds());
    let name = move || match desk.playing.get() {
        true => "Zastaviť",
        false => "Prehrať",
    };
    let seek = move |event: Event| {
        if let Ok(time) = event_target_value(&event).parse() {
            desk.playing.set(false);
            desk.time.set(time);
        }
    };
    let state = move || match (desk.waiting.get(), desk.sheet.with(Option::is_none)) {
        (true, _) => "Kreslí sa…",
        (false, true) => "Obraz tu zatiaľ nie je.",
        (false, false) => "Bubon v ukážke je vymyslený.",
    };
    let notes = move || {
        let notes = desk.notes.get().into_iter();
        let notes = notes.map(|note| view! { <p class="remark">"Na stene inak: " {note}</p> });
        notes.collect_view()
    };
    view! {
        <section class="film">
            <canvas
                node_ref=desk.canvas
                data-testid="film"
                style:aspect-ratio=shape
                class:old=move || desk.waiting.get()
            ></canvas>
            <div class="play">
                <button
                    data-testid="play"
                    disabled=move || desk.sheet.with(Option::is_none)
                    on:click=move |_| desk.playing.update(|playing| *playing = !*playing)
                >
                    {name}
                </button>
                <input
                    type="range"
                    aria-label="Čas"
                    data-testid="time"
                    min="0"
                    step="0.04"
                    max=end
                    prop:value=move || desk.time.get().to_string()
                    on:input=seek
                />
                <output>{move || words::seconds(desk.time.get())}</output>
            </div>
            <p class="remark" data-testid="film-state">{state}</p>
            {notes}
        </section>
    }
}

#[component]
fn Text(desk: Desk) -> impl IntoView {
    let text = desk.phrase();
    let text = Memo::new(move |_| text.with(|phrase| phrase.text.clone()));
    let write = move |event: Event| {
        let text = event_target_value(&event);
        desk.change(|work, place| work.write(place, text));
    };
    view! {
        <label class="text">
            "Text frázy"
            <textarea
                data-testid="text"
                rows=move || text.with(|text| text.lines().count().max(2))
                prop:value=move || text.get()
                on:input=write
            ></textarea>
        </label>
    }
}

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

fn motion_of(phrase: &Phrase, motion: usize) -> Option<(Used, Option<Block>)> {
    let used = phrase.motion.get(motion)?.clone();
    let block = phrase.shape.blocks.get(motion).copied().flatten();
    Some((used, block))
}

#[component]
fn Timeline(desk: Desk) -> impl IntoView {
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
                        title="Pohyb jednotlivých slov a písmen. Mení ho len AI."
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
    let now = move || board.at(desk.time.get() * bpm.get() / 60.0);
    let ends = move || match phrase.with(|phrase| phrase.beats) {
        Some(_) => format!("Fráza trvá {}.", words::beats(board.length())),
        None => "Frázu ukončí tá, čo príde po nej. Potiahnutím konca dostane vlastnú dĺžku.".into(),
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
                        role="button"
                        aria-label="Koniec frázy"
                        data-testid="phrase-end"
                        style:left=move || board.at(board.length())
                        on:pointerdown=move |event| board.hold(&event, Held::Phrase)
                        on:pointermove=move |event| board.follow(&event)
                        on:pointerup=move |_| board.release()
                        on:pointercancel=move |_| board.drag.set(None)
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
            ></span>
        })
    };
    let inside = move || match held.get() {
        None => view! { <span class="nothing">"v tejto fráze nič nerobí"</span> }.into_any(),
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
                    title=words::kind(kind)
                    style:left=left
                    style:width=width
                    on:pointerdown=hold
                    on:pointermove=move |event| board.follow(&event)
                    on:pointerup=move |_| board.release()
                    on:pointercancel=move |_| board.drag.set(None)
                    on:click=move |_| board.desk.motion.set(Some(motion))
                >
                    {grips}
                </div>
            }
            .into_any()
        }
    };
    view! {
        <div class="lane" class:chosen=chosen data-testid=format!("lane-{name}")>
            <button
                class="name"
                aria-pressed=move || chosen().to_string()
                on:click=move |_| board.desk.motion.set(Some(motion))
            >
                {name.clone()}
            </button>
            <div class="rail">{inside}</div>
        </div>
    }
}

/// What a list of motions is open for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Another,
    New,
}

/// The motion that is chosen: how strong it is, another one instead of it, and away with it.
#[component]
fn Chosen(desk: Desk) -> impl IntoView {
    let phrase = desk.phrase();
    let motions = desk.part(|work| work.song().motions.clone());
    let pick = RwSignal::new(None);
    Effect::new(move |_| {
        // Another choice closes the list.
        let _ = (desk.place.get(), desk.motion.get());
        pick.set(None);
    });
    let used = Memo::new(move |_| {
        let motion = desk.motion.get()?;
        phrase.with(|phrase| phrase.motion.get(motion).cloned())
    });
    let name = Memo::new(move |_| used.get().map(|used| used.name));
    let strength = move || used.get().map_or(1.0, |used| used.strength);
    let set = move |event: Event| {
        let value = event_target_value(&event).parse::<f32>();
        if let (Ok(strength), Some(motion), Some(used)) =
            (value, desk.motion.get_untracked(), used.get_untracked())
        {
            let used = Used { strength, ..used };
            let block = phrase.with_untracked(|phrase| motion_of(phrase, motion));
            let block = block.and_then(|(_, block)| block);
            desk.change(|work, place| work.change(place, motion, used, block));
        }
    };
    let remove = move |_| {
        if let Some(motion) = desk.motion.get_untracked() {
            desk.motion.set(None);
            desk.change(|work, place| work.remove(place, motion));
        }
    };
    let take = Callback::new(move |name: String| {
        match (pick.get_untracked(), desk.motion.get_untracked()) {
            (Some(Pick::New), _) => {
                let mut added = None;
                desk.change(|work, place| added = work.add(place, &name));
                desk.motion.set(added);
            }
            (Some(Pick::Another), Some(motion)) => {
                desk.change(|work, place| work.replace(place, motion, &name));
            }
            _ => {}
        }
        pick.set(None);
    });
    let about = move |name: &str| {
        motions.with(|motions| {
            let motion = motions.iter().find(|motion| motion.name == name);
            motion.map(|motion| motion.about.clone())
        })
    };
    let open = move |what| {
        move |_| {
            pick.update(|pick| {
                *pick = match *pick {
                    Some(open) if open == what => None,
                    _ => Some(what),
                }
            });
        }
    };
    let one = move || {
        name.get().map(|name| {
            view! {
                <section class="motion" data-testid="motion">
                    <h2>{name.clone()}</h2>
                    <p class="remark">{about(&name)}</p>
                    <label class="strength">
                        "Sila"
                        <input
                            type="range"
                            data-testid="strength"
                            min=move || strength().min(0.0)
                            max=move || strength().max(2.0)
                            step="0.1"
                            prop:value=move || strength().to_string()
                            on:input=set
                        />
                        <output>{move || format!("{:.0} %", strength() * 100.0)}</output>
                    </label>
                    <div class="switches">
                        <button data-testid="another" on:click=open(Pick::Another)>
                            "Iný pohyb"
                        </button>
                        <button data-testid="away" on:click=remove>"Odobrať"</button>
                    </div>
                </section>
            }
        })
    };
    view! {
        {one}
        <button class="add" data-testid="add" on:click=open(Pick::New)>"+ Pridať pohyb"</button>
        <Show when=move || pick.get().is_some()>
            <Motions motions=motions take=take/>
        </Show>
    }
}

/// Every motion with what it looks like.
#[component]
fn Motions(motions: Memo<Vec<Motion>>, take: Callback<String>) -> impl IntoView {
    let all = move || {
        let motions = motions.get().into_iter().map(|Motion { name, about }| {
            let chosen = name.clone();
            view! {
                <li>
                    <button on:click=move |_| take.run(chosen.clone())>
                        <strong>{name}</strong>
                        <span>{about}</span>
                    </button>
                </li>
            }
        });
        motions.collect_view()
    };
    view! { <ul class="motions" data-testid="motions">{all}</ul> }
}

#[component]
fn Saving(desk: Desk, act: Callback<Act>) -> impl IntoView {
    let unsaved = desk.part(Work::unsaved);
    let whole = desk.part(|work| work.mistake().is_none());
    let before = desk.part(|work| work.song().has_before);
    let text = move || {
        let busy = desk.busy.get();
        desk.work
            .with(|work| work.as_ref().map(|work| words::saved(work, busy)))
    };
    let run = move |what| move |_| act.run(what);
    view! {
        <footer class="saving" class:unsaved=move || unsaved.get()>
            <p data-testid="saved" aria-live="polite">{text}</p>
            <button
                data-testid="before"
                disabled=move || desk.busy.get() || unsaved.get() || !before.get()
                on:click=run(Act::Before)
            >
                "Predošlá verzia"
            </button>
            <button
                data-testid="back"
                disabled=move || desk.busy.get() || !unsaved.get()
                on:click=run(Act::Again)
            >
                "Zahodiť zmeny"
            </button>
            <button
                class="save"
                data-testid="save"
                disabled=move || desk.busy.get() || !unsaved.get() || !whole.get()
                on:click=run(Act::Save)
            >
                "Uložiť"
            </button>
        </footer>
    }
}
