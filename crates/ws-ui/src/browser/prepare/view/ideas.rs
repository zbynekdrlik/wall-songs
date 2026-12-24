//! Beside the film: how a phrase or the whole song should feel, and the drafts of an AI for it.

use super::{Act, Desk};
use crate::prepare::ideas::{Offer, TAPS, reach, silent};
use crate::prepare::words::Trouble;
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use ws_api::prepare::Track;
use ws_api::prepare::ideas::WORDS;

/// What the page knows of the drafts.
#[derive(Clone, Copy)]
pub struct Drafts {
    /// How it should feel, in the words of the person.
    pub words: RwSignal<String>,
    /// The wish is about the whole song and not only about the chosen phrase.
    pub whole: RwSignal<bool>,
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
}

#[component]
pub fn Wishes(desk: Desk, act: Callback<Act>) -> impl IntoView {
    let drafts = desk.drafts;
    let phrase = desk.phrase();
    let there = desk.part(|work| work.song().ideas);
    let tap = move |(name, words): (&'static str, &'static str)| {
        let ask = move |_| {
            drafts.words.set(words.into());
            act.run(Act::Wish);
        };
        view! { <button type="button" disabled=drafts.asking on:click=ask>{name}</button> }
    };
    let about = move |whole: bool, name: &'static str| {
        let is_on = move || (drafts.whole.get() == whole).to_string();
        view! {
            <button type="button" aria-pressed=is_on on:click=move |_| drafts.whole.set(whole)>
                {name}
            </button>
        }
    };
    let ask = move |event: SubmitEvent| {
        event.prevent_default();
        act.run(Act::Wish);
    };
    let nothing = move || drafts.words.with(|words| words.trim().is_empty());
    let state = move || match (drafts.asking.get(), drafts.silent.get()) {
        (true, _) => Some("AI pripravuje tri návrhy…".to_string()),
        (false, trouble) => trouble.as_ref().map(silent),
    };
    // Drafts for one phrase are nothing to another one.
    let shown = Memo::new(move |_| {
        let seen = phrase.with(|phrase| (phrase.track, phrase.number));
        let fits = |about: Option<(Track, u16)>| about.is_none_or(|about| about == seen);
        drafts.offer.get().filter(|offer| fits(offer.about))
    });
    view! {
        <Show when=move || there.get()>
            <form class="wish" data-testid="wish" on:submit=ask>
                <h2>"Ako to má pôsobiť?"</h2>
                <div class="chips">
                    {about(false, "táto fráza")} {about(true, "celá skladba")}
                </div>
                <div class="chips" data-testid="feelings">{TAPS.map(tap)}</div>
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
    let one = move |idea: Option<usize>, name: String, why: String, reach: Option<String>| {
        view! {
            <li>
                <button
                    type="button"
                    aria-pressed=(taken == idea).to_string()
                    on:click=move |_| desk.take(idea)
                >
                    <strong>{name}</strong>
                    <span>{why}</span>
                    <em>{reach}</em>
                </button>
            </li>
        }
    };
    let whole = offer.about.is_none();
    let ideas = offer.ideas.into_iter().enumerate().map(|(place, idea)| {
        let reach = whole.then(|| reach(&idea));
        one(Some(place), idea.name, idea.why, reach)
    });
    let before = "Tak, ako to bolo pred návrhmi.".to_string();
    view! {
        <ul class="motions" data-testid="ideas">
            {ideas.collect_view()} {one(None, "Pôvodné".into(), before, None)}
        </ul>
    }
}
