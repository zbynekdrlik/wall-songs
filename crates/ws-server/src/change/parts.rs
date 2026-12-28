//! The passages with motions of their own in the text of a song file. One that stays as it is
//! keeps everything that the page does not know about it; the others go, and the new ones come to
//! the end of the file.

use super::behind::lines;
use super::{Refused, motions, number, read, remarks, uses};
use toml_edit::{Document, Item};
use ws_api::prepare as api;
use ws_model::motion::Uses;
use ws_model::{Part, Song};

/// The passages of a song as the page has them.
pub fn told(song: &Song) -> Vec<api::Part> {
    let part = |part: &Part| api::Part {
        from: part.from,
        to: part.to,
        motion: used(&part.motion, song.bpm),
    };
    song.part.iter().map(part).collect()
}

/// Motions as the page has them, each with its place in the list.
pub fn used(uses: &Uses, bpm: f64) -> Vec<api::Used> {
    let uses = uses.0.iter().enumerate();
    let used = uses.map(|(was, used)| api::Used {
        was: Some(was),
        name: used.name.clone(),
        strength: used.strength,
        speed: used.speed,
        delay: used.delay.beats(bpm),
    });
    used.collect()
}

/// The text of a song file with these passages instead of its own.
pub fn parts(text: &str, now: &[api::Part]) -> Result<String, Refused> {
    let song = read(text)?;
    let has = told(&song);
    let stays = |one: &api::Part| now.contains(one);
    let new = now.iter().filter(|one| !has.contains(one));
    let new = new.map(|one| part(one, song.bpm));
    let new = new.collect::<Result<Vec<Part>, String>>()?;
    let mut wanted = song.clone();
    let kept = song.part.iter().zip(&has);
    let kept = kept.filter(|(_, told)| stays(told));
    wanted.part = kept.map(|(part, _)| part.clone()).collect();
    wanted.part.extend(new.iter().cloned());
    if wanted == song {
        return Ok(text.into());
    }

    let document = Document::parse(text).map_err(|e| e.to_string())?;
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut done = text.to_string();
    // From the end, so that the places before stay what they are.
    for (place, _) in has.iter().enumerate().rev().filter(|(_, one)| !stays(one)) {
        let tables = document.get("part").and_then(Item::as_array_of_tables);
        let table = tables.and_then(|tables| tables.get(place));
        let span = table.and_then(|table| lines(text, table));
        let (from, to) = span.ok_or(Refused::Parts)?;
        done.replace_range(from..to, "");
    }
    for Part { from, to, motion } in &new {
        let start = if done.ends_with('\n') { "" } else { end };
        let (from, to, motion) = (number(*from), number(*to), motions(motion)?);
        done += &format!(
            "{start}{end}[[part]]{end}from = {from}{end}to = {to}{end}motion = {motion}{end}"
        );
    }
    // What is wrong with a passage is told in words, not that it is in the file otherwise.
    let after = read(&done)?;
    if after != wanted || remarks(&done) != remarks(text) {
        return Err(Refused::Parts);
    }
    Ok(done)
}

fn part(one: &api::Part, bpm: f64) -> Result<Part, String> {
    let new = one.motion.iter().map(|used| api::Used {
        was: None,
        ..used.clone()
    });
    let new: Vec<api::Used> = new.collect();
    let motion = uses(&[], &new, bpm)?;
    Ok(Part {
        from: one.from,
        to: one.to,
        motion: Uses(motion.into_iter().map(|(_, used)| used).collect()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = r#"number = 900
title = "Koleda"
bpm = 120

[[main]]
number = 1
text = "Narodil sa Kristus Pán"   # softly

[[part]]
from = 8
to = 16
motion = ["settle", { use = "breathe", delay = { second = 1 } }, "leave"]

[[part]]
from = 32
to = 40.5
motion = "slam"

[course]
main = [[0, 1]]
"#;

    fn used(name: &str, strength: f32) -> api::Used {
        api::Used {
            was: None,
            name: name.into(),
            strength,
            speed: 1.0,
            delay: 0.0,
        }
    }

    fn now(text: &str) -> Vec<api::Part> {
        told(&read(text).unwrap())
    }

    #[test]
    fn a_passage_that_stays_is_not_touched() {
        let there = now(SONG);
        assert_eq!((there[1].from, there[1].to), (32.0, 40.5));
        // A second is two beats here.
        assert_eq!(
            (there[0].motion[1].delay, there[0].motion[1].was),
            (2.0, Some(1))
        );
        assert_eq!(parts(SONG, &there).unwrap(), SONG);
        let new = api::Part {
            from: 16.0,
            to: 32.0,
            motion: vec![used("land", 0.5), used("leave", 1.0)],
        };
        let written = parts(SONG, &[there[0].clone(), new]).unwrap();
        let gone = "[[part]]\nfrom = 32\nto = 40.5\nmotion = \"slam\"\n\n";
        let expected = format!(
            "{}\n[[part]]\nfrom = 16\nto = 32\nmotion = [{{ use = \"land\", strength = 0.5 }}, \"leave\"]\n",
            SONG.replace(gone, "")
        );
        assert_eq!(written, expected);
        assert_eq!(now(&parts(&written, &[]).unwrap()), []);
        // Lines as Windows ends them, and a file without an end of its last line.
        let windows = SONG.trim_end().replace('\n', "\r\n");
        let written = parts(&windows, &now(&expected)).unwrap();
        assert_eq!(written, expected.replace('\n', "\r\n"));
    }

    #[test]
    fn what_cannot_be_written_is_refused() {
        let there = now(SONG);
        // Both would count for one text.
        let over = api::Part {
            from: 15.0,
            ..there[1].clone()
        };
        let refused = parts(SONG, &[there[0].clone(), over]).unwrap_err();
        assert!(refused.to_string().contains("overlap"), "{refused}");
        let remark = SONG.replace("to = 40.5", "to = 40.5   # only the drums");
        assert_eq!(parts(&remark, &there[..1]), Err(Refused::Parts));
        let line = SONG.split("[[part]]").next().unwrap();
        let line = line.replace(
            "bpm = 120",
            "bpm = 120\npart = [{ from = 1, to = 2, motion = \"slam\" }]",
        );
        assert_eq!(parts(&line, &[]), Err(Refused::Parts));
    }
}
