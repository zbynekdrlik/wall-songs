//! Drafts of motions by an AI. A person says how some phrases should feel; the AI gets the song,
//! the motions there are and the wish, and answers with drafts. What it writes is an offer and
//! nothing more: every draft goes through the same check as a change by hand, and nothing is saved.

use super::{Refused, Shared, changed, motion, saved, work};
use crate::bench::{Bench, parse};
use crate::change;
use axum::extract::{Path, State};
use axum::response::Json;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;
use tracing::{info, warn};
use ws_ai::{Question, Silence, ask};
use ws_api::prepare::ideas::{Idea, Ideas, Silent, WORDS, Wish};
use ws_api::prepare::{Change, Draft, Track as Named, Used};
use ws_model::{Feel, Kind, Song, Theme, Track};

const RULES: &str = include_str!("ideas/rules.md");
/// The table of words and motions is there for everybody who writes a song.
const GUIDE: &str = include_str!("../../../../docs/songs.md");
const FITS: &str = "| Words | Motions |\n";
/// The drafts of an answer. Each has a name, because a list may be shorter than what was asked for.
const DRAFTS: [&str; 3] = ["first", "second", "third"];
/// What a phrase uses at most. More of them hide each other.
const MOTIONS: usize = 6;
/// The page shows a name and a sentence, not an essay.
const NAME: usize = 40;
const WHY: usize = 200;

/// A phrase of a song, by its track and its number.
type Id = (Named, u16);

pub async fn ideas(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(wish): Json<Wish>,
) -> Result<Json<Ideas>, Refused> {
    // Each question costs money: a second tap, or a second person, waits for the first one.
    let Ok(_turn) = shared.asking.try_lock() else {
        return Err(Refused::Silent(Silent::Busy));
    };
    let wish = Arc::new(wish);
    let (model, key, question) = {
        let wish = wish.clone();
        work(shared.bench.clone(), move |bench| {
            let (model, key) = bench.ai().ok_or(Refused::Silent(Silent::Key))?;
            Ok((model, key, asked(bench, number, &wish)?))
        })
        .await?
    };
    info!(song = number, phrases = ?wish.phrases, words = wish.words, "an AI is asked for drafts");
    let answer = ask(model, key, question).await.map_err(|why| {
        Refused::Silent(match why {
            Silence::Key => Silent::Key,
            Silence::Credit => Silent::Credit,
            Silence::Busy => Silent::Busy,
            Silence::Away(_) => Silent::Away,
            Silence::Nonsense(_) => Silent::Nothing,
        })
    })?;
    let ideas = work(shared.bench, move |bench| {
        drafts(bench, number, &wish, answer)
    });
    Ok(Json(ideas.await?))
}

/// The song in the file, and as it is on the page with what is not saved.
fn songs(bench: &Bench, number: u16, draft: &Draft) -> Result<(Song, Song, Theme), Refused> {
    let library = bench.open()?.1;
    let now = parse(&changed(bench, &library, number, draft)?)?;
    let text = match draft.before {
        true => bench.read_of(&library, number, 1)?,
        false => saved(bench, &library, number)?,
    };
    Ok((parse(&text)?, now, library.theme().clone()))
}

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
fn about(song: &Song, wish: &Wish) -> Vec<Id> {
    let all = ids(song).map(|(id, _)| id);
    all.filter(|id| wish.phrases.is_empty() || wish.phrases.contains(id))
        .collect()
}

/// What the AI is asked.
fn asked(bench: &Bench, number: u16, wish: &Wish) -> Result<Question, Refused> {
    let words = wish.words.trim();
    let length = words.chars().count();
    if !(1..=WORDS).contains(&length) {
        return Err(format!("a wish has 1 to {WORDS} letters, not {length}").into());
    }
    let (_, song, theme) = songs(bench, number, &wish.draft)?;
    let about = about(&song, wish);
    if about.is_empty() {
        return Err("the song has none of the phrases that the wish is about"
            .to_string()
            .into());
    }
    let known = song.library(&theme);
    let names: Vec<&str> = known.all().map(|(name, _)| name).collect();
    let phrases: Vec<String> = about.iter().map(|id| name(*id)).collect();
    let form = form(&phrases, &names);

    let mut text = format!(
        "The song {:?}, {} beats a minute.\n\nMotions:\n",
        song.title, song.bpm
    );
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
    for (id, phrase) in ids(&song) {
        let long = phrase.beats.map(|beats| format!(", {beats} beats"));
        let has: Vec<Value> = motion(&song, &theme, phrase).iter().map(written).collect();
        let _ = writeln!(
            text,
            "- {}{}: {:?} {}",
            name(id),
            long.unwrap_or_default(),
            phrase.text,
            Value::from(has)
        );
    }
    let which = match wish.phrases.is_empty() {
        true => "the whole song".into(),
        false => phrases.join(", "),
    };
    let _ = write!(text, "\nThe wish is about {which}. The wish: {words:?}");
    Ok(Question {
        rules: format!("{RULES}{}", fits()),
        text,
        form,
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

/// The JSON schema of an answer.
fn form(phrases: &[String], motions: &[&str]) -> Value {
    let object = |parts: Value| {
        let names: Vec<_> = parts.as_object().into_iter().flatten().collect();
        let names: Vec<_> = names.iter().map(|(name, _)| (*name).clone()).collect();
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": names,
            "properties": parts,
        })
    };
    let list = |of: Value| json!({ "type": "array", "items": of });
    let motion = object(json!({
        "use": { "type": "string", "enum": motions },
        "strength": { "type": "number" },
        "speed": { "type": "number" },
        "delay": { "type": "number" },
    }));
    let group = object(json!({
        "phrases": list(json!({ "type": "string", "enum": phrases })),
        "motion": list(motion),
    }));
    let draft = object(json!({
        "name": { "type": "string" },
        "why": { "type": "string" },
        "groups": list(group),
    }));
    let drafts = DRAFTS.map(|name| (name.to_string(), draft.clone()));
    object(Value::Object(drafts.into_iter().collect()))
}

#[derive(Deserialize)]
struct Written {
    name: String,
    why: String,
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    phrases: Vec<String>,
    motion: Vec<Wanted>,
}

#[derive(Clone, Deserialize)]
struct Wanted {
    #[serde(rename = "use")]
    name: String,
    strength: f32,
    speed: f64,
    delay: f64,
}

/// What the song can use of an answer.
fn drafts(bench: &Bench, number: u16, wish: &Wish, answer: Value) -> Result<Ideas, Refused> {
    let nothing = || Refused::Silent(Silent::Nothing);
    let answer: BTreeMap<String, Written> = serde_json::from_value(answer).map_err(|e| {
        warn!(error = %e, "the drafts of the AI cannot be read");
        nothing()
    })?;
    let (saved, now, theme) = songs(bench, number, &wish.draft)?;
    let known = now.library(&theme);
    let about = about(&now, wish);
    let mut ideas = Vec::new();
    for one in answer.values() {
        let mut changes: Vec<Change> = Vec::new();
        for group in &one.groups {
            let mut wanted: Vec<&Wanted> = Vec::new();
            for motion in &group.motion {
                let twice = wanted.iter().any(|one| one.name == motion.name);
                if !twice && known.all().any(|(name, _)| name == motion.name) {
                    wanted.push(motion);
                }
            }
            wanted.truncate(MOTIONS);
            for id in about
                .iter()
                .filter(|id| group.phrases.contains(&name(**id)))
            {
                let theirs = |song: &Song| {
                    let phrase = ids(song).find(|(one, _)| one == id);
                    phrase.map(|(_, phrase)| motion(song, &theme, phrase))
                };
                let (Some(old), Some(has)) = (theirs(&saved), theirs(&now)) else {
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
        match possible(bench, number, &wish.draft, changes) {
            Ok(changes) if !changes.is_empty() => ideas.push(Idea {
                name: short(&one.name, NAME),
                why: short(&one.why, WHY),
                changes,
            }),
            Ok(_) => warn!(draft = one.name, "a draft of the AI changes nothing"),
            Err(Refused::Stale) => return Err(Refused::Stale),
            Err(why) => warn!(draft = one.name, ?why, "a draft of the AI is not possible"),
        }
    }
    let phrases: Vec<usize> = ideas.iter().map(|idea| idea.changes.len()).collect();
    info!(song = number, ?phrases, "drafts by an AI");
    match ideas.is_empty() {
        true => Err(nothing()),
        false => Ok(Ideas { ideas }),
    }
}

/// The list that is wanted as a change of the one in the file: what is in both stays at its place
/// there, with everything that the page does not know about it, and what is new comes after.
fn placed(old: &[Used], wanted: &[&Wanted]) -> Vec<Used> {
    let used = |was: Option<usize>, one: &Wanted| Used {
        was,
        name: one.name.clone(),
        strength: (one.strength.clamp(0.0, 2.0) * 100.0).round() / 100.0,
        speed: (one.speed.clamp(0.1, 10.0) * 100.0).round() / 100.0,
        // The timeline has quarters of a beat, too.
        delay: (one.delay.clamp(0.0, 32.0) * 4.0).round() / 4.0,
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
fn alike(new: &[Used], has: &[Used]) -> bool {
    let hundredths = |one: &Used| {
        let all = [one.strength.into(), one.speed, one.delay];
        all.map(|value: f64| (value * 100.0).round())
    };
    let same =
        |(new, has): (&Used, &Used)| new.name == has.name && hundredths(new) == hundredths(has);
    new.len() == has.len() && new.iter().zip(has).all(same)
}

/// The changes without those that are possible only in the file itself.
fn possible(
    bench: &Bench,
    number: u16,
    draft: &Draft,
    mut changes: Vec<Change>,
) -> Result<Vec<Change>, Refused> {
    let library = bench.open()?.1;
    loop {
        let whole = with(draft, &changes);
        let refused = match changed(bench, &library, number, &whole) {
            Ok(_) => return Ok(changes),
            Err(refused) => refused,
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

fn short(text: &str, most: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.into(),
    }
}

#[cfg(test)]
mod tests;
