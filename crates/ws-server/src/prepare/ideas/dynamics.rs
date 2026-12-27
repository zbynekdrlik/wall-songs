//! The draft of the dynamics of a whole song: how strong the background is in each of its passages.
//! The AI hears nothing. It gets what was measured in the recording, gives each passage a strength
//! and says once what each strength looks like. That one song stays one design is kept here: its
//! lowest light is the same everywhere, it is there from the first beat, and the end is calm.

use super::super::backgrounds;
use super::behind::{Wanted, called, drawings, files, known, loops, written};
use super::motions::{self, fits, library, motion_of, placed, with_motions};
use super::{Page, Told, a, list, object, one_of, read, step};
use crate::change;
use crate::prepare::Refused;
use crate::takes::{Passage, steps};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use ws_api::prepare::course::Course;
use ws_api::prepare::ideas::{Dynamics, Made};
use ws_api::prepare::{Background, Draft, Lit, Part, Shade, What};

const RULES: &str = include_str!("dynamics.md");
/// From the weakest one on.
const STRENGTHS: [&str; 4] = ["quiet", "middle", "strong", "strongest"];
/// More lights over the lowest one are only noise behind a text.
const OVER: usize = 2;
/// A song with fewer beats a minute does not jump.
const SLOW: f64 = 80.0;
/// A text often begins so many beats before its passage.
const EARLY: f64 = 2.0;
/// The last passage is the end of the song when it falls silent by so many decibels. Else the
/// calm comes so many beats before the end.
const FALLS: f64 = 4.0;
const LAST: f64 = 4.0;
/// Nobody knows how long the last passage is; its texts have begun after so many beats.
const LONG: f64 = 64.0;

/// What the AI calls a passage.
fn key(place: usize) -> String {
    format!("p{:02}", place + 1)
}

/// The backgrounds of the song in the order of their numbers; the file has a new one at its end.
fn numbered(page: &Page) -> Vec<Background> {
    let mut all = backgrounds(&page.now);
    all.sort_by_key(|one| one.number);
    all
}

/// The light that the whole song has under all others.
fn lowest(all: &[Background]) -> Option<&Lit> {
    all.first()?.loops.first()
}

/// How the band played its passages; without a recording nobody knows.
fn played(page: &Page) -> Vec<Option<Passage>> {
    let begins: Vec<f64> = page.passages.iter().map(|(_, beat)| *beat).collect();
    let heard = page.bench.takes().passages(&page.now, &begins);
    heard.unwrap_or_else(|_| vec![None; begins.len()])
}

pub fn told(page: &Page) -> Result<Told, Refused> {
    let has = numbered(page);
    let Some(lowest) = lowest(&has) else {
        return Err("the song has no background to begin with"
            .to_string()
            .into());
    };
    if page.passages.is_empty() {
        return Err("AbleSet has no passages of the song".to_string().into());
    }
    let mut text = String::from("Its passages:\n");
    let ends = page.passages.iter().skip(1).map(|(_, beat)| *beat);
    let ends = ends.chain([f64::INFINITY]);
    for (place, (((name, begin), end), played)) in
        page.passages.iter().zip(ends).zip(played(page)).enumerate()
    {
        let _ = write!(text, "- {} {name:?}", key(place));
        if end.is_finite() {
            let _ = write!(text, ", {:.0} beats", end - begin);
        }
        if let Some(Passage { loud, hits, .. }) = played {
            // Not `-0`.
            let [first, second] = loud.map(|loud| loud.round() + 0.0);
            let _ = write!(text, ", {first} to {second} dB");
            if let Some(hits) = hits {
                let _ = write!(text, ", {hits:.1} hits");
            }
        } else {
            text += ", not measured";
        }
        let sung = sung(page, *begin, end);
        let sung = if sung.is_empty() { "nothing" } else { &sung };
        let _ = writeln!(text, "; sung: {sung}");
    }
    let _ = writeln!(
        text,
        "\nThe lowest light of the whole song is `{}`.\n\nDrawings that move with the band, in the colours of the song:\n{}",
        called(&lowest.what),
        drawings()
    );
    let all = files(page);
    let of = all.values().find(|(what, _)| *what == lowest.what);
    let of = of.and_then(|(_, file)| file.shade);
    let goes = |shade| shade == of || shade == Some(Shade::None);
    text += &loops(all.into_values().filter(|(_, file)| goes(file.shade)));
    text += "\nThe backgrounds of the song now:\n";
    for Background { number, loops } in &has {
        let loops: Vec<Value> = loops.iter().map(written).collect();
        let _ = writeln!(text, "- {number}: {}", Value::from(loops));
    }
    let _ = write!(
        text,
        "\n{}\nPhrases with the motions that they have now:\n{}",
        library(page),
        with_motions(page)
    );
    let light = object([
        ("light", a("string")),
        ("over", one_of(&["add", "screen"])),
        ("strength", a("number")),
    ]);
    let look = object([
        ("bright", a("number")),
        ("jump", a("number")),
        ("over", list(light)),
        ("motion", list(motion_of(page))),
    ]);
    let passages = (0..page.passages.len()).map(|place| (key(place), one_of(&STRENGTHS)));
    Ok(Told {
        rules: format!("{RULES}\n{}", fits()),
        text,
        about: "the dynamics of the whole song".into(),
        parts: vec![
            ("passages", object(passages)),
            ("looks", object(STRENGTHS.map(|name| (name, look.clone())))),
        ],
    })
}

/// What is sung in a passage.
fn sung(page: &Page, begin: f64, end: f64) -> String {
    let song = &page.now;
    let main = song.course.main.iter().map(|step| (step, &song.main));
    let second = song.course.second.iter().map(|step| (step, &song.second));
    let mut its: Vec<_> = main.chain(second).collect();
    its.retain(|(step, _)| (begin..end).contains(&(step.beat + EARLY)));
    its.sort_by(|(a, _), (b, _)| a.beat.total_cmp(&b.beat));
    let text = |(step, phrases): (&ws_model::Step, &Vec<ws_model::Phrase>)| {
        let phrase = phrases.iter().find(|one| one.number == step.number)?;
        Some(phrase.text.replace('\n', " "))
    };
    let texts: Vec<String> = its.into_iter().filter_map(text).collect();
    texts.join(" / ")
}

#[derive(Deserialize)]
struct Written {
    passages: BTreeMap<String, String>,
    looks: BTreeMap<String, Look>,
}

#[derive(Deserialize)]
struct Look {
    bright: f64,
    jump: f64,
    over: Vec<Wanted>,
    motion: Vec<motions::Wanted>,
}

pub fn made(page: &Page, parts: Value) -> Result<Option<Made>, Refused> {
    let Written { passages, looks } = read(parts)?;
    let has = numbered(page);
    let Some(lowest) = lowest(&has) else {
        return Ok(None);
    };
    let strengths = (0..page.passages.len()).map(|place| {
        let its = passages.get(&key(place));
        let its = its.and_then(|its| STRENGTHS.iter().position(|one| one == its));
        its.unwrap_or(1)
    });
    let strengths: Vec<usize> = strengths.collect();
    let used: BTreeSet<usize> = strengths.iter().copied().collect();
    let files = files(page);
    let mut bright = 0.0_f64;
    let mut all: Vec<Background> = Vec::new();
    for (strength, number) in used.iter().zip(1..) {
        let Some(look) = looks.get(STRENGTHS[*strength]) else {
            return Ok(None);
        };
        // A stronger place is never darker.
        bright = bright.max(step(look.bright, [0.2, 1.0], 20.0));
        let jumps = matches!(lowest.what, What::File(_)) && page.now.bpm >= SLOW;
        let jump = if jumps { look.jump } else { 0.0 };
        let mut loops = vec![Lit {
            strength: bright as f32,
            pulse: step(jump, [0.0, 0.12], 100.0) as f32,
            ..lowest.clone()
        }];
        for wanted in &look.over {
            let what = known(&files, &wanted.light);
            let new = what.filter(|what| loops.iter().all(|one| one.what != *what));
            if let Some(what) = new.filter(|_| loops.len() <= OVER) {
                loops.push(Lit {
                    what,
                    over: wanted.over,
                    strength: step(wanted.strength, [0.05, 0.6], 20.0) as f32,
                    pulse: 0.0,
                });
            }
        }
        all.push(Background { number, loops });
    }
    let background = background(page, &strengths, &used);
    // The notes of Ableton can still ask for the others when AbleSet does not answer.
    let rest = has
        .iter()
        .filter(|one| usize::from(one.number) > used.len());
    all.extend(rest.cloned());
    let now = steps(&page.now.course);
    let parts = moving(page, &strengths, &looks);
    if all == has && background == now.background && parts == change::parts_of(&page.now) {
        return Ok(None);
    }
    page.check(&Draft {
        backgrounds: Some(all.clone()),
        course: Some(Course {
            background: background.clone(),
            ..now
        }),
        parts: Some(parts.clone()),
        ..page.draft.clone()
    })?;
    Ok(Some(Made::Dynamics(Dynamics {
        backgrounds: all,
        steps: background,
        parts,
    })))
}

/// The passages in which the texts move otherwise than they say themselves.
fn moving(page: &Page, strengths: &[usize], looks: &BTreeMap<String, Look>) -> Vec<Part> {
    let begins = page.passages.iter().map(|(_, beat)| beat - EARLY);
    let mut parts: Vec<(usize, Part)> = Vec::new();
    for (from, strength) in begins.zip(strengths) {
        let from = from.max(0.0);
        if let Some((_, part)) = parts.last_mut() {
            part.to = from;
        }
        if parts.last().is_none_or(|(last, _)| last != strength) {
            let look = looks.get(STRENGTHS[*strength]);
            let wanted = look.map_or(&[][..], |look| &look.motion);
            let motion = placed(&[], &[], &motions::known(page, wanted));
            let to = from + LONG;
            parts.push((*strength, Part { from, to, motion }));
        }
    }
    let parts = parts.into_iter().map(|(_, part)| part);
    // What begins before the first text has no time of its own.
    let moving = parts.filter(|part| part.from < part.to && !part.motion.is_empty());
    let mut moving: Vec<Part> = moving.collect();
    for part in &mut moving {
        for (place, used) in part.motion.iter_mut().enumerate() {
            used.was = Some(place);
        }
    }
    moving
}

/// When each background begins, by the strengths of the passages.
fn background(page: &Page, strengths: &[usize], used: &BTreeSet<usize>) -> Vec<(f64, u16)> {
    let mut steps: Vec<(f64, u16)> = Vec::new();
    for ((_, beat), strength) in page.passages.iter().zip(strengths) {
        let number = used.iter().zip(1..).find(|(one, _)| *one == strength);
        let number = number.map_or(1, |(_, number)| number);
        if steps.last().is_none_or(|(_, last)| *last != number) {
            // It is there when the song begins, before the band comes in.
            steps.push((if steps.is_empty() { 0.0 } else { *beat }, number));
        }
    }
    if let [.., before, Some(last)] = &played(page)[..] {
        let falls = before.is_some_and(|before| before.loud[1] - last.loud[1] >= FALLS);
        let calm = if falls { last.from } else { last.to - LAST };
        let calm = calm.round();
        steps.retain(|(beat, _)| *beat < calm);
        steps.push((calm, 0));
    }
    steps
}
