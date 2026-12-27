//! Beside the film: how a phrase, the letters or a background should feel, and the drafts of an AI
//! for it.

use super::behind::small;
use super::{Act, Desk};
use crate::prepare::ideas::{HEARD, Offer, TAPS, reach, silent, turns};
use crate::prepare::loops;
use crate::prepare::words::Trouble;
use crate::prepare::work::Side;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use ws_api::prepare::ideas::{Idea, Made, WORDS};
use ws_api::prepare::{Lit, Look};

/// What the page knows of the drafts.
#[derive(Clone, Copy)]
pub struct Drafts {
    /// How it should feel, in the words of the person.
    pub words: RwSignal<String>,
    /// The wish is about the whole song and not only about the chosen phrase.
    whole: RwSignal<bool>,
    /// It is about a new background and not about the chosen one.
    new: RwSignal<bool>,
    /// The AI is thinking.
    pub asking: RwSignal<bool>,
    pub offer: RwSignal<Option<Offer>>,
    /// Why there are none.
    pub silent: RwSignal<Option<Trouble>>,
}

impl Drafts {
    pub fn new() -> Drafts {
        Drafts {
            words: RwSignal::new(String::new()),
            whole: RwSignal::new(false),
            new: RwSignal::new(false),
            asking: RwSignal::new(false),
            offer: RwSignal::new(None),
            silent: RwSignal::new(None),
        }
    }

    /// The song is another version now: what was offered for the one before does not fit it.
    pub fn forget(self) {
        self.offer.set(None);
        self.silent.set(None);
    }

    /// The wish is about more than what is chosen there.
    pub fn is_wide(self, side: Side) -> bool {
        self.wide(side).is_some_and(|wide| wide.get())
    }

    fn wide(self, side: Side) -> Option<RwSignal<bool>> {
        match side {
            Side::Texts => Some(self.whole),
            // The letters look the same in the whole song.
            Side::Look => None,
            Side::Backgrounds => Some(self.new),
            Side::Course => None,
        }
    }
}

#[component]
pub fn Wishes(desk: Desk, act: Callback<Act>) -> impl IntoView {
    let drafts = desk.drafts;
    let has_passages = move || {
        let known = desk.line.known;
        known.with(|known| {
            known
                .as_ref()
                .is_some_and(|known| !known.passages.is_empty())
        })
    };
    let there = desk.part(move |work| {
        let can = match desk.side.get() {
            // What the event holds the song cannot change.
            Side::Look => work.has_a_say(),
            // The background that the song has goes on through all of it.
            Side::Course => !work.backgrounds().is_empty() && has_passages(),
            Side::Texts | Side::Backgrounds => true,
        };
        work.song().ideas && can
    });
    let is_whole = Memo::new(move |_| desk.side.get() == Side::Course);
    let tap = move |(name, words): (&'static str, &'static str)| {
        let ask = move |_| {
            drafts.words.set(words.into());
            act.run(Act::Wish);
        };
        view! { <button type="button" disabled=drafts.asking on:click=ask>{name}</button> }
    };
    let none = desk.part(|work| work.backgrounds().is_empty());
    let about = move || {
        let side = desk.side.get();
        let names = match side {
            Side::Texts => ["táto fráza", "celá skladba"],
            Side::Backgrounds if !none.get() => ["toto pozadie", "nové pozadie"],
            // There is nothing to choose.
            Side::Look | Side::Backgrounds | Side::Course => return None,
        };
        let wide = drafts.wide(side)?;
        let one = move |(is_wide, name)| {
            let is_on = move || (wide.get() == is_wide).to_string();
            view! {
                <button type="button" aria-pressed=is_on on:click=move |_| wide.set(is_wide)>
                    {name}
                </button>
            }
        };
        let chips = [false, true].into_iter().zip(names).map(one);
        Some(view! { <div class="chips">{chips.collect_view()}</div> })
    };
    let ask = move |event: SubmitEvent| {
        event.prevent_default();
        act.run(Act::Wish);
    };
    let nothing = move || drafts.words.with(|words| words.trim().is_empty());
    let state = move || match (drafts.asking.get(), drafts.silent.get()) {
        (true, _) if is_whole.get() => Some("AI pripravuje návrh…".to_string()),
        (true, _) => Some("AI pripravuje tri návrhy…".to_string()),
        (false, trouble) => trouble.as_ref().map(silent),
    };
    // Drafts for something else are nothing to what is chosen now.
    let shown = Memo::new(move |_| {
        let seen = desk.seen();
        let fits = |offer: &&Offer| {
            let is_for =
                |work: &Option<_>| work.as_ref().is_some_and(|work| offer.is_for(work, seen));
            desk.work.with(is_for)
        };
        let fitting = |offer: &Option<Offer>| offer.as_ref().filter(fits).cloned();
        drafts.offer.with(fitting)
    });
    view! {
        <Show when=move || there.get()>
            <form class="wish" data-testid="wish" on:submit=ask>
                <h2>
                    {move || match is_whole.get() {
                        true => "Ako majú pozadia ísť so skladbou?",
                        false => "Ako to má pôsobiť?",
                    }}
                </h2>
                {about}
                <div class="chips" data-testid="feelings">
                    {move || is_whole.get().then(|| tap(HEARD))} {TAPS.map(tap)}
                </div>
                <div class="words">
                    <input
                        type="text"
                        aria-label="Vlastnými slovami"
                        placeholder="alebo vlastnými slovami"
                        maxlength=WORDS
                        prop:value=drafts.words
                        on:input=move |event| drafts.words.set(event_target_value(&event))
                    />
                    <button type="submit" disabled=move || drafts.asking.get() || nothing()>
                        "Navrhnúť"
                    </button>
                </div>
                <p class="remark" role="status" data-testid="wish-state">{state}</p>
                {move || shown.get().map(|offer| view! { <Offered desk=desk offer=offer/> })}
            </form>
        </Show>
    }
}

/// The drafts to choose from, and the way back.
#[component]
fn Offered(desk: Desk, offer: Offer) -> impl IntoView {
    let taken = offer.taken;
    let one = move |idea: Option<usize>, name: String, why: String, more: AnyView| {
        view! {
            <li>
                <button
                    type="button"
                    aria-pressed=(taken == idea).to_string()
                    // The ones that come are made of what is on the page now.
                    disabled=desk.drafts.asking
                    on:click=move |_| desk.take(idea)
                >
                    <strong>{name}</strong>
                    <span>{why}</span>
                    {more}
                </button>
            </li>
        }
    };
    let is_wide = offer.is_wide();
    let ideas = offer.ideas.into_iter().enumerate().map(|(place, idea)| {
        let more = more(desk, &idea, is_wide);
        one(Some(place), idea.name, idea.why, more)
    });
    let before = "Tak, ako to bolo pred návrhmi.".to_string();
    view! {
        <ul class="motions" data-testid="ideas">
            {ideas.collect_view()} {one(None, "Pôvodné".into(), before, ().into_any())}
        </ul>
    }
}

/// What one sees of a draft before it is taken.
fn more(desk: Desk, idea: &Idea, is_wide: bool) -> AnyView {
    match &idea.made {
        Made::Motions(_) => is_wide.then(|| view! { <em>{reach(idea)}</em> }).into_any(),
        Made::Look(own) => {
            let Look {
                colour,
                glow,
                accent,
                font,
                ..
            } = own.look.clone();
            let one = |colour| view! { <i style:background-color=colour></i> };
            view! {
                <em class="colours">{[colour, glow, accent].map(one)} {font}</em>
            }
            .into_any()
        }
        Made::Background(lights) => {
            let names: Vec<&str> = lights.iter().map(|lit| loops::name(&lit.what)).collect();
            let picture = |lit: &Lit| small(desk, lit.what.clone());
            let pictures: Vec<_> = lights.iter().map(picture).collect();
            view! {
                <em class="strip">{pictures}</em>
                <em>{names.join(" + ")}</em>
            }
            .into_any()
        }
        Made::Dynamics(dynamics) => view! { <em>{turns(dynamics)}</em> }.into_any(),
    }
}
