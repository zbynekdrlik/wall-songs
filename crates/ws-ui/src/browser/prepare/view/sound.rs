//! The real sound of a phrase: at which place of the song it is, the way to the other places, and
//! the button for the sound.

use super::Desk;
use crate::prepare::takes::{Key, Real, beside, lack, place, shown, taken};
use leptos::html::Audio;
use leptos::prelude::*;
use ws_api::prepare::Question;
use ws_api::prepare::takes::{Lack, Taken, Takes};

/// What the page knows of the sound.
#[derive(Clone, Copy)]
pub struct Sound {
    /// Where the phrases are in a recording; `None` until the service has told it.
    pub takes: RwSignal<Option<Takes>>,
    /// The place that somebody has chosen, by its moment.
    pub chosen: RwSignal<Option<u64>>,
    /// The film on the page has the real sound of a place, and this one it is.
    pub real: RwSignal<Option<Real>>,
    /// Why the film does not have the sound of the place it was asked for.
    pub lack: RwSignal<Option<Lack>>,
    /// Somebody wants to hear it.
    pub on: RwSignal<bool>,
    /// It did not come.
    pub failed: RwSignal<bool>,
    /// Counts the questions for the places, so that an older answer is not taken for the newest.
    pub asked: StoredValue<u32>,
    /// What the player has.
    pub loaded: RwSignal<Option<Key>>,
    pub player: NodeRef<Audio>,
}

impl Sound {
    pub fn new() -> Sound {
        Sound {
            takes: RwSignal::new(None),
            chosen: RwSignal::new(None),
            real: RwSignal::new(None),
            lack: RwSignal::new(None),
            on: RwSignal::new(false),
            failed: RwSignal::new(false),
            asked: StoredValue::new(0),
            loaded: RwSignal::new(None),
            player: NodeRef::new(),
        }
    }

    /// The place for the film of a phrase.
    pub fn take(self, question: &Question) -> Option<u64> {
        let chosen = self.chosen.get();
        self.takes.with(|takes| {
            let taken = taken(takes.as_ref()?, question)?;
            Some(taken.places[shown(taken, chosen)?].at)
        })
    }

    /// The player has the sound of the film on the page, and somebody wants to hear it: then the
    /// film goes by the player.
    pub fn leads(self) -> bool {
        let real = self.real.with(|real| real.as_ref().map(Real::key));
        self.on.get() && real.is_some() && real == self.loaded.get()
    }

    /// How much faster than the file of the song the film goes.
    pub fn faster(self) -> f64 {
        self.real
            .with(|real| real.as_ref().map_or(1.0, |real| real.take.faster))
    }

    /// The film that was there does not count any more.
    pub fn forget(self) {
        self.real.set(None);
        self.lack.set(None);
        self.failed.set(false);
    }
}

/// The player. The page always has it: the parts around the film come and go.
#[component]
pub fn Player(sound: Sound) -> impl IntoView {
    view! { <audio node_ref=sound.player data-testid="player"></audio> }
}

/// Under the film.
#[component]
pub fn Places(desk: Desk) -> impl IntoView {
    let sound = desk.sound;
    let phrase = desk.phrase();
    let its = Memo::new(move |_| -> Option<Taken> {
        let question = phrase.with(|phrase| Question {
            track: phrase.track,
            number: phrase.number,
            ..Question::default()
        });
        sound
            .takes
            .with(|takes| taken(takes.as_ref()?, &question).cloned())
    });
    let number = Memo::new(move |_| its.with(|its| shown(its.as_ref()?, sound.chosen.get())));
    let text = move || its.with(|its| place(its.as_ref()?, number.get()?));
    let next = move |later| its.with(|its| beside(its.as_ref()?, number.get()?, later));
    let several = move || its.with(|its| its.as_ref().is_some_and(|its| its.places.len() > 1));
    let there = Memo::new(move |_| number.get().is_some());
    let step = move |later, name: &'static str, sign: &'static str, id: &'static str| {
        view! {
            <button
                data-testid=id
                aria-label=name
                disabled=move || next(later).is_none()
                on:click=move |_| {
                    let next = untrack(|| next(later));
                    // The film that is there still has the sound of the other place.
                    sound.forget();
                    sound.chosen.set(next);
                }
            >
                {sign}
            </button>
        }
    };
    let turn = move |_| {
        // Some browsers play only what was touched by the tap itself, and the sound comes later.
        if let (Some(player), None) = (sound.player.get_untracked(), sound.loaded.get_untracked()) {
            player.load();
        }
        sound.failed.set(false);
        let on = !sound.on.get_untracked();
        sound.on.set(on);
        if on {
            desk.playing.set(true);
        }
    };
    let name = move || match (sound.on.get(), sound.leads()) {
        (true, true) => "Vypnúť zvuk",
        (true, false) if sound.lack.with(Option::is_none) => "Zvuk sa načítava…",
        _ => "Pustiť zvuk",
    };
    let lacks = move || {
        if sound.failed.get() {
            return Some("Zvuk sa nepodarilo načítať, skús to ešte raz.");
        }
        let known = its.with(|its| its.as_ref().and_then(|its| its.lack));
        sound.lack.get().or(known).map(lack)
    };
    let passage = move || {
        let take = its.with(|its| its.as_ref()?.places.get(number.get()?).copied());
        take.is_some_and(|take| take.passage) && sound.lack.with(Option::is_none)
    };
    view! {
        <Show when=move || there.get()>
            <div class="places" data-testid="places">
                <Show when=several>{step(false, "Predošlé miesto", "‹", "earlier")}</Show>
                <output data-testid="place">{text}</output>
                <Show when=several>{step(true, "Ďalšie miesto", "›", "later")}</Show>
                <button
                    class="sound"
                    data-testid="sound"
                    aria-pressed=move || sound.on.get().to_string()
                    disabled=move || sound.real.with(Option::is_none)
                    on:click=turn
                >
                    {name}
                </button>
            </div>
        </Show>
        {move || {
            lacks().map(|why| view! { <p class="remark" data-testid="no-sound">{why}</p> })
        }}
        <Show when=passage>
            <p class="remark" data-testid="passage">
                "Toto miesto má v piesni vlastné pohyby, preto sa tu text hýbe inak ako na časovej osi."
            </p>
        </Show>
    }
}
