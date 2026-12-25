//! The page `/prepare/style`: every song of the event as it looks with the style on the page, and
//! below it one row for each property.

use super::rows::{Looks, Rows};
use super::{Act, Head, LedWall, Saving, troubles};
use crate::prepare::film::Sheet;
use crate::prepare::look::{Shown, Styling, measured};
use crate::prepare::words;
use crate::prepare::words::Trouble;
use leptos::ev::Event;
use leptos::prelude::*;
use ws_api::prepare::{POSTERS, Wall};

/// Everything that the page shows and the browser keeps up to date.
#[derive(Clone, Copy)]
pub struct Table {
    pub styling: RwSignal<Option<Styling>>,
    pub trouble: RwSignal<Option<Trouble>>,
    /// It is being saved or opened: nothing can be changed or looked at.
    pub busy: RwSignal<bool>,
    /// Newer pictures are being drawn.
    pub waiting: RwSignal<bool>,
    /// The sheet with the pictures, and its address in the browser.
    pub sheet: RwSignal<Option<(Sheet, String)>>,
}

impl Table {
    pub fn new() -> Table {
        Table {
            styling: RwSignal::new(None),
            trouble: RwSignal::new(None),
            busy: RwSignal::new(true),
            waiting: RwSignal::new(false),
            sheet: RwSignal::new(None),
        }
    }

    fn part<T>(self, get: impl Fn(&Styling) -> T + Send + Sync + 'static) -> Memo<T>
    where
        T: Default + PartialEq + Send + Sync + 'static,
    {
        Memo::new(move |_| {
            self.styling
                .with(|styling| styling.as_ref().map(&get).unwrap_or_default())
        })
    }

    fn edit(self, change: impl FnOnce(&mut Styling)) {
        self.styling.update(|styling| {
            if let Some(styling) = styling {
                change(styling);
            }
        });
    }

    /// The rows show the style, and a property can be held in all songs.
    fn rows(self) -> Rows {
        let styled = move |get: &dyn Fn(&Styling) -> bool| {
            self.styling
                .with(|styling| styling.as_ref().is_some_and(get))
        };
        Rows {
            look: self.part(|styling| styling.look().clone()),
            fonts: self.part(|styling| styling.told().fonts.clone()),
            change: Callback::new(move |look| self.edit(|styling| styling.dress(look))),
            is_on: Callback::new(move |property| {
                styled(&|styling| styling.is_everywhere(property))
            }),
            turn: Callback::new(move |(property, on)| {
                self.edit(|styling| styling.hold(property, on));
            }),
            turns: "Rovnaké vo všetkých skladbách",
            is_held: Callback::new(|_| false),
            reach: Callback::new(move |property| {
                let reach = |styling: &Styling| styling.reach(property);
                self.styling
                    .with(|styling| styling.as_ref().map(reach).unwrap_or_default())
            }),
        }
    }
}

#[component]
pub fn StylePage(table: Table, act: Callback<Act>, leave: Callback<(), bool>) -> impl IntoView {
    let is_open = Memo::new(move |_| table.styling.with(Option::is_some));
    let opening = move || !is_open.get() && table.trouble.with(Option::is_none);
    let text = move || {
        let busy = table.busy.get();
        table.styling.with(|styling| {
            let styling = styling.as_ref()?;
            Some(words::state(busy, styling.unsaved(), styling.is_before()))
        })
    };
    view! {
        <Head title="Štýl akcie" link=("/prepare", "všetky skladby") leave=leave/>
        {troubles(table.trouble, words::of_style, act)}
        <Show when=opening><p class="remark">"Štýl sa otvára…"</p></Show>
        <Show when=move || is_open.get()>
            <main class="desk styling" prop:inert=move || table.busy.get()>
                <Posters table=table/>
                <div>
                    <Looks rows=table.rows()/>
                    <Size table=table/>
                </div>
            </main>
            <Saving
                text=Signal::derive(text)
                unsaved=table.part(Styling::unsaved)
                whole=Signal::stored(true)
                before=table.part(|styling| styling.told().has_before)
                busy=table.busy
                act=act
            />
        </Show>
    }
}

/// The size of the LED wall, in the points of the wall.
#[component]
fn Size(table: Table) -> impl IntoView {
    let saved = table.part(Styling::wall);
    // As it is typed; one that has no room for a text stays here and is told.
    let typed = RwSignal::new(saved.get_untracked());
    Effect::new(move |_| typed.set(saved.get()));
    let side = move |name: &'static str, id: &'static str, get: fn(&mut Wall) -> &mut u32| {
        let write = move |event: Event| {
            let mut wall = typed.get_untracked();
            *get(&mut wall) = event_target_value(&event).parse().unwrap_or(0);
            typed.set(wall);
            table.edit(|styling| styling.measure(wall));
        };
        view! {
            <label>
                {name}
                <input
                    type="number"
                    min="1"
                    max="100000"
                    inputmode="numeric"
                    data-testid=id
                    prop:value=move || (*get(&mut typed.get())).to_string()
                    on:input=write
                />
            </label>
        }
    };
    view! {
        <section class="look" data-testid="wall">
            <h2>"LED stena"</h2>
            <p class="remark">"Rozmer steny v jej bodoch. Platí pre všetky skladby."</p>
            <div class="size">
                {side("Šírka", "wall-width", |wall| &mut wall.width)}
                {side("Výška", "wall-height", |wall| &mut wall.height)}
            </div>
            <p class="remark" data-testid="wall-shown">{move || measured(typed.get())}</p>
        </section>
    }
}

/// A picture of each song. All of them lie on one sheet.
#[component]
fn Posters(table: Table) -> impl IntoView {
    let shown = table.part(Styling::shown);
    let is_cut = table.part(Styling::is_cut);
    let wall = table.part(Styling::wall);
    let one = move |place: usize, shown: Shown| {
        let sheet = move || table.sheet.get().map(|(sheet, _)| sheet);
        let name = format!("{:03} {}", shown.number, shown.title);
        let own = shown.own.then_some(" · vlastný vzhľad");
        view! {
            <figure>
                <div
                    class="poster"
                    role="img"
                    aria-label=name.clone()
                    data-testid="poster"
                    class:old=move || table.waiting.get()
                    style:aspect-ratio=move || sheet().map(|s| format!("{} / {}", s.width, s.height))
                    style:background-image=move || {
                        table.sheet.get().map(|(_, address)| format!("url({address})"))
                    }
                    style:background-size=move || {
                        let [columns, rows] = sheet()?.shape();
                        Some(format!("{}% {}%", columns * 100, rows * 100))
                    }
                    style:background-position=move || {
                        let [left, top] = sheet()?.part(place);
                        Some(format!("{left}% {top}%"))
                    }
                >
                    <LedWall wall=wall/>
                </div>
                <figcaption>{name}{own}</figcaption>
            </figure>
        }
    };
    let all = move || {
        let shown = shown.get().into_iter().enumerate();
        shown.map(|(place, shown)| one(place, shown)).collect_view()
    };
    let state = move || match (table.waiting.get(), table.sheet.with(Option::is_none)) {
        (true, _) => "Kreslí sa…",
        (false, true) => "Obraz tu zatiaľ nie je.",
        (false, false) => "Takto budú skladby vyzerať na stene.",
    };
    view! {
        <Show
            when=move || shown.with(|shown| !shown.is_empty())
            fallback=|| view! { <p class="remark">"Zatiaľ tu nie je žiadna skladba s textom."</p> }
        >
            <section class="posters">
                <div class="wall" data-testid="posters">{all}</div>
                <p class="remark" data-testid="posters-state">{state}</p>
                <Show when=move || is_cut.get()>
                    <p class="remark">{format!("Ukazuje sa prvých {POSTERS} obrázkov.")}</p>
                </Show>
            </section>
        </Show>
    }
}
