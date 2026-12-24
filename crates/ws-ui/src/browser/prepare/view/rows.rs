//! How letters look, one row for each property: the style of the event and the look of one song
//! are changed with the same rows.

use crate::prepare::words;
use leptos::ev::Event;
use leptos::prelude::*;
use ws_api::prepare::{Font, Look, Property};

/// What a font shows of itself: also letters that many fonts do not have.
const SAMPLE: &str = "Radujme sa! ľščťž";

/// What the rows show, and where a change of them goes.
#[derive(Clone, Copy)]
pub struct Rows {
    pub look: Memo<Look>,
    pub fonts: Memo<Vec<Font>>,
    pub change: Callback<Look>,
    /// Each row has one thing to turn on beside its value.
    pub is_on: Callback<Property, bool>,
    pub turn: Callback<(Property, bool)>,
    /// What it is called.
    pub turns: &'static str,
    /// Nothing can be changed in this row.
    pub is_held: Callback<Property, bool>,
    /// Where a change is seen.
    pub reach: Callback<Property, String>,
}

impl Rows {
    fn part<T>(self, get: impl Fn(&Look) -> T + Send + Sync + 'static) -> Memo<T>
    where
        T: PartialEq + Send + Sync + 'static,
    {
        Memo::new(move |_| self.look.with(&get))
    }

    fn change(self, change: impl FnOnce(&mut Look)) {
        let mut look = self.look.get_untracked();
        change(&mut look);
        self.change.run(look);
    }
}

#[component]
pub fn Looks(rows: Rows) -> impl IntoView {
    view! {
        <div class="looks">
            <Fonts rows=rows/>
            <Colour rows=rows property=Property::Colour name="Farba písmen"
                get=|look| look.colour.clone() set=|look, new| look.colour = new/>
            <Colour rows=rows property=Property::Glow name="Svetlo okolo písmen"
                get=|look| look.glow.clone() set=|look, new| look.glow = new/>
            <Colour rows=rows property=Property::Accent name="Druhá farba"
                about="Prefarbia sa do nej písmená pri niektorých pohyboch."
                get=|look| look.accent.clone() set=|look, new| look.accent = new/>
            <Colour rows=rows property=Property::Outline name="Obrys"
                about="Zapínajú ho niektoré pohyby."
                get=|look| look.outline.clone() set=|look, new| look.outline = new/>
            <Shadow rows=rows/>
            <Size rows=rows/>
            <Capitals rows=rows/>
        </div>
    }
}

/// A row: its name, what there is to change, and which songs it reaches.
#[component]
fn Row(
    rows: Rows,
    property: Property,
    name: &'static str,
    #[prop(optional)] about: &'static str,
    children: Children,
) -> impl IntoView {
    let reach = Memo::new(move |_| rows.reach.run(property));
    let is_on = Memo::new(move |_| rows.is_on.run(property));
    let is_held = Memo::new(move |_| rows.is_held.run(property));
    let turn = move |_| rows.turn.run((property, !is_on.get_untracked()));
    let about = (!about.is_empty()).then(|| view! { <p class="remark">{about}</p> });
    view! {
        <section class="look" data-testid=format!("{property:?}").to_lowercase()>
            <h2>{name}</h2>
            {about}
            <div prop:inert=move || is_held.get()>{children()}</div>
            <div class="reach">
                <p class="remark" data-testid="reach">{move || reach.get()}</p>
                <button
                    data-testid="turn"
                    disabled=move || is_held.get()
                    aria-pressed=move || is_on.get().to_string()
                    on:click=turn
                >
                    {rows.turns}
                </button>
            </div>
        </section>
    }
}

/// The fonts, each of them written in its own letters.
#[component]
fn Fonts(rows: Rows) -> impl IntoView {
    let fonts = rows.fonts;
    let chosen = rows.part(|look| (look.font.clone(), look.weight));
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
                rows.change(|look| (look.font, look.weight) = (family, weight));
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
        <Row rows=rows property=Property::Font name="Písmo">
            <style>{faces}</style>
            <div class="fonts" data-testid="fonts">{all}</div>
        </Row>
    }
}

#[component]
fn Colour(
    rows: Rows,
    property: Property,
    name: &'static str,
    #[prop(optional)] about: &'static str,
    get: fn(&Look) -> String,
    set: fn(&mut Look, String),
) -> impl IntoView {
    view! {
        <Row rows=rows property=property name=name about=about>
            <Swatch rows=rows name=name get=get set=set/>
        </Row>
    }
}

#[component]
fn Swatch(
    rows: Rows,
    name: &'static str,
    get: fn(&Look) -> String,
    set: fn(&mut Look, String),
) -> impl IntoView {
    let value = rows.part(get);
    let write = move |event: Event| {
        let new = event_target_value(&event);
        rows.change(|look| set(look, new));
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
    rows: Rows,
    name: &'static str,
    range: [f32; 2],
    get: fn(&Look) -> f32,
    set: fn(&mut Look, f32),
) -> impl IntoView {
    let value = rows.part(get);
    let write = move |event: Event| {
        if let Ok(new) = event_target_value(&event).parse() {
            rows.change(|look| set(look, new));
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
fn Shadow(rows: Rows) -> impl IntoView {
    view! {
        <Row rows=rows property=Property::Shadow name="Tieň">
            <Slider rows=rows name="Sila" range=[0.0, 1.0]
                get=|look| look.shadow set=|look, new| look.shadow = new/>
            <Swatch rows=rows name="Farba tieňa"
                get=|look| look.shadow_colour.clone() set=|look, new| look.shadow_colour = new/>
        </Row>
    }
}

#[component]
fn Size(rows: Rows) -> impl IntoView {
    view! {
        <Row
            rows=rows
            property=Property::Size
            name="Veľkosť"
            about="Dlhý text sa zmenší sám, aby sa zmestil."
        >
            <Slider rows=rows name="Veľkosť" range=[0.5, 1.5]
                get=|look| look.size set=|look, new| look.size = new/>
        </Row>
    }
}

#[component]
fn Capitals(rows: Rows) -> impl IntoView {
    let now = rows.part(|look| look.capitals);
    let one = move |capitals: bool, name| {
        view! {
            <button
                aria-pressed=move || (now.get() == capitals).to_string()
                on:click=move |_| rows.change(|look| look.capitals = capitals)
            >
                {name}
            </button>
        }
    };
    view! {
        <Row rows=rows property=Property::Capitals name="Veľké písmená">
            <div class="chips">{one(true, "VŠETKO VEĽKÝMI")} {one(false, "Ako je napísané")}</div>
        </Row>
    }
}
