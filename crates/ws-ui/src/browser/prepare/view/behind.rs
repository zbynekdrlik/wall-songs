//! The other side of the page of a song: what is behind its texts. A person sees the loops and
//! drawings of a background, how strong each of them is, and a gallery to choose another one by
//! looking.

use super::ideas::Wishes;
use super::{Act, Desk, Film};
use crate::prepare::loops::{self, Search};
use crate::prepare::words::{self, Trouble};
use crate::prepare::work::{LOOPS, Work};
use leptos::ev::Event;
use leptos::prelude::*;
use ws_api::prepare::{Lit, LoopFile, Pace, Shade, What, short};
use ws_model::Drawing;

/// So many loops are in the gallery at first, and so many come with each step.
const PAGE: usize = 60;

/// A loop that is larger than this at a hit is no background any more. The song file may have more.
const JOLT: f32 = 0.2;

/// What the gallery is open for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choosing {
    /// Another one in this place.
    Instead(usize),
    /// One more, over the others.
    Over,
    /// The first one of a new background.
    New,
}

#[component]
pub fn Backgrounds(desk: Desk, act: Callback<Act>) -> impl IntoView {
    let there = Memo::new(move |_| desk.lit().with(|loops| !loops.is_empty()));
    let none = desk.part(|work| work.backgrounds().is_empty());
    view! {
        <main class="desk behind" prop:inert=move || desk.busy.get()>
            <div class="side">
                <List desk=desk/>
                <button
                    class="add"
                    data-testid="new-background"
                    on:click=move |_| desk.pick.set(Some(Choosing::New))
                >
                    "+ Pridať pozadie"
                </button>
            </div>
            <div class="work">
                <Show when=move || none.get()>
                    <p class="remark">
                        "Skladba zatiaľ nemá pozadie. Prvé pozadie spustí prvá nota z Abletonu."
                    </p>
                </Show>
                <Show when=move || there.get()>
                    <Film desk=desk/>
                    <Layers desk=desk/>
                </Show>
                // One either chooses or lets the AI choose.
                <Show
                    when=move || desk.pick.get().is_some()
                    fallback=move || view! { <Wishes desk=desk act=act/> }
                >
                    <Gallery desk=desk/>
                </Show>
            </div>
        </main>
    }
}

/// The small picture of a loop or a drawing, or a dark place while there is none.
pub fn small(desk: Desk, what: What) -> impl IntoView {
    let colours = desk.part(Work::colours);
    // Nothing is drawn then.
    let is_off = Memo::new(move |_| desk.trouble.with(|trouble| *trouble == Some(Trouble::Off)));
    let address = Memo::new(move |_| match &what {
        What::File(name) => desk
            .loops
            .with(|loops| loops::picture(loops::find(loops.as_ref()?, name)?)),
        What::Live(name) => {
            (!is_off.get()).then(|| colours.with(|colours| loops::drawn(name, colours)))
        }
    });
    move || match address.get() {
        Some(address) => view! { <img src=address alt="" loading="lazy"/> }.into_any(),
        None => view! { <span class="dark"></span> }.into_any(),
    }
}

/// The backgrounds of the song by their numbers.
#[component]
fn List(desk: Desk) -> impl IntoView {
    let lines = desk.part(|work| {
        let lights = |loops: &[Lit]| loops.iter().map(|lit| lit.what.clone()).collect::<Vec<_>>();
        let lines = work.backgrounds().iter();
        lines
            .map(|one| (one.number, lights(&one.loops)))
            .collect::<Vec<_>>()
    });
    let choose = move |number| {
        desk.number.set(number);
        desk.pick.set(None);
    };
    let one = move |(number, lights): (u16, Vec<What>)| {
        let names: Vec<&str> = lights.iter().map(loops::name).collect();
        let (names, facts) = (names.join(" + "), words::lights(lights.len()));
        let pictures = lights.into_iter().map(|what| small(desk, what));
        let is_on = move || desk.number.get() == number;
        view! {
            <li>
                <button
                    class="line"
                    class:on=is_on
                    aria-pressed=move || is_on().to_string()
                    on:click=move |_| choose(number)
                >
                    <span class="number">{number}</span>
                    <span>
                        <span class="strip">{pictures.collect_view()}</span>
                        <span class="names">{names}</span>
                        <span class="facts">{facts}</span>
                    </span>
                </button>
            </li>
        }
    };
    let lines = move || lines.get().into_iter().map(one).collect_view();
    view! { <ol class="lines phrases" data-testid="backgrounds">{lines}</ol> }
}

/// The lights of the background that is chosen, from the lowest one up.
#[component]
fn Layers(desk: Desk) -> impl IntoView {
    let loops = desk.lit();
    let count = Memo::new(move |_| loops.with(Vec::len));
    // A row stays while something else comes into it, so that a finger can stay on its strength.
    let rows = move || {
        let rows = 0..count.get();
        rows.map(|place| view! { <Layer desk=desk place=place/> })
            .collect_view()
    };
    let is_full = move || count.get() >= LOOPS;
    let drop_it = move |_| {
        let number = desk.number.get_untracked();
        desk.pick.set(None);
        desk.edit(|work| work.drop_background(number));
        desk.settle();
    };
    view! {
        <section class="layers" data-testid="layers">
            <h2>{move || format!("Pozadie {}", desk.number.get())}</h2>
            <ol>{rows}</ol>
            <Hall desk=desk/>
            <div class="switches">
                <button
                    data-testid="loop-over"
                    disabled=is_full
                    on:click=move |_| desk.pick.set(Some(Choosing::Over))
                >
                    "+ Pridať obraz navrch"
                </button>
                <button data-testid="drop-background" on:click=drop_it>
                    "Odobrať celé pozadie"
                </button>
            </div>
        </section>
    }
}

/// The colours of the lights in the hall that begin with this background. Nothing while there are no
/// scenes to choose from and the background names none.
#[component]
fn Hall(desk: Desk) -> impl IntoView {
    let chosen = desk.part(move |work| {
        let background = work.background(desk.number.get())?;
        background.lights.clone()
    });
    let there = Memo::new(move |_| {
        desk.scenes.with(|scenes| !scenes.is_empty()) || chosen.with(Option::is_some)
    });
    let choose = move |scene: Option<String>| {
        let number = desk.number.get_untracked();
        desk.edit(|work| work.colour_the_hall(number, scene));
    };
    let button = move |id: Option<String>, name: String, colours: Option<[String; 2]>| {
        let to = id.clone();
        let is_on = move || chosen.with(|chosen| *chosen == id);
        let swatch = colours.map(|[base, effect]| {
            view! { <i style:background=base style:border-color=effect></i> }
        });
        view! {
            <button aria-pressed=move || is_on().to_string() on:click=move |_| choose(to.clone())>
                {swatch}
                <span>{name}</span>
            </button>
        }
    };
    let buttons = move || {
        let scenes = desk.scenes.get().into_iter().map(|scene| {
            let colours = [scene.base, scene.effect].map(words::colour_of_light);
            button(Some(scene.id), scene.name, Some(colours))
        });
        scenes.collect_view()
    };
    // The lights do not answer now, or somebody took the scene away.
    let lack = move || {
        let chosen = chosen.get()?;
        let scenes = desk.scenes.get();
        if scenes.iter().any(|scene| scene.id == chosen) {
            return None;
        }
        Some(match scenes.is_empty() {
            true => format!("Pozadie má scénu {chosen}. Svetlá teraz neodpovedajú."),
            false => format!("Scénu {chosen} svetlá nemajú, na nich sa nič nezmení."),
        })
    };
    view! {
        <Show when=move || there.get()>
            <div class="hall-lights" data-testid="hall-lights">
                <h3>"Svetlá v sále"</h3>
                <p class="remark">"Farebná scéna sa spustí spolu s týmto pozadím."</p>
                {move || lack().map(|lack| view! { <p class="lack">{lack}</p> })}
                <div class="scenes" role="group" aria-label="Farebná scéna">
                    {buttons}
                    {button(None, "Nemeniť".into(), None)}
                </div>
            </div>
        </Show>
    }
}

#[component]
fn Layer(desk: Desk, place: usize) -> impl IntoView {
    let loops = desk.lit();
    let lit = Memo::new(move |_| loops.with(|loops| loops.get(place).cloned()));
    let what = Memo::new(move |_| lit.get().map(|lit| lit.what).unwrap_or_default());
    let strength = move || lit.get().map_or(1.0, |lit| lit.strength);
    let pulse = move || lit.get().map_or(0.0, |lit| lit.pulse);
    let is_file = Memo::new(move |_| matches!(what.get(), What::File(_)));
    // Nobody knows yet what is in the folders, or the file is not among them.
    let lack = move || {
        let What::File(file) = what.get() else {
            return None;
        };
        desk.loops.with(|loops| {
            let loops = loops.as_ref().filter(|loops| !loops.files.is_empty())?;
            match loops::find(loops, &file) {
                None => Some("Tento súbor v priečinkoch nie je, na stene bude chýbať."),
                Some(file) if file.trouble.is_some() => {
                    Some("Tento súbor sa nedá prehrať, na stene bude chýbať.")
                }
                Some(_) => None,
            }
        })
    };
    let set = move |event: Event| {
        if let Ok(strength) = event_target_value(&event).parse() {
            let number = desk.number.get_untracked();
            desk.edit(|work| work.dim(number, place, strength));
        }
    };
    let jolt = move |event: Event| {
        if let Ok(pulse) = event_target_value(&event).parse() {
            let number = desk.number.get_untracked();
            desk.edit(|work| work.jolt(number, place, pulse));
        }
    };
    let away = move |_| {
        let number = desk.number.get_untracked();
        desk.pick.set(None);
        desk.edit(|work| work.take_down(number, place));
        desk.settle();
    };
    let is_picked = move || desk.pick.get() == Some(Choosing::Instead(place));
    view! {
        <li class="layer" class:on=is_picked>
            {move || small(desk, what.get())}
            <div>
                <strong>{move || loops::name(&what.get()).to_string()}</strong>
                <span class="facts">{if place == 0 { "vespodu" } else { "cez spodné" }}</span>
                {move || lack().map(|lack| view! { <p class="lack">{lack}</p> })}
                <label class="strength">
                    "Sila"
                    <input
                        type="range"
                        data-testid="light"
                        min="0"
                        max="1"
                        step="0.05"
                        prop:value=move || strength().to_string()
                        on:input=set
                    />
                    <output>{move || format!("{:.0} %", strength() * 100.0)}</output>
                </label>
                <Show when=move || is_file.get()>
                    <label class="strength" title="O koľko obraz narastie pri údere veľkého bubna">
                        "Skok"
                        <input
                            type="range"
                            data-testid="jolt"
                            min="0"
                            max=move || pulse().max(JOLT)
                            step="0.01"
                            prop:value=move || pulse().to_string()
                            on:input=jolt
                        />
                        <output>{move || format!("{:.0} %", pulse() * 100.0)}</output>
                    </label>
                </Show>
                <div class="switches">
                    <button
                        data-testid="another-loop"
                        on:click=move |_| desk.pick.set(Some(Choosing::Instead(place)))
                    >
                        "Vymeniť"
                    </button>
                    <button data-testid="loop-away" on:click=away>"Odobrať"</button>
                </div>
            </div>
        </li>
    }
}

/// All drawings and loops to choose from. A tap puts one into the background at once; the gallery
/// stays, so that a person can try one after the other and watch the film.
#[component]
fn Gallery(desk: Desk) -> impl IntoView {
    let search = RwSignal::new(Search::default());
    let shown = RwSignal::new(PAGE);
    let found = Memo::new(move |_| {
        let search = search.get();
        desk.loops.with(|loops| {
            loops
                .as_ref()
                .map(|loops| search.of(loops))
                .unwrap_or_default()
        })
    });
    let change = move |change: &dyn Fn(&mut Search)| {
        search.update(change);
        shown.set(PAGE);
    };
    let title = move || match desk.pick.get() {
        Some(Choosing::New) => "Vyber prvý obraz nového pozadia".to_string(),
        Some(Choosing::Over) => "Vyber obraz navrch".into(),
        Some(Choosing::Instead(place)) => {
            let loops = desk.lit();
            let what = loops.with(|loops| loops.get(place).map(|lit| lit.what.clone()));
            let what = what.unwrap_or_default();
            format!("Vyber obraz namiesto: {}", loops::name(&what))
        }
        None => String::new(),
    };
    let take = Callback::new(move |what: What| {
        let number = desk.number.get_untracked();
        match desk.pick.get_untracked() {
            Some(Choosing::New) => {
                let mut new = None;
                desk.edit(|work| new = Some(work.begin(what)));
                if let Some(new) = new {
                    desk.number.set(new);
                    desk.pick.set(Some(Choosing::Instead(0)));
                }
            }
            Some(Choosing::Over) => {
                let place = desk.lit().with_untracked(Vec::len);
                desk.edit(|work| work.hang(number, None, what));
                // The next tap tries another one in its place.
                desk.pick.set(Some(Choosing::Instead(place)));
            }
            Some(Choosing::Instead(place)) => {
                desk.edit(|work| work.hang(number, Some(place), what));
            }
            None => {}
        }
    });
    let paces = [
        Pace::Subtle,
        Pace::Slow,
        Pace::Medium,
        Pace::Fast,
        Pace::Hyper,
    ];
    let paces = paces.map(|pace| {
        let is_on = move || search.with(|search| search.pace == Some(pace));
        let click = move |_| {
            let to = (!is_on()).then_some(pace);
            change(&move |search| search.pace = to);
        };
        view! {
            <button aria-pressed=move || is_on().to_string() on:click=click>
                {words::pace(pace)}
            </button>
        }
    });
    let shades = [
        Shade::Red,
        Shade::Gold,
        Shade::Green,
        Shade::Blue,
        Shade::Violet,
        Shade::Pink,
        Shade::Many,
        Shade::None,
    ];
    let shades = shades.map(|shade| {
        let is_on = move || search.with(|search| search.shade == Some(shade));
        let click = move |_| {
            let to = (!is_on()).then_some(shade);
            change(&move |search| search.shade = to);
        };
        let kind = format!("shade {shade:?}").to_lowercase();
        view! {
            <button class=kind aria-pressed=move || is_on().to_string() on:click=click>
                {words::shade(shade)}
            </button>
        }
    });
    let state = move || {
        desk.loops.with(|loops| match loops {
            None => "Slučky sa načítavajú…".to_string(),
            Some(loops) if loops.files.is_empty() => {
                let mut said = "Nie sú tu žiadne slučky. Priečinky s nimi stoja v nastavení \
                                wall-songs, a keď je vypnutý, neprezerajú sa."
                    .to_string();
                for error in &loops.errors {
                    said += &format!(" {error}");
                }
                said
            }
            Some(loops) => {
                let count = found.with(Vec::len);
                let mut said = format!("{} z {}", words::loops(count), loops.files.len());
                if loops.unseen > 0 {
                    said += &format!(". Ešte {} čaká na obrázok.", loops.unseen);
                }
                said
            }
        })
    };
    let tiles = move || {
        let tiles = found.get().into_iter().take(shown.get());
        tiles
            .map(|file| view! { <Tile desk=desk file=file take=take/> })
            .collect_view()
    };
    let more = move || found.with(Vec::len).saturating_sub(shown.get());
    view! {
        <section class="gallery" data-testid="gallery">
            <div class="top">
                <h2>{title}</h2>
                <button data-testid="close-gallery" on:click=move |_| desk.pick.set(None)>
                    "Hotovo"
                </button>
            </div>
            <h3>"Kreslené naživo"</h3>
            <p class="remark">
                "Hýbu sa podľa kapely, v tempe a vo farbách skladby. V ukážke hrá vymyslený bubeník."
            </p>
            <div class="wall-of-loops" data-testid="drawings">
                {Drawing::ALL
                    .map(|drawing| view! { <Drawn desk=desk drawing=drawing take=take/> })
                    .collect_view()}
            </div>
            <h3>"Slučky a fotky"</h3>
            <input
                type="search"
                data-testid="search"
                placeholder="Hľadať podľa názvu"
                aria-label="Hľadať podľa názvu"
                on:input=move |event| {
                    let words = event_target_value(&event);
                    change(&move |search| search.words.clone_from(&words));
                }
            />
            <div class="chips" data-testid="paces">{paces.collect_view()}</div>
            <div class="chips" data-testid="shades">{shades.collect_view()}</div>
            <p class="remark" data-testid="found">{state}</p>
            <div class="wall-of-loops">
                {tiles}
                <Show when=move || { more() > 0 }>
                    <button
                        class="more"
                        data-testid="more"
                        on:click=move |_| shown.update(|shown| *shown += PAGE)
                    >
                        {move || format!("Ďalšie ({})", more())}
                    </button>
                </Show>
            </div>
        </section>
    }
}

#[component]
fn Drawn(desk: Desk, drawing: Drawing, take: Callback<What>) -> impl IntoView {
    let what = What::Live(drawing.name().into());
    let is_on = is_on(desk, what.clone());
    let picture = small(desk, what.clone());
    view! {
        <button
            class="tile"
            data-live=drawing.name()
            aria-pressed=move || is_on.get().to_string()
            on:click=move |_| take.run(what.clone())
        >
            {picture}
            <strong>{drawing.label()}</strong>
            <span class="facts">{drawing.about()}</span>
        </button>
    }
}

/// Whether this is what the gallery would replace now.
fn is_on(desk: Desk, this: What) -> Memo<bool> {
    Memo::new(move |_| match desk.pick.get() {
        Some(Choosing::Instead(place)) => desk.lit().with(|loops| {
            loops
                .get(place)
                .is_some_and(|lit| match (&lit.what, &this) {
                    (What::File(one), What::File(this)) => one.eq_ignore_ascii_case(this),
                    (one, this) => one == this,
                })
        }),
        _ => false,
    })
}

#[component]
fn Tile(desk: Desk, file: LoopFile, take: Callback<What>) -> impl IntoView {
    let picture = match loops::picture(&file) {
        Some(address) => view! { <img src=address alt="" loading="lazy"/> }.into_any(),
        None => view! { <span class="dark"></span> }.into_any(),
    };
    let LoopFile {
        name,
        pace,
        trouble,
        ..
    } = file;
    let facts = match (&trouble, pace) {
        (Some(_), _) => "nedá sa prehrať",
        (None, Some(pace)) => words::pace(pace),
        (None, None) => "",
    };
    let is_on = is_on(desk, What::File(name.clone()));
    view! {
        <button
            class="tile"
            data-loop=name.clone()
            title=name.clone()
            disabled=trouble.is_some()
            aria-pressed=move || is_on.get().to_string()
            on:click={
                let name = name.clone();
                move |_| take.run(What::File(name.clone()))
            }
        >
            {picture}
            <strong>{short(&name).to_string()}</strong>
            <span class="facts">{facts}</span>
        </button>
    }
}
