//! The backgrounds of a song in the text of its file. Only one that is different is written anew,
//! a new one goes to the end of the file.

use super::{Refused, read, remarks};
use std::ops::Range;
use toml_edit::{Document, Item, Table};
use ws_api::prepare as api;
use ws_model::{Background, Drawing, Light, Over, What};

/// The text of a song file with these backgrounds instead of its own.
pub fn backgrounds(text: &str, now: &[api::Background]) -> Result<String, Refused> {
    let song = read(text)?;
    let now = now.iter().map(background);
    let now = now.collect::<Result<Vec<_>, _>>()?;
    let mut wanted = song.clone();
    let of = |list: &[Background], number| list.iter().find(|one| one.number == number).cloned();
    // Those that were there keep their order.
    let kept = song.background.iter();
    let kept = kept.filter_map(|was| of(&now, was.number));
    let new = now.iter();
    let new = new.filter(|one| of(&song.background, one.number).is_none());
    wanted.background = kept.chain(new.cloned()).collect();
    if wanted == song {
        return Ok(text.into());
    }

    let document = Document::parse(text).map_err(|e| e.to_string())?;
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut done = text.to_string();
    // From the end, so that the places before stay what they are.
    for (place, was) in song.background.iter().enumerate().rev() {
        let now = of(&now, was.number);
        if now.as_ref() == Some(was) {
            continue;
        }
        let table = document
            .get("background")
            .and_then(Item::as_array_of_tables);
        let table = table.and_then(|tables| tables.get(place));
        let table = table.ok_or(Refused::Backgrounds)?;
        match now {
            Some(now) => {
                let mut changes = changes(text, table, was, &now, end)?;
                changes.sort_by_key(|(span, _)| span.start);
                for (span, new) in changes.into_iter().rev() {
                    done.replace_range(span, &new);
                }
            }
            None => {
                let (from, to) = lines(text, table).ok_or(Refused::Backgrounds)?;
                done.replace_range(from..to, "");
            }
        }
    }
    for one in &wanted.background {
        if of(&song.background, one.number).is_none() {
            let start = if done.ends_with('\n') { "" } else { end };
            let loops = written(&one.loops, end);
            let number = one.number;
            done += &format!(
                "{start}{end}[[background]]{end}number = {number}{end}loops = {loops}{end}"
            );
            if let Some(scene) = &one.lights {
                done += &format!("lights = {}{end}", quoted(scene));
            }
        }
    }
    // What is wrong with a background is told in words, not that it is in the file otherwise.
    let after = read(&done)?;
    if after != wanted || remarks(&done) != remarks(text) {
        return Err(Refused::Backgrounds);
    }
    Ok(done)
}

/// What has to be written where in the table of a background that was and is now like this.
fn changes(
    text: &str,
    table: &Table,
    was: &Background,
    now: &Background,
    end: &str,
) -> Result<Vec<(Range<usize>, String)>, Refused> {
    let span = |key| table.get(key).and_then(Item::as_value)?.span();
    let loops = span("loops").ok_or(Refused::Backgrounds)?;
    let mut changes = Vec::new();
    let next = |from: usize| text[from..].find('\n').map(|at| from + at + 1);
    match (span("lights"), &now.lights) {
        _ if was.lights == now.lights => {}
        (Some(old), Some(scene)) => changes.push((old, quoted(scene))),
        (Some(old), None) => {
            let from = text[..old.start].rfind('\n').map_or(0, |at| at + 1);
            changes.push((from..next(old.end).unwrap_or(text.len()), String::new()));
        }
        (None, Some(scene)) => {
            let line = format!("lights = {}", quoted(scene));
            changes.push(match next(loops.end) {
                Some(at) => (at..at, line + end),
                None => (text.len()..text.len(), format!("{end}{line}")),
            });
        }
        // It is not where it has to be.
        (None, None) => return Err(Refused::Backgrounds),
    }
    if was.loops != now.loops {
        changes.push((loops, written(&now.loops, end)));
    }
    Ok(changes)
}

/// The two formats write a text in the same way.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn background(one: &api::Background) -> Result<Background, Refused> {
    Ok(Background {
        number: one.number,
        loops: lights(&one.loops)?,
        lights: one.lights.clone(),
    })
}

/// Lights as the page names them.
pub fn lights(lights: &[api::Lit]) -> Result<Vec<Light>, Refused> {
    let light = |lit: &api::Lit| {
        let what = match &lit.what {
            api::What::File(file) => What::File(file.clone()),
            api::What::Live(name) => {
                let drawing = Drawing::named(name);
                What::Live(drawing.ok_or_else(|| format!("there is no drawing {name:?}"))?)
            }
        };
        Ok(Light {
            what,
            over: match lit.over {
                api::Over::Add => Over::Add,
                api::Over::Screen => Over::Screen,
            },
            strength: lit.strength,
            pulse: lit.pulse,
        })
    };
    lights.iter().map(light).collect()
}

/// A light on each line, with what is not usual about it.
fn written(lights: &[Light], end: &str) -> String {
    let mut text = format!("[{end}");
    for Light {
        what,
        over,
        strength,
        pulse,
    } in lights
    {
        let (key, name) = match what {
            What::File(file) => ("file", file.as_str()),
            What::Live(drawing) => ("live", drawing.name()),
        };
        text += &format!("    {{ {key} = {}", quoted(name));
        if *over == Over::Screen {
            text += ", over = \"screen\"";
        }
        if *strength != 1.0 {
            text += &format!(", strength = {strength:?}");
        }
        if *pulse != 0.0 {
            text += &format!(", pulse = {pulse:?}");
        }
        text += &format!(" }},{end}");
    }
    text + "]"
}

/// From the line of the head of a table to the one after its last value, and an empty one after
/// that.
pub fn lines(text: &str, table: &Table) -> Option<(usize, usize)> {
    let head = table.span()?.start;
    let from = text[..head].rfind('\n').map_or(0, |at| at + 1);
    let ends = table
        .iter()
        .map(|(_, value)| Some(value.as_value()?.span()?.end));
    let last = ends.collect::<Option<Vec<_>>>()?.into_iter().max()?;
    let next = |from: usize| {
        text[from..]
            .find('\n')
            .map_or(text.len(), |at| from + at + 1)
    };
    let to = next(last);
    let after = next(to);
    let is_empty = text[to..after].trim().is_empty();
    Some((from, if is_empty { after } else { to }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two backgrounds between the phrases, with remarks where a person or an AI puts them.
    const SONG: &str = r#"number = 900
title = "Koleda"
bpm = 120

# Calm.
[[background]]
number = 1   # from the start
loops = [{ file = "Snow.mov" }, { file = "Dots.mov", over = "screen", strength = 0.5 }]

[[main]]
number = 1
text = "Narodil sa Kristus Pán"   # softly

[[background]]
number = 3
loops = [
    { file = "Neon.mov" },   # loud
]

# The end."#;

    fn lit(file: &str, over: api::Over, strength: f32) -> api::Lit {
        api::Lit {
            what: api::What::File(file.into()),
            over,
            strength,
            pulse: 0.0,
        }
    }

    fn snow(strength: f32) -> api::Background {
        api::Background {
            number: 1,
            loops: vec![
                lit("Snow.mov", api::Over::Add, 1.0),
                lit("Dots.mov", api::Over::Screen, strength),
            ],
            lights: None,
        }
    }

    fn neon(number: u16) -> api::Background {
        api::Background {
            number,
            loops: vec![lit("Neon.mov", api::Over::Add, 1.0)],
            lights: None,
        }
    }

    #[test]
    fn only_what_is_different_is_written_anew() {
        let same = backgrounds(SONG, &[neon(3), snow(0.5)]).unwrap();
        assert_eq!(same, SONG);
        let written = backgrounds(SONG, &[snow(0.35), neon(3)]).unwrap();
        let loops = "loops = [\n    { file = \"Snow.mov\" },\n    \
                     { file = \"Dots.mov\", over = \"screen\", strength = 0.35 },\n]";
        let before = "loops = [{ file = \"Snow.mov\" }, \
                      { file = \"Dots.mov\", over = \"screen\", strength = 0.5 }]";
        assert_eq!(written, SONG.replace(before, loops));
        // Again: it is the text of before then, but for the lines.
        let back = backgrounds(&written, &[snow(0.5), neon(3)]).unwrap();
        assert_eq!(read(&back).unwrap(), read(SONG).unwrap());
    }

    #[test]
    fn a_loop_keeps_its_jump_when_another_one_changes() {
        let song = SONG.replace(
            "{ file = \"Snow.mov\" }",
            "{ file = \"Snow.mov\", pulse = 0.06 }",
        );
        let mut now = snow(0.35);
        now.loops[0].pulse = 0.06;
        let written = backgrounds(&song, &[now, neon(3)]).unwrap();
        assert!(
            written.contains("    { file = \"Snow.mov\", pulse = 0.06 },\n"),
            "{written}"
        );
    }

    #[test]
    fn the_scene_of_the_lights_is_written_without_a_touch_on_the_loops() {
        let with = |one: api::Background, scene: &str| api::Background {
            lights: Some(scene.into()),
            ..one
        };
        // The loops of the second one have a remark inside.
        let written = backgrounds(
            SONG,
            &[with(snow(0.5), "scene-01"), with(neon(3), "scene-06")],
        );
        let written = written.unwrap();
        let first = "strength = 0.5 }]\n";
        let second = "   # loud\n]\n";
        let expected = SONG
            .replace(first, &format!("{first}lights = \"scene-01\"\n"))
            .replace(second, &format!("{second}lights = \"scene-06\"\n"));
        assert_eq!(written, expected);
        let none = backgrounds(&written, &[snow(0.5), neon(3)]).unwrap();
        assert_eq!(none, SONG, "nothing is left of it");
        // Another one, together with other loops, and none any more.
        let other = backgrounds(&written, &[with(snow(0.35), "scene-02"), neon(3)]).unwrap();
        assert!(
            other.contains("strength = 0.35 },\n]\nlights = \"scene-02\"\n"),
            "{other}"
        );
        assert_eq!(other.matches("lights").count(), 1);
        assert!(other.contains(second), "{other}");
        // A new one has it from the start, and one that ends the file gets it on a line of its own.
        let new = backgrounds(SONG, &[snow(0.5), neon(3), with(neon(2), "scene-06")]).unwrap();
        assert!(new.ends_with("\n]\nlights = \"scene-06\"\n"), "{new}");
        let bare = "number = 9\ntitle = \"x\"\nbpm = 60\n[[background]]\nnumber = 3\n\
                    loops = [{ file = \"Neon.mov\" }]";
        let last = backgrounds(bare, &[with(neon(3), "scene-06")]).unwrap();
        assert_eq!(last, format!("{bare}\nlights = \"scene-06\""));
        // A remark about the scene is not lost with it.
        let told = written.replace("\"scene-06\"\n", "\"scene-06\"  # warm\n");
        let gone = backgrounds(&told, &[with(snow(0.5), "scene-01"), neon(3)]);
        assert_eq!(gone, Err(Refused::Backgrounds));
    }

    #[test]
    fn a_new_one_goes_to_the_end_and_one_goes_away() {
        let written = backgrounds(SONG, &[snow(0.5), neon(3), neon(2)]).unwrap();
        let new = "\n\n[[background]]\nnumber = 2\nloops = [\n    { file = \"Neon.mov\" },\n]\n";
        assert_eq!(written, format!("{SONG}{new}"));
        let without = backgrounds(&written, &[snow(0.5), neon(3)]).unwrap();
        assert_eq!(without, format!("{SONG}\n\n"));
        // An empty song gets its first one.
        let bare = "number = 9\ntitle = \"x\"\nbpm = 60\n";
        let first = backgrounds(bare, &[neon(1)]).unwrap();
        assert_eq!(
            first,
            format!(
                "{bare}\n[[background]]\nnumber = 1\nloops = [\n    \
                                   {{ file = \"Neon.mov\" }},\n]\n"
            )
        );
        assert_eq!(backgrounds(&first, &[]).unwrap(), format!("{bare}\n"));
        // Of two in the middle, the remarks of the others stay.
        let two = "# a\n[[background]]\nnumber = 1\nloops = [{ file = \"A.mov\" }]\n# b\n\
                   [[background]]\nnumber = 2\nloops = [{ file = \"B.mov\" }]\n\n# c\n";
        let two = format!("{bare}{two}");
        let one = |file: &str, number| api::Background {
            number,
            loops: vec![lit(file, api::Over::Add, 1.0)],
            lights: None,
        };
        let second = backgrounds(&two, &[one("B.mov", 2)]).unwrap();
        let expected =
            "# a\n# b\n[[background]]\nnumber = 2\nloops = [{ file = \"B.mov\" }]\n\n# c\n";
        assert_eq!(second, format!("{bare}{expected}"));
        let first = backgrounds(&two, &[one("A.mov", 1)]).unwrap();
        let expected =
            "# a\n[[background]]\nnumber = 1\nloops = [{ file = \"A.mov\" }]\n# b\n# c\n";
        assert_eq!(first, format!("{bare}{expected}"));
    }

    #[test]
    fn a_file_of_windows_keeps_its_line_ends() {
        let song = SONG.replace('\n', "\r\n");
        let written = backgrounds(&song, &[snow(0.25), neon(3), neon(2)]).unwrap();
        assert_eq!(
            written.matches('\n').count(),
            written.matches("\r\n").count()
        );
        assert!(written.contains("strength = 0.25 },\r\n]"), "{written}");
        let fewer = backgrounds(&written, &[snow(0.25), neon(3)]).unwrap();
        assert!(!fewer.contains("number = 2"));
    }

    #[test]
    fn a_remark_that_would_go_and_an_unusual_file_are_left_alone() {
        // The remark `loud` stands inside of what would be written anew.
        let other = api::Background {
            loops: vec![lit("Snow.mov", api::Over::Add, 1.0)],
            ..neon(3)
        };
        for now in [vec![snow(0.5), other], vec![snow(0.5)]] {
            assert_eq!(backgrounds(SONG, &now), Err(Refused::Backgrounds));
        }
        let bare = "number = 9\ntitle = \"x\"\nbpm = 60\n";
        for unusual in [
            "background = [{ number = 3, loops = [{ file = \"Dots.mov\" }] }]\n",
            "[[background]]\nnumber = 3\n[[background.loops]]\nfile = \"Dots.mov\"\n",
        ] {
            let text = format!("{bare}{unusual}");
            for now in [vec![neon(3)], vec![]] {
                let refused = backgrounds(&text, &now);
                assert_eq!(refused, Err(Refused::Backgrounds), "{unusual}");
            }
        }
    }

    #[test]
    fn what_is_wrong_with_a_background_is_told() {
        let bad = |loops: Vec<api::Lit>| api::Background {
            number: 1,
            loops,
            lights: None,
        };
        let of = |file: &str, strength| lit(file, api::Over::Add, strength);
        for (now, expected) in [
            (vec![bad(vec![])], "background 1: it needs one to 4 loops"),
            (
                vec![bad(vec![of("../Snow.mov", 1.0)])],
                "\"../Snow.mov\" is not the name of a file",
            ),
            (vec![bad(vec![of("Snow.mov", 1.5)])], "the strength 1.5 of"),
            (vec![neon(4), neon(4)], "this number is used twice"),
        ] {
            let refused = backgrounds(SONG, &now).unwrap_err().to_string();
            assert!(refused.contains(expected), "{expected}: {refused}");
        }
    }
}
