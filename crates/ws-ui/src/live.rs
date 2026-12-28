//! The page `/live` for the operator, on a tablet beside the desk: what is on the wall, what comes
//! next, and a tap for what the band does not start itself.

pub mod hall;

use crate::lights::TheLights;
use crate::preview::{Preview, TEXT};
use crate::wall::OnTheWall;
use crate::{LOST, state_class};
use hall::{Hall, Senses};
use leptos::html::Ol;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use std::sync::Arc;
use ws_api::{ChosenBy, Health, Line, Live, Place, Show, Source, Status, Tap};
use ws_model::Theme;

/// One part of what is shown; what depends on it changes only when this part does. A list that is
/// made again under a finger would lose the tap.
fn part<T>(live: Signal<Option<Live>>, get: fn(&Live) -> T) -> Memo<T>
where
    T: Default + PartialEq + Send + Sync + 'static,
{
    Memo::new(move |_| live.with(|live| live.as_ref().map(get).unwrap_or_default()))
}

/// `live` is `None` while the service does not answer. `now` runs in seconds and moves the
/// previews.
#[component]
pub fn LivePage(
    #[prop(into)] status: Signal<Option<Status>>,
    #[prop(into)] live: Signal<Option<Live>>,
    /// The picture of the wall and the sound of the hall.
    senses: Senses,
    #[prop(into)] now: Signal<f64>,
    tap: Callback<Tap>,
    /// Whose picture the wall gets.
    show: Callback<Show>,
    /// Whether the songs change the lights.
    follow: Callback<bool>,
) -> impl IntoView {
    let there = Memo::new(move |_| live.with(Option::is_some));
    let off = Memo::new(move |_| status.with(|s| s.as_ref().is_some_and(Status::is_off)));
    // While it is off, a tap would do nothing.
    let works = move || there.get() && !off.get();
    let title = part(live, |live| live.title.clone());
    let song = part(live, |live| live.song.clone());
    let title = move || match (there.get(), title.get()) {
        (false, _) => LOST.to_string(),
        (true, Some(title)) => title,
        (true, None) => "Zatiaľ nehrá žiadna skladba".into(),
    };
    let alone = move || {
        let waits = works() && song.with(Option::is_none);
        waits.then(
            || view! { <p class="remark">"Čaká sa na skladbu z Abletonu alebo z Presentera."</p> },
        )
    };
    // What the other page says in full. Here it matters only when something is wrong.
    let trouble = Memo::new(move |_| {
        status.with(|status| {
            let status = status.as_ref()?;
            let wrong = status.health() != Health::Ok || status.is_off();
            wrong.then(|| (state_class(Some(status)), status.headline()))
        })
    });
    let trouble = move || {
        let (class, headline) = trouble.get()?;
        Some(view! { <p class=class data-testid="trouble"><strong>{headline}</strong></p> })
    };
    let problem = part(live, |live| live.problem.clone());
    let problem = move || {
        problem.get().map(|why| {
            view! {
                <p class="state bad" data-testid="problem">
                    <strong>"Text skladby sa nedá ukázať"</strong>
                    <br/>
                    {why}
                </p>
            }
        })
    };
    let rest = move || {
        works().then(|| {
            view! {
                <Hall status=status live=live senses=senses/>
                <div class="sides">
                    <div class="controls">
                        <OnTheWall status=status show=show/>
                        <TheLights status=status follow=follow/>
                    </div>
                    <div class="leading">
                        <Switches live=live tap=tap/>
                        {problem}
                        <Lines live=live tap=tap/>
                    </div>
                    <Types live=live now=now tap=tap/>
                </div>
            }
        })
    };
    view! {
        <header class="song">
            <h1 data-testid="song">{title}</h1>
            <a href="/">"stav"</a>
        </header>
        {trouble}
        {alone}
        {rest}
    }
}

/// Text off, black, and where the text comes from.
#[component]
fn Switches(live: Signal<Option<Live>>, tap: Callback<Tap>) -> impl IntoView {
    let hidden = part(live, |live| live.hidden);
    let black = part(live, |live| live.black);
    let pressed = |on: bool| if on { "true" } else { "false" };
    let source = part(live, |live| {
        let (song, source) = (live.song.clone()?, live.source?);
        Some((song, source, live.both))
    });
    let source = move || {
        let (song, source, both) = source.get()?;
        if !both {
            let name = match source {
                Source::Notes => "Animovaný text zo skladby",
                Source::Presenter => "Text z Presentera",
            };
            return Some(view! { <p class="remark" data-testid="source">{name}</p> }.into_any());
        }
        let button = |name: &'static str, of: Source| {
            let song = song.clone();
            let choose = move |_| {
                let song = song.clone();
                tap.run(Tap::Source { song, source: of });
            };
            view! {
                <button aria-pressed=pressed(source == of) on:click=choose>{name}</button>
            }
        };
        let buttons = view! {
            <div class="choice" role="group" aria-label="Odkiaľ je text" data-testid="source">
                {button("Animovaný text", Source::Notes)}
                {button("Presenter", Source::Presenter)}
            </div>
        };
        Some(buttons.into_any())
    };
    view! {
        <div class="switches">
            <button
                class="off"
                data-testid="hide"
                aria-pressed=move || pressed(hidden.get())
                on:click=move |_| tap.run(Tap::Hide(!hidden.get_untracked()))
            >
                {move || if hidden.get() { "Text je vypnutý – zapnúť" } else { "Vypnúť text" }}
            </button>
            <button
                class="off"
                data-testid="black"
                aria-pressed=move || pressed(black.get())
                on:click=move |_| tap.run(Tap::Black(!black.get_untracked()))
            >
                {move || if black.get() { "Čierny obraz – zrušiť" } else { "Čierny obraz" }}
            </button>
        </div>
        {source}
    }
}

/// The phrases or slides. A tap puts one on the wall.
#[component]
fn Lines(live: Signal<Option<Live>>, tap: Callback<Tap>) -> impl IntoView {
    let lines = part(live, |live| Some((live.song.clone()?, live.lines.clone())));
    let on = part(live, |live| live.on.clone());
    let next = part(live, |live| live.next);
    let list = NodeRef::<Ol>::new();
    // The list goes with the song: the line before the one that is on stays in sight.
    Effect::new(move |_| {
        lines.track();
        let at = on.with(|on| on.last().copied()).or(next.get());
        let (Some(list), Some(at)) = (list.get(), at) else {
            return;
        };
        let line = list.children().item(at.saturating_sub(1) as u32);
        let line = line.and_then(|line| line.dyn_into::<leptos::web_sys::HtmlElement>().ok());
        if let Some(line) = line {
            list.set_scroll_top(line.offset_top());
        }
    });
    let one = move |song: &str, i: usize, Line { place, text }: Line| {
        let is_on = Memo::new(move |_| on.with(|on| on.contains(&i)));
        let is_next = Memo::new(move |_| next.get() == Some(i));
        let track = match place {
            Place::Second(_) => "line second",
            Place::Main(_) | Place::Slide(_) => "line",
        };
        let text = match text.is_empty() {
            true => "(prázdny slajd)".to_string(),
            false => text,
        };
        let song = song.to_string();
        let start = move |_| {
            let (song, place) = (song.clone(), place.clone());
            tap.run(Tap::Line { song, place });
        };
        let mark = move || match (is_on.get(), is_next.get()) {
            (true, _) => "na stene",
            (_, true) => "ďalší",
            _ => "",
        };
        view! {
            <li>
                <button
                    class=track
                    class:on=is_on
                    class:next=is_next
                    aria-current=move || is_on.get().then_some("true")
                    on:click=start
                >
                    <span class="words">{text}</span>
                    <span class="mark">{mark}</span>
                </button>
            </li>
        }
    };
    let lines = move || {
        let (song, lines) = lines.get()?;
        let lines = lines.into_iter().enumerate();
        Some(lines.map(|(i, line)| one(&song, i, line)).collect_view())
    };
    view! { <ol class="lines" data-testid="lines" node_ref=list>{lines}</ol> }
}

/// The types of animation for the texts of Presenter, for this song or for all.
#[component]
fn Types(live: Signal<Option<Live>>, now: Signal<f64>, tap: Callback<Tap>) -> impl IntoView {
    let types = part(live, |live| (live.types.clone(), live.theme.clone()));
    let kind = part(live, |live| (live.kind.clone(), live.chosen_by));
    // A song with phrases of its own has no type.
    let song = part(live, |live| {
        let presenter = live.source == Some(Source::Presenter);
        live.song.clone().filter(|_| presenter)
    });
    let for_all = RwSignal::new(false);
    let for_all_now = Memo::new(move |_| for_all.get() || song.with(Option::is_none));
    let choose = move |name: Option<String>| {
        let song = song.get_untracked();
        let song = song.filter(|_| !for_all_now.get_untracked());
        tap.run(Tap::Type { song, name });
    };
    let scope = |name: &'static str, all: bool| {
        view! {
            <button
                aria-pressed=move || if for_all_now.get() == all { "true" } else { "false" }
                disabled=move || !all && song.with(Option::is_none)
                on:click=move |_| for_all.set(all)
            >
                {name}
            </button>
        }
    };
    let said = move || {
        kind.with(|(kind, by)| match (by, kind) {
            (ChosenBy::Song, _) => "Zvolené pre túto skladbu.",
            // A choice for all songs is not for one with tuned slides.
            (ChosenBy::All | ChosenBy::Nobody, None) => "Skladba má pripravenú vlastnú animáciu.",
            (ChosenBy::All, Some(_)) => "Zvolené pre všetky skladby.",
            (ChosenBy::Nobody, Some(_)) => "Nič nie je zvolené, platí príprava.",
        })
    };
    // There is something to take back for whom the choice is made now.
    let back = move || match kind.with(|(_, by)| *by) {
        ChosenBy::Song => true,
        ChosenBy::All => for_all_now.get(),
        ChosenBy::Nobody => false,
    };
    let tiles = move || {
        let (names, theme) = types.get();
        let theme = Theme::from_toml(&theme).ok();
        let tile = |name: String| {
            let of = theme.as_ref().and_then(|theme| {
                let kind = theme.type_of(&name)?;
                Preview::new(theme, kind)
            });
            let is_it = {
                let name = name.clone();
                Memo::new(move |_| kind.with(|(kind, _)| kind.as_ref() == Some(&name)))
            };
            let chosen = name.clone();
            view! {
                <button
                    aria-pressed=move || if is_it.get() { "true" } else { "false" }
                    on:click=move |_| choose(Some(chosen.clone()))
                >
                    {of.map(|of| moving(of, now))}
                    <span>{name}</span>
                </button>
            }
        };
        names.into_iter().map(tile).collect_view()
    };
    view! {
        <section class="types" data-testid="types">
            <h2>"Animácia textu z Presentera"</h2>
            <div class="choice" role="group" aria-label="Pre ktoré skladby">
                {scope("Táto skladba", false)}
                {scope("Všetky skladby", true)}
            </div>
            <div class="tiles">{tiles}</div>
            <p class="remark" data-testid="chosen">
                {said}
                <button disabled=move || !back() on:click=move |_| choose(None)>
                    "Zrušiť voľbu"
                </button>
            </p>
        </section>
    }
}

/// The sample text of a type.
fn moving(preview: Preview, now: Signal<f64>) -> impl IntoView {
    let preview = Arc::new(preview);
    let of = preview.clone();
    let whole = move || of.whole(now.get());
    let mut letters = 0;
    let words = TEXT.iter().enumerate().map(|(word, text)| {
        let first = letters;
        letters += text.chars().count();
        let of = preview.clone();
        let style = move || of.word(word, now.get());
        let preview = preview.clone();
        let letters = text.chars().enumerate().map(move |(i, letter)| {
            let preview = preview.clone();
            let style = move || preview.letter(word, first + i, now.get());
            view! { <span style=style>{letter.to_string()}</span> }
        });
        view! { <span class="word" style=style>{letters.collect_view()}</span> }
    });
    let words = words.collect_view();
    view! { <span class="stage" aria-hidden="true"><span class="whole" style=whole>{words}</span></span> }
}
