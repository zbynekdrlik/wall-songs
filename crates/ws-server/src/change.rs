//! A change of single phrases in the text of a song file. The files are written by an AI, with
//! remarks for whoever comes next, so only the value that changes is replaced: everything else
//! stays byte for byte. The text is read again at the end, and what it says then has to be the
//! song before with this change and nothing more.

mod list;

use crate::show;
use std::ops::Range;
use toml_edit::{Document, InlineTable, Item, Table, Value};
use ws_api::prepare::{Change, Track as Named, Used};
use ws_model::lane::At;
use ws_model::motion::{Use, Uses};
use ws_model::{Song, Theme, Track};

/// The text of a song file after the changes. `theme` gives a phrase its motions when neither it
/// nor the song names any.
pub fn apply(text: &str, theme: &Theme, changes: &[Change]) -> Result<String, String> {
    let mut text = text.to_string();
    for change in changes {
        text = one(&text, theme, change)?;
    }
    Ok(text)
}

pub fn track(track: Named) -> Track {
    match track {
        Named::Main => Track::Main,
        Named::Second => Track::Second,
    }
}

fn one(text: &str, theme: &Theme, change: &Change) -> Result<String, String> {
    let before = read(text)?;
    let track = track(change.track);
    let place = show::place(&before, track, change.number)?;
    let phrase = &before.track(track)[place];
    let mut wanted = phrase.clone();
    let document = Document::parse(text).map_err(|e| e.to_string())?;
    let written = document.get(track.name());
    let written = written.and_then(|phrases| Written::find(phrases, place));
    let written = written.ok_or_else(|| elsewhere(change.number))?;

    let mut edits = Edits::new(text, written);
    if let Some(new) = change.text.as_ref().filter(|new| **new != phrase.text) {
        wanted.text.clone_from(new);
        // The two formats write a text in the same way.
        let new = serde_json::to_string(new).map_err(|e| e.to_string())?;
        edits.set("text", new);
    }
    if let Some(new) = change.beats.filter(|new| phrase.beats != Some(*new)) {
        wanted.beats = Some(new);
        edits.set("beats", number(new).to_string());
    }
    if let Some(new) = &change.motion {
        let old = before.uses(theme, phrase);
        let new = uses(&old.0, new, before.bpm)?;
        if new.iter().map(|(_, used)| used).ne(&old.0) {
            let list = match written.span("motion") {
                Some(span) => list::written(&text[span], &old.0, &new)?,
                None if written.has("motion") => return Err(elsewhere(change.number)),
                None => list::inherited(&old.0, &new)?,
            };
            edits.set("motion", list);
            let new = new.into_iter().map(|(_, used)| used);
            wanted.motion = Some(Uses(new.collect()));
        }
    }

    let changed = edits.done().ok_or_else(|| elsewhere(change.number))?;
    let after = read(&changed)?;
    let mut expected = before.clone();
    match track {
        Track::Main => expected.main[place] = wanted,
        Track::Second => expected.second[place] = wanted,
    }
    if after != expected {
        return Err(elsewhere(change.number));
    }
    Ok(changed)
}

fn read(text: &str) -> Result<Song, String> {
    Song::from_toml(text).map_err(|e| e.to_string())
}

/// There are many ways to write the same thing, and some cannot be changed value by value, for
/// example a motion that is a table of its own.
fn elsewhere(number: u16) -> String {
    format!("phrase {number} is written in the file in a way that can only be changed there")
}

/// A phrase as it is written.
#[derive(Clone, Copy)]
enum Written<'a> {
    /// `[[main]]` with a line for each value.
    Lines(&'a Table),
    /// One of `main = [{ ... }, { ... }]`.
    Inline(&'a InlineTable),
}

impl<'a> Written<'a> {
    fn find(phrases: &'a Item, place: usize) -> Option<Written<'a>> {
        match phrases {
            Item::ArrayOfTables(tables) => tables.get(place).map(Written::Lines),
            Item::Value(Value::Array(list)) => {
                list.get(place)?.as_inline_table().map(Written::Inline)
            }
            _ => None,
        }
    }

    fn has(self, key: &str) -> bool {
        match self {
            Written::Lines(table) => table.contains_key(key),
            Written::Inline(table) => table.contains_key(key),
        }
    }

    /// Where the value of a key is in the text; `None` when it is not one value.
    fn span(self, key: &str) -> Option<Range<usize>> {
        match self {
            Written::Lines(table) => table.get(key)?.as_value()?.span(),
            Written::Inline(table) => table.get(key)?.span(),
        }
    }
}

/// A number as a person writes it.
fn number(value: f64) -> Value {
    let whole = value as i64;
    if whole as f64 == value {
        return whole.into();
    }
    value.into()
}

/// The motions of a phrase as the page wants them, each with its place in the list that was
/// there. The order cannot change: the remarks between them would be at the wrong ones.
fn uses(old: &[Use], new: &[Used], bpm: f64) -> Result<Vec<(Option<usize>, Use)>, String> {
    let kept = new.iter().map_while(|used| used.was);
    let kept: Vec<usize> = kept.collect();
    let in_order = kept.is_sorted_by(|a, b| a < b) && kept.iter().all(|was| *was < old.len());
    let news = &new[kept.len()..];
    if !in_order || news.iter().any(|used| used.was.is_some()) {
        return Err("the motions of a phrase stay in their order, new ones come after them".into());
    }
    let changed = |used: &Used| {
        let before = used.was.map(|was| &old[was]);
        let before = before.filter(|before| before.name == used.name);
        let mut now = before.cloned().unwrap_or_else(|| Use::of(&used.name));
        now.strength = used.strength;
        if differ(now.speed, used.speed) {
            now.speed = used.speed;
        }
        // A delay in seconds stays one as long as nobody moves it.
        if differ(now.delay.beats(bpm), used.delay) {
            now.delay = match used.delay {
                0.0 => At::ZERO,
                beats => At::Beat(beats),
            };
        }
        (used.was, now)
    };
    Ok(new.iter().map(changed).collect())
}

/// On the way to the page and back a number can lose its last digit.
fn differ(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-6
}

/// The new values of one phrase in the text of the file.
struct Edits<'a> {
    text: &'a str,
    phrase: Written<'a>,
    /// Where something is replaced or added, and by what.
    parts: Vec<(Range<usize>, String)>,
    /// A value has no place in the text.
    lost: bool,
}

impl<'a> Edits<'a> {
    fn new(text: &'a str, phrase: Written<'a>) -> Edits<'a> {
        Edits {
            text,
            phrase,
            parts: Vec::new(),
            lost: false,
        }
    }

    /// Replaces the value of a key, or adds the key after the text of the phrase.
    fn set(&mut self, key: &str, value: String) {
        if self.phrase.has(key) {
            match self.phrase.span(key) {
                Some(span) => self.parts.push((span, value)),
                None => self.lost = true,
            }
            return;
        }
        // Every phrase has a text.
        let Some(after) = self.phrase.span("text").map(|text| text.end) else {
            self.lost = true;
            return;
        };
        if let Written::Inline(_) = self.phrase {
            self.parts
                .push((after..after, format!(", {key} = {value}")));
            return;
        }
        // A remark may stand behind the text.
        let rest = &self.text[after..];
        let end = rest.find('\n').unwrap_or(rest.len());
        let (line, line_end) = match rest[..end].strip_suffix('\r') {
            Some(line) => (line, "\r\n"),
            None => (&rest[..end], "\n"),
        };
        let at = after + line.len();
        self.parts
            .push((at..at, format!("{line_end}{key} = {value}")));
    }

    fn done(self) -> Option<String> {
        if self.lost {
            return None;
        }
        let mut parts = self.parts;
        // Those that are added at one place keep their order.
        parts.sort_by_key(|(at, _)| at.start);
        let mut done = String::new();
        let mut from = 0;
        for (at, new) in parts {
            done += &self.text[from..at.start];
            done += &new;
            from = at.end;
        }
        done += &self.text[from..];
        Some(done)
    }
}

#[cfg(test)]
mod tests;
