//! Drafts of what is behind the texts. The AI chooses from the drawings and the loops by their
//! names, their colours and their pace.

use super::super::backgrounds;
use super::{Page, Told, a, list, object, one_of, read, step};
use crate::change::style;
use crate::prepare::Refused;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use ws_api::prepare::ideas::Made;
use ws_api::prepare::{Background, Draft, Lit, Look, LoopFile, Over, Pace, Shade, What, short};
use ws_model::Drawing;

const RULES: &str = include_str!("behind.md");
/// So many lights a draft has at most. More of them are only noise behind a text.
const LIGHTS: usize = 3;

/// What a background can be made of, by the name that the AI is told, in small letters.
type Lights = BTreeMap<String, (What, LoopFile)>;

/// The files that can be used. One of them in two sizes is one loop, and the smaller one is enough
/// for the wall.
fn files(page: &Page) -> Lights {
    let mut files = Lights::new();
    let all = page.bench.films().loops().files.into_iter();
    for file in all.filter(|file| file.version.is_some() && file.trouble.is_none()) {
        let name = short(&file.name).to_lowercase();
        let is_smaller = |old: &LoopFile| file.name.contains("1080") && !old.name.contains("1080");
        if files.get(&name).is_none_or(|(_, old)| is_smaller(old)) {
            files.insert(name, (What::File(file.name.clone()), file));
        }
    }
    files
}

fn shade(shade: Option<Shade>) -> &'static str {
    match shade {
        Some(Shade::Red) => "red",
        Some(Shade::Gold) => "gold",
        Some(Shade::Green) => "green",
        Some(Shade::Blue) => "blue",
        Some(Shade::Violet) => "violet",
        Some(Shade::Pink) => "pink",
        Some(Shade::Many) => "many colours",
        Some(Shade::None) => "white or grey",
        None => "unknown colour",
    }
}

fn pace(pace: Option<Pace>) -> &'static str {
    match pace {
        Some(Pace::Subtle) => "subtle",
        Some(Pace::Slow) => "slow",
        Some(Pace::Medium) => "medium",
        Some(Pace::Fast) => "fast",
        Some(Pace::Hyper) => "hyper",
        None => "unknown pace",
    }
}

/// What the AI calls a light.
fn called(what: &What) -> &str {
    match what {
        What::File(file) => short(file),
        What::Live(name) => name,
    }
}

/// A light as the AI writes it.
fn written(lit: &Lit) -> Value {
    let over = match lit.over {
        Over::Add => "add",
        Over::Screen => "screen",
    };
    json!({ "light": called(&lit.what), "over": over, "strength": lit.strength })
}

pub fn told(page: &Page, number: Option<u16>) -> Result<Told, Refused> {
    let has = backgrounds(&page.now);
    if let Some(number) = number.filter(|number| has.iter().all(|one| one.number != *number)) {
        return Err(format!("the song has no background {number}").into());
    }
    let Look {
        colour,
        glow,
        accent,
        ..
    } = style::own(page.theme(), &page.now).look;
    let mut text = format!(
        "Its words: {}\n\nIts letters are {colour}, the light around them is {glow}, and the second colour is {accent}.\n\nDrawings that move with the band, in the colours of the song:\n",
        page.words()
    );
    for drawing in Drawing::ALL {
        let _ = writeln!(text, "- `{}`: {}", drawing.name(), drawing.about());
    }
    let mut kinds: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for (_, file) in files(page).into_values() {
        let names = kinds.entry((file.shade, file.pace)).or_default();
        names.push(short(&file.name).into());
    }
    if !kinds.is_empty() {
        text += "\nLoops by the colour of most of their light and by their pace:\n";
    }
    for ((of, with), names) in kinds {
        let (of, with) = (shade(of), pace(with));
        let _ = writeln!(text, "- {of}, {with}: {}", names.join("; "));
    }
    if !has.is_empty() {
        text += "\nThe backgrounds of the song now:\n";
    }
    for Background { number, loops } in &has {
        let loops: Vec<Value> = loops.iter().map(written).collect();
        let _ = writeln!(text, "- {number}: {}", Value::from(loops));
    }
    let light = object([
        ("light", a("string")),
        ("over", one_of(&["add", "screen"])),
        ("strength", a("number")),
    ]);
    Ok(Told {
        rules: RULES.into(),
        text,
        about: match number {
            Some(number) => format!("the background {number}"),
            None => "a new background".into(),
        },
        parts: vec![("lights", list(light))],
    })
}

#[derive(Deserialize)]
struct Written {
    lights: Vec<Wanted>,
}

#[derive(Deserialize)]
struct Wanted {
    light: String,
    over: Over,
    strength: f64,
}

pub fn made(page: &Page, number: Option<u16>, parts: Value) -> Result<Option<Made>, Refused> {
    let Written { lights } = read(parts)?;
    let files = files(page);
    let mut loops: Vec<Lit> = Vec::new();
    for wanted in lights {
        let name = wanted.light.trim().to_lowercase();
        let what = match Drawing::named(&name) {
            Some(drawing) => What::Live(drawing.name().into()),
            None => match files.get(&name) {
                Some((what, _)) => what.clone(),
                None => continue,
            },
        };
        if loops.len() < LIGHTS && loops.iter().all(|one| one.what != what) {
            loops.push(Lit {
                what,
                // There is nothing under the first one.
                over: if loops.is_empty() {
                    Over::Add
                } else {
                    wanted.over
                },
                strength: step(wanted.strength, [0.05, 1.0], 20.0) as f32,
            });
        }
    }
    let mut all = backgrounds(&page.now);
    let is_free = |number: &u16| all.iter().all(|one| one.number != *number);
    let number = number.or_else(|| (1..).find(is_free)).unwrap_or(u16::MAX);
    let before = all.iter().position(|one| one.number == number);
    if loops.is_empty() || before.is_some_and(|place| all[place].loops == loops) {
        return Ok(None);
    }
    let new = Background {
        number,
        loops: loops.clone(),
    };
    match before {
        Some(place) => all[place] = new,
        None => all.push(new),
    }
    page.check(&Draft {
        backgrounds: Some(all),
        ..page.draft.clone()
    })?;
    Ok(Some(Made::Background(loops)))
}
