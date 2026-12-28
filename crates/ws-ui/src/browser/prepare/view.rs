//! The page `/prepare/<number>`: the phrases of a song, a film of one of them, and its motions as
//! blocks that a finger moves. What is behind them is on the other side of the page.

pub mod behind;
pub mod course;
pub mod ideas;
mod rows;
pub mod songs;
pub mod sound;
pub mod style;
mod sung;
mod timeline;

use crate::prepare::film::Sheet;
use crate::prepare::ideas::Seen;
use crate::prepare::look::frame;
use crate::prepare::words::{self, Trouble};
use crate::prepare::work::{Side, Work, is_timed};
use behind::{Backgrounds, Choosing};
use course::{Course, Line};
use ideas::{Drafts, Wishes};
use leptos::ev::{Event, MouseEvent};
use leptos::html::Canvas;
use leptos::prelude::*;
use rows::{Looks, Rows};
use sound::{Places, Player, Sound};
use timeline::{Timeline, motion_of};
use ws_api::Scene;
use ws_api::prepare::{Feel, LETTERS, Lit, Loops, Motion, Phrase, Spot, Track, Used, Wall};

/// What a person asks for beside the changes themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Save,
    /// The song as it is saved now, without what was changed here.
    Again,
    /// The version before the one that is saved.
    Before,
    /// The change that is not possible here.
    Restore(Spot),
    /// Without it there is no film.
    TurnOn,
    /// Drafts of an AI for what is written there.
    Wish,
}

/// Everything that the page shows and the browser keeps up to date.
#[derive(Clone, Copy)]
pub struct Desk {
    pub work: RwSignal<Option<Work>>,
    pub side: RwSignal<Side>,
    /// The phrase that is chosen, by its place.
    pub place: RwSignal<usize>,
    /// The motion of it that is chosen.
    pub motion: RwSignal<Option<usize>>,
    /// The number of the background that is seen behind it.
    pub behind: RwSignal<Option<u16>>,
    /// The number of the background that is worked on.
    pub number: RwSignal<u16>,
    pub pick: RwSignal<Option<Choosing>>,
    /// The loops there are, once somebody wants to see them.
    pub loops: RwSignal<Option<Loops>>,
    /// The colour scenes of the lights; none while nobody told them.
    pub scenes: RwSignal<Vec<Scene>>,
    pub trouble: RwSignal<Option<Trouble>>,
    /// What the service does differently than the phrase asks.
    pub notes: RwSignal<Vec<String>>,
    /// The song is being saved or opened: nothing can be changed or looked at.
    pub busy: RwSignal<bool>,
    pub sheet: RwSignal<Option<Sheet>>,
    /// A newer film is being drawn.
    pub waiting: RwSignal<bool>,
    /// Where the film is, in seconds.
    pub time: RwSignal<f64>,
    pub playing: RwSignal<bool>,
    /// The film shows the whole picture, not only what the wall shows of it.
    pub full: RwSignal<bool>,
    pub canvas: NodeRef<Canvas>,
    pub sound: Sound,
    pub drafts: Drafts,
    pub line: Line,
}

impl Desk {
    pub fn new(playing: bool) -> Desk {
        Desk {
            work: RwSignal::new(None),
            side: RwSignal::new(Side::Texts),
            place: RwSignal::new(0),
            motion: RwSignal::new(None),
            behind: RwSignal::new(None),
            number: RwSignal::new(0),
            pick: RwSignal::new(None),
            loops: RwSignal::new(None),
            scenes: RwSignal::new(Vec::new()),
            trouble: RwSignal::new(None),
            notes: RwSignal::new(Vec::new()),
            busy: RwSignal::new(true),
            sheet: RwSignal::new(None),
            waiting: RwSignal::new(false),
            time: RwSignal::new(0.0),
            playing: RwSignal::new(playing),
            full: RwSignal::new(false),
            canvas: NodeRef::new(),
            sound: Sound::new(),
            drafts: Drafts::new(),
            line: Line::new(),
        }
    }

    pub fn edit(self, change: impl FnOnce(&mut Work)) {
        self.work.update(|work| {
            if let Some(work) = work {
                change(work);
            }
        });
    }

    /// Puts a draft of the AI on the page, or `None` for what was there before.
    fn take(self, idea: Option<usize>) {
        let seen = untrack(|| self.seen());
        let mut shows = seen;
        self.motion.set(None);
        self.drafts.offer.update(|offer| {
            if let Some(offer) = offer {
                self.edit(|work| shows = offer.take(work, idea, seen));
            }
        });
        if shows.place != seen.place {
            self.place.set(shows.place);
        }
        if shows.number != seen.number {
            self.number.set(shows.number);
        }
        // Without a draft a new background is not there any more.
        self.settle();
    }

    /// What is chosen on the page.
    pub fn seen(self) -> Seen {
        Seen {
            side: self.side.get(),
            place: self.place.get(),
            number: self.number.get(),
        }
    }

    fn change(self, change: impl FnOnce(&mut Work, usize)) {
        let place = self.place.get_untracked();
        self.edit(|work| change(work, place));
    }

    /// Goes to the first background when the one that was worked on is not there any more.
    pub fn settle(self) {
        let (number, behind) = (self.number, self.behind);
        self.work.with_untracked(|work| {
            let Some(work) = work else { return };
            if work.background(number.get_untracked()).is_none() {
                let first = work.backgrounds().first();
                number.set(first.map_or(0, |one| one.number));
            }
            let is_gone = |number| work.background(number).is_none();
            if behind.get_untracked().is_some_and(is_gone) {
                behind.set(None);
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

    /// The rows show the look of the song, and it can leave a property to the event.
    fn rows(self) -> Rows {
        let is = move |get: &dyn Fn(&Work) -> bool| {
            self.work.with(|work| work.as_ref().is_some_and(get))
        };
        Rows {
            look: self.part(Work::look),
            fonts: self.part(|work| work.song().fonts.clone()),
            change: Callback::new(move |look| self.edit(|work| work.dress(look))),
            is_on: Callback::new(move |property| is(&|work| work.is_of_event(property))),
            turn: Callback::new(move |(property, on)| {
                self.edit(|work| work.leave_to_event(property, on));
            }),
            turns: "Ako celá akcia",
            is_held: Callback::new(move |property| is(&|work| work.is_held(property))),
            reach: Callback::new(move |property| {
                let reach = |work: &Work| work.reach(property);
                self.work
                    .with(|work| work.as_ref().map(reach).unwrap_or_default())
            }),
        }
    }

    /// The loops of the background that is worked on.
    fn lit(self) -> Memo<Vec<Lit>> {
        self.part(move |work| {
            let one = work.background(self.number.get());
            one.map(|one| one.loops.clone()).unwrap_or_default()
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

/// The head of each of these pages. `leave` says whether the page may be left now.
#[component]
pub fn Head(
    #[prop(into)] title: Signal<String>,
    /// Where the link leads, and its words.
    #[prop(default = ("/", "stav"))]
    link: (&'static str, &'static str),
    #[prop(optional)] leave: Option<Callback<(), bool>>,
) -> impl IntoView {
    let click = move |event: MouseEvent| {
        // Then the link opens beside this page, which stays.
        if event.ctrl_key() || event.meta_key() || event.shift_key() {
            return;
        }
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

/// Why something did not work, in the words of the page, and the way out of it.
fn troubles(
    trouble: RwSignal<Option<Trouble>>,
    text: fn(&Trouble) -> String,
    act: Callback<Act>,
) -> impl IntoView {
    move || {
        trouble.get().map(|trouble| {
            let way = match trouble {
                Trouble::Stale => Some((Act::Again, "Načítať znova")),
                Trouble::Elsewhere(spot) => Some((Act::Restore(spot), "Vrátiť späť")),
                Trouble::Off => Some((Act::TurnOn, "Zapnúť")),
                _ => None,
            };
            let way = way.map(|(way, name)| {
                view! { <button on:click=move |_| act.run(way)>{name}</button> }
            });
            view! {
                <section class="state bad trouble" role="alert" data-testid="trouble">
                    <p>{text(&trouble)}</p>
                    {way}
                </section>
            }
        })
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
    let is_open = Memo::new(move |_| desk.work.with(Option::is_some));
    let there = desk.part(|work| !work.phrases().is_empty());
    let behind = Memo::new(move |_| desk.side.get() == Side::Backgrounds);
    let course = Memo::new(move |_| desk.side.get() == Side::Course);
    let texts = Memo::new(move |_| desk.side.get() == Side::Texts);
    let opening = move || desk.work.with(Option::is_none) && desk.trouble.with(Option::is_none);
    let saved = move || {
        let busy = desk.busy.get();
        desk.work
            .with(|work| work.as_ref().map(|work| words::saved(work, busy)))
    };
    view! {
        <Head title=title link=("/prepare", "všetky skladby") leave=leave/>
        {troubles(desk.trouble, Trouble::text, act)}
        <Player sound=desk.sound/>
        <Show when=opening><p class="remark">"Skladba sa otvára…"</p></Show>
        <Show when=move || is_open.get()>
            <Halves desk=desk/>
            <Show
                when=move || !(behind.get() || course.get())
                fallback=move || {
                    view! {
                        <Show
                            when=move || course.get()
                            fallback=move || view! { <Backgrounds desk=desk act=act/> }
                        >
                            <Course desk=desk number=number act=act/>
                        </Show>
                    }
                }
            >
                <Show
                    when=move || there.get()
                    fallback=|| view! { <p class="remark">"Skladba nemá žiadnu frázu."</p> }
                >
                    <main class="desk" prop:inert=move || desk.busy.get()>
                        <Phrases desk=desk/>
                        <div class="work">
                            <Film desk=desk/>
                            <Show
                                when=move || texts.get()
                                fallback=move || {
                                    view! {
                                        <Wishes desk=desk act=act/>
                                        <Looks rows=desk.rows()/>
                                    }
                                }
                            >
                                <Text desk=desk/>
                                <Wishes desk=desk act=act/>
                                <Timeline desk=desk/>
                                <Chosen desk=desk/>
                            </Show>
                        </div>
                    </main>
                </Show>
            </Show>
            <Saving
                text=Signal::derive(saved)
                unsaved=desk.part(Work::unsaved)
                whole=desk.part(|work| work.mistake().is_none())
                before=desk.part(|work| work.song().has_before)
                busy=desk.busy
                act=act
            />
        </Show>
    }
}

/// The sides of a song.
#[component]
fn Halves(desk: Desk) -> impl IntoView {
    let one = move |side, name| {
        let is_on = move || desk.side.get() == side;
        view! {
            <button aria-pressed=move || is_on().to_string() on:click=move |_| desk.side.set(side)>
                {name}
            </button>
        }
    };
    view! {
        <nav class="halves" data-testid="halves">
            {one(Side::Texts, "Texty")} {one(Side::Look, "Vzhľad")}
            {one(Side::Backgrounds, "Pozadia")} {one(Side::Course, "Priebeh")}
        </nav>
    }
}

/// What is seen behind a phrase in its film.
#[component]
fn Behind(desk: Desk) -> impl IntoView {
    let numbers = desk.part(|work| {
        let all = work.backgrounds().iter();
        all.map(|one| one.number).collect::<Vec<_>>()
    });
    let one = move |behind: Option<u16>| {
        let is_on = move || desk.behind.get() == behind;
        let name = behind.map_or("žiadne".to_string(), |number| number.to_string());
        view! {
            <button
                aria-pressed=move || is_on().to_string()
                on:click=move |_| desk.behind.set(behind)
            >
                {name}
            </button>
        }
    };
    let all = move || {
        let numbers = numbers.get().into_iter().map(Some);
        [None].into_iter().chain(numbers).map(one).collect_view()
    };
    view! {
        <Show when=move || numbers.with(|numbers| !numbers.is_empty())>
            <div class="chips" data-testid="behind">
                <span>"Pozadie v ukážke"</span>
                {all}
            </div>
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
                let names: Vec<String> = motion.map(|used| work.label(&used.name)).collect();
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

/// Darkens what the LED wall does not show of the picture it lies on.
#[component]
fn LedWall(wall: Memo<Wall>) -> impl IntoView {
    let frame = Memo::new(move |_| frame(wall.get()));
    view! {
        <Show when=move || frame.with(Option::is_some)>
            <div class="led" data-testid="led" style:inset=move || frame.get()></div>
        </Show>
    }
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
    let texts = move || desk.side.get() != Side::Backgrounds;
    let wall = desk.part(|work| work.song().event.wall);
    let state = move || match (desk.waiting.get(), desk.sheet.with(Option::is_none)) {
        (true, _) => "Kreslí sa…",
        (false, true) => "Obraz tu zatiaľ nie je.",
        (false, false) if desk.sound.real.with(Option::is_some) => {
            "Text sa hýbe podľa zvuku z nahrávky."
        }
        (false, false) if texts() => "Bubon v ukážke je vymyslený.",
        (false, false) => "Prvé sekundy pozadia.",
    };
    // A wall that shows the whole picture has no other one.
    let is_cut = Memo::new(move |_| frame(wall.get()).is_some());
    let turn = move |_| desk.full.update(|full| *full = !*full);
    let other = move || match desk.full.get() {
        true => "Len to, čo je na stene",
        false => "Celý obraz",
    };
    view! {
        <section class="film">
            <div class="picture" style=("--shape", shape)>
                <canvas
                    node_ref=desk.canvas
                    data-testid="film"
                    class:old=move || desk.waiting.get()
                ></canvas>
                <Show when=move || desk.full.get()><LedWall wall=wall/></Show>
            </div>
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
            <div class="about-film">
                <p class="remark" data-testid="film-state">{state}</p>
                <Show when=move || is_cut.get()>
                    <button data-testid="full" on:click=turn>{other}</button>
                </Show>
            </div>
            <Show when=texts><Places desk=desk/><Behind desk=desk/></Show>
            <Show when=move || desk.notes.with(|notes| !notes.is_empty())>
                <p class="remark" data-testid="lack">{words::LETTERS_LACK}</p>
            </Show>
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
                maxlength=LETTERS
                prop:value=move || text.get()
                on:input=write
            ></textarea>
        </label>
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
    let block = move || {
        let block = phrase.with(|phrase| motion_of(phrase, desk.motion.get()?)?.1);
        block.map(|block| words::block(&block))
    };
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
    let chosen = Memo::new(move |_| {
        let name = name.get()?;
        motions.with(|motions| motions.iter().find(|motion| motion.name == name).cloned())
    });
    let choice = desk.part(move |work| match pick.get() {
        None => Vec::new(),
        Some(Pick::New) => work.choice(None),
        Some(Pick::Another) => work.choice(name.get().as_deref()),
    });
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
    let is_timed = Memo::new(move |_| phrase.with(is_timed));
    let one = move || {
        chosen.get().map(|motion| {
            view! {
                <section class="motion" data-testid="motion">
                    <h2>{motion.label}</h2>
                    <p class="remark">{motion.about}</p>
                    <p class="remark" data-testid="block">{block}</p>
                    <Show when=move || motion.sung>
                        <p class="remark" data-testid="sung-words">
                            {move || words::sung(is_timed.get())}
                        </p>
                    </Show>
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
            <Motions choice=choice take=take/>
        </Show>
    }
}

/// The motions to choose from with what they look like, by the feeling they give.
#[component]
fn Motions(
    choice: Memo<Vec<(Option<Feel>, Vec<Motion>)>>,
    take: Callback<String>,
) -> impl IntoView {
    let one = move |motion: Motion| {
        let name = motion.name;
        view! {
            <li>
                <button data-motion=name.clone() on:click=move |_| take.run(name.clone())>
                    <strong>{motion.label}</strong>
                    <em>{words::kind(motion.kind)}</em>
                    <span>{motion.about}</span>
                </button>
            </li>
        }
    };
    let groups = move || {
        let groups = choice.get().into_iter().map(|(feel, motions)| {
            let motions = motions.into_iter().map(one).collect_view();
            view! {
                <h3>{words::feel(feel)}</h3>
                <ul class="motions">{motions}</ul>
            }
        });
        groups.collect_view()
    };
    view! { <section data-testid="motions">{groups}</section> }
}

/// The bar at the bottom: what is not saved, and what can be done with it.
#[component]
fn Saving(
    #[prop(into)] text: Signal<Option<String>>,
    #[prop(into)] unsaved: Signal<bool>,
    /// Without a mistake.
    #[prop(into)]
    whole: Signal<bool>,
    /// There is a version before.
    #[prop(into)]
    before: Signal<bool>,
    busy: RwSignal<bool>,
    act: Callback<Act>,
) -> impl IntoView {
    let run = move |what| move |_| act.run(what);
    view! {
        <footer class="saving" class:unsaved=move || unsaved.get()>
            <p data-testid="saved" aria-live="polite">{move || text.get()}</p>
            <button
                data-testid="before"
                disabled=move || busy.get() || unsaved.get() || !before.get()
                on:click=run(Act::Before)
            >
                "Predošlá verzia"
            </button>
            <button
                data-testid="back"
                disabled=move || busy.get() || !unsaved.get()
                on:click=run(Act::Again)
            >
                "Zahodiť zmeny"
            </button>
            <button
                class="save"
                data-testid="save"
                disabled=move || busy.get() || !unsaved.get() || !whole.get()
                on:click=run(Act::Save)
            >
                "Uložiť"
            </button>
        </footer>
    }
}
