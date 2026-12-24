//! The page `/prepare/style`: every song of the event as it looks with the style on the page, and
//! below it one row for each property.

use super::{Act, Head, Saving, troubles};
use crate::prepare::film::Sheet;
use crate::prepare::look::{Shown, Styling};
use crate::prepare::words;
use crate::prepare::words::Trouble;
use leptos::ev::Event;
use leptos::prelude::*;
use ws_api::prepare::{Font, Look, Property};

/// What a font shows of itself: also letters that many fonts do not have.
const SAMPLE: &str = "Radujme sa! ľščťž";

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

    fn change(self, change: impl FnOnce(&mut Look)) {
        self.edit(|styling| styling.change(change));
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
                <div class="looks">
                    <Fonts table=table/>
                    <Colour table=table property=Property::Colour name="Farba písmen"
                        get=|look| look.colour.clone() set=|look, new| look.colour = new/>
                    <Colour table=table property=Property::Glow name="Svetlo okolo písmen"
                        get=|look| look.glow.clone() set=|look, new| look.glow = new/>
                    <Colour table=table property=Property::Accent name="Druhá farba"
                        about="Prefarbia sa do nej písmená pri niektorých pohyboch."
                        get=|look| look.accent.clone() set=|look, new| look.accent = new/>
                    <Colour table=table property=Property::Outline name="Obrys"
                        about="Zapínajú ho niektoré pohyby."
                        get=|look| look.outline.clone() set=|look, new| look.outline = new/>
                    <Shadow table=table/>
                    <Size table=table/>
                    <Capitals table=table/>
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

/// A picture of each song. All of them lie on one sheet.
#[component]
fn Posters(table: Table) -> impl IntoView {
    let shown = table.part(Styling::shown);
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
                ></div>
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
            </section>
        </Show>
    }
}

/// A row: its name, what there is to change, and which songs it reaches.
#[component]
fn Row(
    table: Table,
    property: Property,
    name: &'static str,
    #[prop(optional)] about: &'static str,
    children: Children,
) -> impl IntoView {
    let reach = table.part(move |styling| styling.reach(property));
    let held = table.part(move |styling| styling.is_everywhere(property));
    let turn = move |_| {
        let held = held.get_untracked();
        table.edit(|styling| styling.hold(property, !held));
    };
    let about = (!about.is_empty()).then(|| view! { <p class="remark">{about}</p> });
    view! {
        <section class="look" data-testid=format!("{property:?}").to_lowercase()>
            <h2>{name}</h2>
            {about}
            {children()}
            <div class="reach">
                <p class="remark" data-testid="reach">{move || reach.get()}</p>
                <button
                    data-testid="everywhere"
                    aria-pressed=move || held.get().to_string()
                    on:click=turn
                >
                    "Rovnaké vo všetkých skladbách"
                </button>
            </div>
        </section>
    }
}

/// The fonts, each of them written in its own letters.
#[component]
fn Fonts(table: Table) -> impl IntoView {
    let fonts = table.part(|styling| styling.told().fonts.clone());
    let chosen = table.part(|styling| (styling.look().font.clone(), styling.look().weight));
    // A font counts for every weight, so that the browser does not make it fatter by itself.
    let faces = move || {
        let mut files = fonts.with(|fonts| {
            let files = fonts.iter().map(|font| font.file.clone());
            files.collect::<Vec<_>>()
        });
        files.dedup();
        let faces = files.iter().map(|file| {
            format!(
                "@font-face {{ font-family: \"song-{file}\"; font-weight: 1 1000; \
                 src: url(\"/api/prepare/fonts/{file}\"); }}\n"
            )
        });
        faces.collect::<String>()
    };
    let one = move |font: Font| {
        let Font {
            family,
            weight,
            file,
            missing,
        } = font;
        let letters = format!("font-family: \"song-{file}\", sans-serif; font-weight: {weight}");
        let its = (family.clone(), weight);
        let is_on = move || chosen.with(|chosen| *chosen == its);
        let take = {
            let family = family.clone();
            move |_| {
                let family = family.clone();
                table.change(|look| (look.font, look.weight) = (family, weight));
            }
        };
        let kind = words::weight(weight).map(|kind| format!(" · {kind}"));
        let lack = (!missing.is_empty()).then(|| {
            view! { <span class="lack">{format!("nevie napísať: {}", words::spaced(&missing))}</span> }
        });
        view! {
            <button class="font" aria-pressed=move || is_on().to_string() on:click=take>
                <span class="sample" style=letters>{SAMPLE}</span>
                <strong>{family}{kind}</strong>
                {lack}
            </button>
        }
    };
    let all = move || fonts.get().into_iter().map(one).collect_view();
    view! {
        <Row table=table property=Property::Font name="Písmo">
            <style>{faces}</style>
            <div class="fonts" data-testid="fonts">{all}</div>
        </Row>
    }
}

#[component]
fn Colour(
    table: Table,
    property: Property,
    name: &'static str,
    #[prop(optional)] about: &'static str,
    get: fn(&Look) -> String,
    set: fn(&mut Look, String),
) -> impl IntoView {
    view! {
        <Row table=table property=property name=name about=about>
            <Swatch table=table name=name get=get set=set/>
        </Row>
    }
}

#[component]
fn Swatch(
    table: Table,
    name: &'static str,
    get: fn(&Look) -> String,
    set: fn(&mut Look, String),
) -> impl IntoView {
    let value = table.part(move |styling| get(styling.look()));
    let write = move |event: Event| {
        let new = event_target_value(&event);
        table.change(|look| set(look, new));
    };
    view! {
        <input
            type="color"
            aria-label=name
            prop:value=move || value.get()
            on:input=write
        />
    }
}

/// A value from nothing to a lot, told in percent.
#[component]
fn Slider(
    table: Table,
    name: &'static str,
    range: [f32; 2],
    get: fn(&Look) -> f32,
    set: fn(&mut Look, f32),
) -> impl IntoView {
    let value = table.part(move |styling| get(styling.look()));
    let write = move |event: Event| {
        if let Ok(new) = event_target_value(&event).parse() {
            table.change(|look| set(look, new));
        }
    };
    view! {
        <label class="strength">
            {name}
            <input
                type="range"
                min=move || value.get().min(range[0])
                max=move || value.get().max(range[1])
                step="0.05"
                prop:value=move || value.get().to_string()
                on:input=write
            />
            <output>{move || format!("{:.0} %", value.get() * 100.0)}</output>
        </label>
    }
}

#[component]
fn Shadow(table: Table) -> impl IntoView {
    view! {
        <Row table=table property=Property::Shadow name="Tieň">
            <Slider table=table name="Sila" range=[0.0, 1.0]
                get=|look| look.shadow set=|look, new| look.shadow = new/>
            <Swatch table=table name="Farba tieňa"
                get=|look| look.shadow_colour.clone() set=|look, new| look.shadow_colour = new/>
        </Row>
    }
}

#[component]
fn Size(table: Table) -> impl IntoView {
    view! {
        <Row
            table=table
            property=Property::Size
            name="Veľkosť"
            about="Dlhý text sa zmenší sám, aby sa zmestil."
        >
            <Slider table=table name="Veľkosť" range=[0.5, 1.5]
                get=|look| look.size set=|look, new| look.size = new/>
        </Row>
    }
}

#[component]
fn Capitals(table: Table) -> impl IntoView {
    let now = table.part(|styling| styling.look().capitals);
    let one = move |capitals: bool, name| {
        view! {
            <button
                aria-pressed=move || (now.get() == capitals).to_string()
                on:click=move |_| table.change(|look| look.capitals = capitals)
            >
                {name}
            </button>
        }
    };
    view! {
        <Row table=table property=Property::Capitals name="Veľké písmená">
            <div class="chips">{one(true, "VŠETKO VEĽKÝMI")} {one(false, "Ako je napísané")}</div>
        </Row>
    }
}
