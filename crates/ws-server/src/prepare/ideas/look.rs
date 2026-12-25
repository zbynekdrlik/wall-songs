//! Drafts of the look of the letters. What the event holds in all songs is not asked for.

use super::super::looks;
use super::{Page, Told, a, one_of, read, step};
use crate::change::style;
use crate::prepare::Refused;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use ws_api::prepare::ideas::Made;
use ws_api::prepare::{Draft, Font, Look, OwnLook, Property};
use ws_model::Colour;

const RULES: &str = include_str!("look.md");
/// The slider of the page goes so far.
const SIZE: [f64; 2] = [0.5, 1.5];

/// A look as the AI writes it. What it does not say stays.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Wanted {
    font: Option<String>,
    size: Option<f64>,
    capitals: Option<bool>,
    colour: Option<String>,
    glow: Option<String>,
    accent: Option<String>,
    outline: Option<String>,
    shadow: Option<f64>,
    shadow_colour: Option<String>,
}

/// The look of the song on the wall, and that of the event with what it holds.
fn looks_of(page: &Page) -> (OwnLook, Look, BTreeSet<Property>) {
    let own = style::own(page.theme(), &page.now);
    let event = style::told(page.theme());
    (own, event.look, event.everywhere)
}

/// The fonts that can write the song, and the one that it has whatever it can write.
fn fonts(page: &Page, look: &Look) -> Vec<Font> {
    let song = std::slice::from_ref(&page.now);
    let mut fonts = looks::fonts(&page.library, song);
    fonts.retain(|font| font.missing.is_empty() || is_of(font, look));
    fonts
}

fn is_of(font: &Font, look: &Look) -> bool {
    font.family == look.font && font.weight == look.weight
}

fn called(family: &str, weight: f32) -> String {
    format!("{family} {weight}")
}

/// What the AI has to say about each property.
fn parts(property: Property, fonts: &[Font]) -> Vec<(&'static str, Value)> {
    let names = fonts.iter().map(|font| called(&font.family, font.weight));
    let names: Vec<String> = names.collect();
    match property {
        Property::Font if names.is_empty() => vec![],
        Property::Font => vec![("font", one_of(&names))],
        Property::Size => vec![("size", a("number"))],
        Property::Capitals => vec![("capitals", a("boolean"))],
        Property::Colour => vec![("colour", a("string"))],
        Property::Glow => vec![("glow", a("string"))],
        Property::Accent => vec![("accent", a("string"))],
        Property::Outline => vec![("outline", a("string"))],
        Property::Shadow => vec![("shadow", a("number")), ("shadow_colour", a("string"))],
    }
}

/// The same parts of a look as it is.
fn written(look: &Look, parts: &[(&'static str, Value)]) -> Value {
    let value = |name: &str| match name {
        "font" => json!(called(&look.font, look.weight)),
        "size" => json!(look.size),
        "capitals" => json!(look.capitals),
        "colour" => json!(look.colour),
        "glow" => json!(look.glow),
        "accent" => json!(look.accent),
        "outline" => json!(look.outline),
        "shadow" => json!(look.shadow),
        _ => json!(look.shadow_colour),
    };
    let all = parts.iter();
    let all: Map<String, Value> = all
        .map(|(name, _)| ((*name).to_string(), value(name)))
        .collect();
    Value::from(all)
}

pub fn told(page: &Page) -> Result<Told, Refused> {
    let (own, event, held) = looks_of(page);
    let fonts = fonts(page, &own.look);
    let free = Property::ALL.into_iter().filter(|one| !held.contains(one));
    let parts: Vec<_> = free.flat_map(|one| parts(one, &fonts)).collect();
    if parts.is_empty() {
        let why = "the event holds the whole look of its songs";
        return Err(why.to_string().into());
    }
    let wall = page.theme().wall;
    let mut text = format!(
        "The LED wall has {} x {} points, and every text stands wholly inside of it.\n\
         Its words: {}\n\nThe look of the event: {}\nThe look of the song now: {}\n",
        wall.width,
        wall.height,
        page.words(),
        written(&event, &parts),
        written(&own.look, &parts),
    );
    if !held.is_empty() {
        text += "What is not named there is the same in all songs of the event.\n";
    }
    Ok(Told {
        rules: RULES.into(),
        text,
        about: "the look of the letters in the whole song".into(),
        parts,
    })
}

pub fn made(page: &Page, parts: Value) -> Result<Option<Made>, Refused> {
    let wanted: Wanted = read(parts)?;
    let (own, event, held) = looks_of(page);
    let mut look = own.look.clone();
    let named = fonts(page, &look)
        .into_iter()
        .find(|font| Some(called(&font.family, font.weight)) == wanted.font);
    if let Some(font) = named {
        (look.font, look.weight) = (font.family, font.weight);
    }
    if let Some(size) = wanted.size {
        look.size = step(size, SIZE, 20.0) as f32;
    }
    look.capitals = wanted.capitals.unwrap_or(look.capitals);
    if let Some(shadow) = wanted.shadow {
        look.shadow = step(shadow, [0.0, 1.0], 20.0) as f32;
    }
    for (colour, wanted) in [
        (&mut look.colour, wanted.colour),
        (&mut look.glow, wanted.glow),
        (&mut look.accent, wanted.accent),
        (&mut look.outline, wanted.outline),
        (&mut look.shadow_colour, wanted.shadow_colour),
    ] {
        if let Some(wanted) = wanted {
            // The same colour in capitals is not another one.
            let wanted = Colour::try_from(wanted).map_err(|e| e.to_string())?;
            *colour = wanted.to_string();
        }
    }
    let mut new = own.clone();
    for changed in own.look.differs(&look).difference(&held) {
        new.look.take(&look, *changed);
        // What is as the event has it stays with the event.
        match event.differs(&look).contains(changed) {
            true => new.own.insert(*changed),
            false => new.own.remove(changed),
        };
    }
    if new == own {
        return Ok(None);
    }
    page.check(&Draft {
        look: Some(new.clone()),
        ..page.draft.clone()
    })?;
    Ok(Some(Made::Look(new)))
}
