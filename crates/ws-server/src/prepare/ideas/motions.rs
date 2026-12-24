//! Drafts of the motions of phrases.

use super::super::motion;
use super::{Page, Told, a, list, object, one_of, read, step};
use crate::change;
use crate::prepare::Refused;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write;
use ws_api::prepare::ideas::Made;
use ws_api::prepare::{Change, Draft, Track as Named, Used};
use ws_model::{Feel, Kind, Song, Track};

const RULES: &str = include_str!("motions.md");
/// The table of words and motions is there for everybody who writes a song.
const GUIDE: &str = include_str!("../../../../../docs/songs.md");
const FITS: &str = "| Words | Motions |\n";
/// What a phrase uses at most. More of them hide each other.
const MOTIONS: usize = 6;

/// A phrase of a song, by its track and its number.
pub type Id = (Named, u16);

fn ids(song: &Song) -> impl Iterator<Item = (Id, &ws_model::Phrase)> {
    let main = song.track(Track::Main).iter().map(|one| (Named::Main, one));
    let second = song.track(Track::Second).iter();
    let all = main.chain(second.map(|one| (Named::Second, one)));
    all.map(|(track, phrase)| ((track, phrase.number), phrase))
}

fn name((track, number): Id) -> String {
    format!("{} {number}", change::track(track).name())
}

/// The phrases that a wish is about, in the order of the song.
fn about(song: &Song, wanted: &[Id]) -> Vec<Id> {
    let all = ids(song).map(|(id, _)| id);
    all.filter(|id| wanted.is_empty() || wanted.contains(id))
        .collect()
}

pub fn told(page: &Page, wanted: &[Id]) -> Result<Told, Refused> {
    let (song, theme) = (&page.now, page.theme());
    let phrases: Vec<String> = about(song, wanted).into_iter().map(name).collect();
    if phrases.is_empty() {
        let why = "the song has none of the phrases that the wish is about";
        return Err(why.to_string().into());
    }
    let known = song.library(theme);
    let names: Vec<&str> = known.all().map(|(name, _)| name).collect();

    let mut text = String::from("Motions:\n");
    for (name, one) in known.all() {
        let kind = match known.kind(name) {
            Some(Kind::Comes) => "comes",
            Some(Kind::Lasts) => "lasts",
            Some(Kind::Leaves) => "leaves",
            None => "nothing by itself",
        };
        let feel = match one.feel {
            Some(Feel::Calm) => ", calm",
            Some(Feel::Joyful) => ", joyful",
            Some(Feel::Strong) => ", strong",
            Some(Feel::Hard) => ", hard",
            None => "",
        };
        let _ = writeln!(text, "- `{name}` ({kind}{feel}): {}", one.about);
    }
    text += "\nPhrases with what they have now:\n";
    for (id, phrase) in ids(song) {
        let long = phrase.beats.map(|beats| format!(", {beats} beats"));
        let has: Vec<Value> = motion(song, theme, phrase).iter().map(written).collect();
        let _ = writeln!(
            text,
            "- {}{}: {:?} {}",
            name(id),
            long.unwrap_or_default(),
            phrase.text,
            Value::from(has)
        );
    }
    Ok(Told {
        rules: format!("{RULES}{}", fits()),
        text,
        about: match wanted.is_empty() {
            true => "the whole song".into(),
            false => phrases.join(", "),
        },
        parts: vec![("groups", groups(&phrases, &names))],
    })
}

/// The table of words and motions out of the guide.
fn fits() -> &'static str {
    let table = GUIDE.find(FITS).map_or("", |begin| &GUIDE[begin..]);
    table.split_once("\n\n").map_or(table, |(table, _)| table)
}

/// A motion as the AI writes it.
fn written(used: &Used) -> Value {
    json!({
        "use": used.name,
        "strength": used.strength,
        "speed": used.speed,
        "delay": used.delay,
    })
}

fn groups(phrases: &[String], motions: &[&str]) -> Value {
    let motion = object([
        ("use", one_of(motions)),
        ("strength", a("number")),
        ("speed", a("number")),
        ("delay", a("number")),
    ]);
    list(object([
        ("phrases", list(one_of(phrases))),
        ("motion", list(motion)),
    ]))
}

#[derive(Deserialize)]
struct Written {
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    phrases: Vec<String>,
    motion: Vec<Wanted>,
}

#[derive(Clone, Deserialize)]
pub struct Wanted {
    #[serde(rename = "use")]
    pub name: String,
    pub strength: f64,
    pub speed: f64,
    pub delay: f64,
}

pub fn made(page: &Page, wanted: &[Id], parts: Value) -> Result<Option<Made>, Refused> {
    let Written { groups } = read(parts)?;
    let theme = page.theme();
    let known = page.now.library(theme);
    let about = about(&page.now, wanted);
    let mut changes: Vec<Change> = Vec::new();
    for group in &groups {
        let mut wanted: Vec<&Wanted> = Vec::new();
        for motion in &group.motion {
            let twice = wanted.iter().any(|one| one.name == motion.name);
            if !twice && known.all().any(|(name, _)| name == motion.name) {
                wanted.push(motion);
            }
        }
        wanted.truncate(MOTIONS);
        let named = about.iter();
        for id in named.filter(|id| group.phrases.contains(&name(**id))) {
            let theirs = |song: &Song| {
                let phrase = ids(song).find(|(one, _)| one == id);
                phrase.map(|(_, phrase)| motion(song, theme, phrase))
            };
            let (Some(old), Some(has)) = (theirs(&page.saved), theirs(&page.now)) else {
                continue;
            };
            let new = placed(&old, &wanted);
            let (track, number) = *id;
            let there = changes
                .iter()
                .any(|one| (one.track, one.number) == (track, number));
            if !there && !new.is_empty() && !alike(&new, &has) {
                changes.push(Change {
                    track,
                    number,
                    motion: Some(new),
                    ..Change::default()
                });
            }
        }
    }
    let changes = possible(page, changes)?;
    Ok((!changes.is_empty()).then_some(Made::Motions(changes)))
}

/// The list that is wanted as a change of the one in the file: what is in both stays at its place
/// there, with everything that the page does not know about it, and what is new comes after.
pub fn placed(old: &[Used], wanted: &[&Wanted]) -> Vec<Used> {
    let used = |was: Option<usize>, one: &Wanted| Used {
        was,
        name: one.name.clone(),
        strength: step(one.strength, [0.0, 2.0], 100.0) as f32,
        speed: step(one.speed, [0.1, 10.0], 100.0),
        // The timeline has quarters of a beat, too.
        delay: step(one.delay, [0.0, 32.0], 4.0),
    };
    let mut rest = wanted.to_vec();
    let mut new = Vec::new();
    for one in old {
        if let Some(place) = rest.iter().position(|wanted| wanted.name == one.name) {
            new.push(used(one.was, rest.remove(place)));
        }
    }
    new.extend(rest.into_iter().map(|one| used(None, one)));
    new
}

/// Both look the same, wherever they are written.
pub fn alike(new: &[Used], has: &[Used]) -> bool {
    let hundredths = |one: &Used| {
        let all = [one.strength.into(), one.speed, one.delay];
        all.map(|value: f64| (value * 100.0).round())
    };
    let same =
        |(new, has): (&Used, &Used)| new.name == has.name && hundredths(new) == hundredths(has);
    new.len() == has.len() && new.iter().zip(has).all(same)
}

/// The changes without those that are possible only in the file itself.
fn possible(page: &Page, mut changes: Vec<Change>) -> Result<Vec<Change>, Refused> {
    loop {
        let Err(refused) = page.check(&with(page.draft, &changes)) else {
            return Ok(changes);
        };
        let count = changes.len();
        if let Refused::Change(change::Refused::Elsewhere(track, number)) = refused {
            changes.retain(|one| (one.track, one.number) != (track, number));
        }
        if changes.len() == count {
            return Err(refused);
        }
    }
}

/// What is not saved on the page, with other motions.
fn with(draft: &Draft, changes: &[Change]) -> Draft {
    let mut whole = draft.clone();
    for change in changes {
        let mut there = whole.changes.iter_mut();
        match there.find(|one| (one.track, one.number) == (change.track, change.number)) {
            Some(one) => one.motion.clone_from(&change.motion),
            None => whole.changes.push(change.clone()),
        }
    }
    whole
}
