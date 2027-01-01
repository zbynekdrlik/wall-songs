//! Drafts by an AI. A person says how some phrases, the letters or a background should feel; the AI
//! gets the song, what there is to choose from and the wish, and answers with drafts. What it writes
//! is an offer and nothing more: every draft goes through the same check as a change by hand, and
//! nothing is saved.

mod behind;
mod dynamics;
mod look;
mod motions;

use super::{Refused, Shared, changed, saved, work};
use crate::bench::{Bench, parse};
use crate::change;
use crate::event::Desk;
use crate::library::Library;
use axum::extract::{Path, State};
use axum::response::Json;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tracing::{info, warn};
use ws_ai::{Question, Silence, ask};
use ws_api::prepare::Draft;
use ws_api::prepare::ideas::{About, Idea, Ideas, Silent, WORDS, Wish};
use ws_model::{Song, Theme};
use ws_rig::ableset::Passage;

/// What counts for every draft. What it is made of has rules of its own.
const RULES: &str = include_str!("ideas/rules.md");
/// The drafts of an answer. Each has a name, because a list may be shorter than what was asked for.
const DRAFTS: [&str; 3] = ["first", "second", "third"];
/// The page shows a name and a sentence, not an essay.
const NAME: usize = 40;
const WHY: usize = 200;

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
    // Only a draft of the whole song asks where its passages are.
    let passages = |desk: &mut Desk| desk.passages(number).map(<[_]>::to_vec);
    let passages: Arc<[_]> = shared.board.event(passages).unwrap_or_default().into();
    let (model, key, question) = {
        let (wish, passages) = (wish.clone(), passages.clone());
        work(shared.bench.clone(), move |bench| {
            let (model, key) = bench.ai().ok_or(Refused::Silent(Silent::Key))?;
            Ok((model, key, asked(bench, number, &wish, &passages)?))
        })
        .await?
    };
    // Not the words: a wish can hold a line of the song.
    let letters = wish.words.chars().count();
    info!(song = number, about = ?wish.about, letters, "an AI is asked for drafts");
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
        drafts(bench, number, &wish, &passages, answer)
    });
    Ok(Json(ideas.await?))
}

/// The song that a wish is about.
struct Page<'a> {
    bench: &'a Bench,
    library: Library,
    number: u16,
    /// What is not saved on the page.
    draft: &'a Draft,
    /// The version that the changes are made on.
    saved: Song,
    /// With the changes.
    now: Song,
    /// What AbleSet calls its passages, and where they are.
    passages: &'a [Passage],
}

impl Page<'_> {
    fn open<'a>(
        bench: &'a Bench,
        number: u16,
        draft: &'a Draft,
        passages: &'a [Passage],
    ) -> Result<Page<'a>, Refused> {
        let library = bench.open()?.1;
        let mut now = parse(&changed(bench, &library, number, draft)?)?;
        library.time(&mut now);
        let text = match draft.before {
            true => bench.read_of(&library, number, 1)?,
            false => saved(bench, &library, number)?,
        };
        Ok(Page {
            bench,
            library,
            number,
            draft,
            saved: parse(&text)?,
            now,
            passages,
        })
    }

    fn theme(&self) -> &Theme {
        self.library.theme()
    }

    /// The check of a change by hand.
    fn check(&self, draft: &Draft) -> Result<(), Refused> {
        changed(self.bench, &self.library, self.number, draft).map(|_| ())
    }

    /// The words of the song, each phrase once.
    fn words(&self) -> String {
        let phrases = self.now.main.iter().chain(&self.now.second);
        let mut seen = BTreeSet::new();
        let words = phrases.map(|phrase| phrase.text.replace('\n', " "));
        let words: Vec<String> = words.filter(|text| seen.insert(text.clone())).collect();
        words.join(" / ")
    }
}

/// What a kind of drafts tells the AI.
struct Told {
    /// Beside those that count for all three drafts.
    rules: String,
    /// The song and what there is to choose from.
    text: String,
    /// What the wish is about.
    about: String,
    /// What a draft is made of, by name.
    parts: Vec<(&'static str, Value)>,
}

/// What the AI is asked.
fn asked(
    bench: &Bench,
    number: u16,
    wish: &Wish,
    passages: &[Passage],
) -> Result<Question, Refused> {
    let words = wish.words.trim();
    let length = words.chars().count();
    if !(1..=WORDS).contains(&length) {
        return Err(format!("a wish has 1 to {WORDS} letters, not {length}").into());
    }
    let page = Page::open(bench, number, &wish.draft, passages)?;
    let told = match &wish.about {
        About::Dynamics => dynamics::told(&page)?,
        About::Phrases(phrases) => motions::told(&page, phrases)?,
        About::Look => look::told(&page)?,
        About::Background(number) => behind::told(&page, *number)?,
    };
    let Told {
        rules,
        text,
        about,
        parts,
    } = told;
    let Song { title, bpm, .. } = &page.now;
    Ok(Question {
        purpose: purpose(&wish.about),
        rules: match wish.about {
            About::Dynamics => rules,
            _ => format!("{RULES}\n{rules}"),
        },
        text: format!(
            "The song {title:?}, {bpm} beats a minute.\n\n{text}\nThe wish is about {about}. The wish: {words:?}"
        ),
        form: form(names(&wish.about), parts),
    })
}

/// The JSON schema of an object that has all of these parts and no others.
fn object<Name: Into<String>>(parts: impl IntoIterator<Item = (Name, Value)>) -> Value {
    let parts = parts.into_iter().map(|(name, part)| (name.into(), part));
    let parts: Map<String, Value> = parts.collect();
    let names: Vec<&String> = parts.keys().collect();
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": names,
        "properties": parts,
    })
}

fn list(of: Value) -> Value {
    json!({ "type": "array", "items": of })
}

fn one_of<Name: AsRef<str>>(names: &[Name]) -> Value {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    json!({ "type": "string", "enum": names })
}

fn a(kind: &str) -> Value {
    json!({ "type": kind })
}

/// What the costs of a draft are found under at the provider.
fn purpose(about: &About) -> &'static str {
    match about {
        About::Phrases(phrases) if phrases.is_empty() => "song_motions",
        About::Phrases(_) => "phrase_motions",
        About::Look => "song_look",
        About::Background(_) => "background",
        About::Dynamics => "song_dynamics",
    }
}

/// The drafts of an answer: of the whole song one is enough (owner, 27.12.2026).
fn names(about: &About) -> &'static [&'static str] {
    match about {
        About::Dynamics => &DRAFTS[..1],
        _ => &DRAFTS,
    }
}

/// The JSON schema of an answer.
fn form(names: &[&'static str], parts: Vec<(&'static str, Value)>) -> Value {
    let words = [("name", a("string")), ("why", a("string"))];
    let draft = object(words.into_iter().chain(parts));
    object(names.iter().map(|name| (*name, draft.clone())))
}

#[derive(Deserialize)]
struct Written {
    name: String,
    why: String,
    /// What was asked for beside the words.
    #[serde(flatten)]
    parts: Value,
}

/// What the song can use of an answer.
fn drafts(
    bench: &Bench,
    number: u16,
    wish: &Wish,
    passages: &[Passage],
    answer: Value,
) -> Result<Ideas, Refused> {
    let nothing = || Refused::Silent(Silent::Nothing);
    let answer: BTreeMap<String, Written> = serde_json::from_value(answer).map_err(|e| {
        warn!(error = %e, "the drafts of the AI cannot be read");
        nothing()
    })?;
    let page = Page::open(bench, number, &wish.draft, passages)?;
    let mut ideas = Vec::new();
    let mut in_the_way = None;
    for Written { name, why, parts } in answer.into_values() {
        let made = match &wish.about {
            About::Dynamics => dynamics::made(&page, parts),
            About::Phrases(phrases) => motions::made(&page, phrases, parts),
            About::Look => look::made(&page, parts),
            About::Background(number) => behind::made(&page, *number, parts),
        };
        match made {
            Ok(Some(made)) => ideas.push(Idea {
                name: short(&name, NAME),
                why: short(&why, WHY),
                made,
            }),
            Ok(None) => warn!(draft = name, "a draft of the AI changes nothing"),
            Err(Refused::Stale) => return Err(Refused::Stale),
            Err(why) => {
                warn!(draft = name, ?why, "a draft of the AI is not possible");
                // Another wish does not help where the file itself is in the way.
                if let Refused::Change(refused) = &why
                    && !matches!(refused, change::Refused::Wrong(_))
                {
                    in_the_way = Some(why);
                }
            }
        }
    }
    info!(song = number, count = ideas.len(), "drafts by an AI");
    match ideas.is_empty() {
        true => Err(in_the_way.unwrap_or_else(nothing)),
        false => Ok(Ideas { ideas }),
    }
}

/// What the AI has written for one draft.
fn read<Parts: for<'a> Deserialize<'a>>(parts: Value) -> Result<Parts, Refused> {
    let parts = serde_json::from_value(parts);
    parts.map_err(|e| e.to_string().into())
}

/// A number as the page has it: inside of its slider, in steps.
fn step(value: f64, [least, most]: [f64; 2], steps: f64) -> f64 {
    (value.clamp(least, most) * steps).round() / steps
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
