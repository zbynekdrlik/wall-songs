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
    let phrases: Vec<String> = about(&page.now, wanted).into_iter().map(name).collect();
    if phrases.is_empty() {
        let why = "the song has none of the phrases that the wish is about";
        return Err(why.to_string().into());
    }
    let text = format!(
        "{}\nPhrases with what they have now:\n{}",
        library(page),
        with_motions(page)
    );
    Ok(Told {
        rules: format!("{RULES}{}", fits()),
        text,
        about: match wanted.is_empty() {
            true => "the whole song".into(),
            false => phrases.join(", "),
        },
        parts: vec![("groups", groups(&phrases, motion_of(page)))],
    })
}

/// All motions there are, a line for each.
pub fn library(page: &Page) -> String {
    let known = page.now.library(page.theme());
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
    text
}

/// The phrases of the song with their motions, a line for each.
pub fn with_motions(page: &Page) -> String {
    let (song, theme) = (&page.now, page.theme());
    let mut text = String::new();
    for (id, phrase) in ids(song) {
        let long = phrase.beats.map(|beats| format!(", {beats} beats"));
        let sung = if phrase.is_timed() {
            ", words timed"
        } else {
            ""
        };
        let has: Vec<Value> = motion(song, theme, phrase).iter().map(written).collect();
        let _ = writeln!(
            text,
            "- {}{}{sung}: {:?} {}",
            name(id),
            long.unwrap_or_default(),
            phrase.text,
            Value::from(has)
        );
    }
    text
}

/// The table of words and motions out of the guide.
pub fn fits() -> &'static str {
    let table = GUIDE.find(FITS).map_or("", |begin| &GUIDE[begin..]);
    table.split_once("\n\n").map_or(table, |(table, _)| table)
}

/// A motion as the AI writes it.
pub fn written(used: &Used) -> Value {
    let [strength, speed, delay] = seen(used).map(|value| value / 100.0);
    json!({ "use": used.name, "strength": strength, "speed": speed, "delay": delay })
}

/// One motion of an answer.
pub fn motion_of(page: &Page) -> Value {
    let known = page.now.library(page.theme());
    let names: Vec<&str> = known.all().map(|(name, _)| name).collect();
    object([
        ("use", one_of(&names)),
        ("strength", a("number")),
        ("speed", a("number")),
        ("delay", a("number")),
    ])
}

fn groups(phrases: &[String], motion: Value) -> Value {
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

/// Those of them that there are.
pub fn known<'a>(page: &Page, wanted: &'a [Wanted]) -> Vec<&'a Wanted> {
    let known = page.now.library(page.theme());
    let is_known = |motion: &&Wanted| known.all().any(|(name, _)| name == motion.name);
    wanted.iter().filter(is_known).collect()
}

pub fn made(page: &Page, wanted: &[Id], parts: Value) -> Result<Option<Made>, Refused> {
    let Written { groups } = read(parts)?;
    let theme = page.theme();
    let about = about(&page.now, wanted);
    let mut changes: Vec<Change> = Vec::new();
    for group in &groups {
        let wanted = known(page, &group.motion);
        let named = about.iter();
        for id in named.filter(|id| group.phrases.contains(&name(**id))) {
            let theirs = |song: &Song| {
                let phrase = ids(song).find(|(one, _)| one == id);
                phrase.map(|(_, phrase)| motion(song, theme, phrase))
            };
            let (Some(old), Some(has)) = (theirs(&page.saved), theirs(&page.now)) else {
                continue;
            };
            let new = placed(&old, &has, &wanted);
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
/// there, with everything that the page does not know about it, and what is new comes after. What
/// is left as it `has` been stays to the last digit; the AI got it in hundredths.
pub fn placed(old: &[Used], has: &[Used], wanted: &[&Wanted]) -> Vec<Used> {
    let most = MOTIONS.max(has.len());
    let (mut old, mut has) = (old.to_vec(), has.to_vec());
    let mut new: Vec<Used> = Vec::new();
    for one in wanted {
        let there = pick(&mut has, one);
        let is_twice = there.is_none() && new.iter().any(|new| new.name == one.name);
        if is_twice || new.len() == most {
            continue;
        }
        let left = |has: Option<f64>, wanted: f64, other: f64| {
            let is_left = |has: &f64| hundredths(*has) == hundredths(wanted);
            has.filter(is_left).unwrap_or(other)
        };
        let there = there.as_ref();
        let strength = step(one.strength, [0.0, 2.0], 100.0);
        let speed = step(one.speed, [0.1, 10.0], 100.0);
        // The timeline has quarters of a beat, too.
        let delay = step(one.delay, [0.0, 32.0], 4.0);
        new.push(Used {
            was: pick(&mut old, one).and_then(|old| old.was),
            name: one.name.clone(),
            strength: left(there.map(|has| has.strength.into()), one.strength, strength) as f32,
            speed: left(there.map(|has| has.speed), one.speed, speed),
            delay: left(there.map(|has| has.delay), one.delay, delay),
        });
    }
    new.sort_by_key(|one| one.was.unwrap_or(usize::MAX));
    new
}

/// Takes the motion that is wanted out of a list. The same one can be there more than once, as an
/// echo; then the one with the same values goes first.
fn pick(list: &mut Vec<Used>, wanted: &Wanted) -> Option<Used> {
    let named = |one: &Used| one.name == wanted.name;
    let values = [wanted.strength, wanted.speed, wanted.delay].map(hundredths);
    let same = list
        .iter()
        .position(|one| named(one) && seen(one) == values);
    let place = same.or_else(|| list.iter().position(named))?;
    Some(list.remove(place))
}

fn hundredths(value: f64) -> f64 {
    (value * 100.0).round()
}

/// What one sees of a motion beside its name.
fn seen(one: &Used) -> [f64; 3] {
    [one.strength.into(), one.speed, one.delay].map(hundredths)
}

/// Both look the same, wherever they are written.
pub fn alike(new: &[Used], has: &[Used]) -> bool {
    let same = |(new, has): (&Used, &Used)| new.name == has.name && seen(new) == seen(has);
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
