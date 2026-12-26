//! The course of a song in the text of its file. Only a list that is different is written anew; a
//! song without a course gets one at the end of the file.

use super::{Refused, read, remarks};
use toml_edit::{Document, Item};
use ws_api::prepare::course as api;
use ws_model::{Course, Step};

/// So many steps stand on a line.
const ON_A_LINE: usize = 8;

/// The text of a song file with this course instead of its own.
pub fn course(text: &str, now: &api::Course) -> Result<String, Refused> {
    let song = read(text)?;
    let mut wanted = song.clone();
    wanted.course = Course {
        main: steps(&now.main),
        second: steps(&now.second),
        background: steps(&now.background),
    };
    if wanted == song {
        return Ok(text.into());
    }
    let document = Document::parse(text).map_err(|e| e.to_string())?;
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lists = [
        ("main", &song.course.main, &wanted.course.main),
        ("second", &song.course.second, &wanted.course.second),
        (
            "background",
            &song.course.background,
            &wanted.course.background,
        ),
    ];
    let mut done = text.to_string();
    let table = document.get("course").map(|item| {
        // One that is written in a line, `course = { … }`, has no place for new lines.
        let table = item.as_table();
        table.and_then(|table| Some((table, table.span()?)))
    });
    match table {
        None => {
            let start = if done.ends_with('\n') { "" } else { end };
            done += &format!("{start}{end}[course]{end}");
            for (name, _, now) in lists.iter().filter(|(.., now)| !now.is_empty()) {
                done += &format!("{name} = {}{end}", written(now, end));
            }
        }
        Some(table) => {
            let (table, span) = table.ok_or(Refused::Course)?;
            let mut parts = Vec::new();
            for (name, _, now) in lists.iter().filter(|(_, was, now)| was != now) {
                let list = table.get(name).and_then(Item::as_value);
                match list {
                    Some(list) => {
                        let span = list.span().ok_or(Refused::Course)?;
                        parts.push((span, written(now, end)));
                    }
                    // After the line with the name of the table.
                    None => {
                        let head = text[span.start..].find('\n').map(|at| span.start + at + 1);
                        let (at, start) = head.map_or((text.len(), end), |at| (at, ""));
                        let line = format!("{start}{name} = {}{end}", written(now, end));
                        parts.push((at..at, line));
                    }
                }
            }
            // From the end, so that the places before stay what they are.
            parts.sort_by_key(|(span, _)| span.start);
            for (span, new) in parts.into_iter().rev() {
                done.replace_range(span, &new);
            }
        }
    }
    // What is wrong with a course is told in words, not that it is in the file otherwise.
    let after = read(&done)?;
    if after != wanted || remarks(&done) != remarks(text) {
        return Err(Refused::Course);
    }
    Ok(done)
}

fn steps(steps: &[api::Step]) -> Vec<Step> {
    steps.iter().copied().map(Step::from).collect()
}

fn written(steps: &[Step], end: &str) -> String {
    let step = |Step { beat, number }: &Step| format!("[{}, {number}]", super::number(*beat));
    let lines = steps.chunks(ON_A_LINE).map(|steps| {
        let steps: Vec<String> = steps.iter().map(step).collect();
        format!("    {},{end}", steps.join(", "))
    });
    match steps {
        [] => "[]".into(),
        _ => format!("[{end}{}]", lines.collect::<String>()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\n[[main]]\nnumber = 1\n\
        text = \"a\"  # the first\n\n[[main]]\nnumber = 3\ntext = \"b\"\n\n[[background]]\n\
        number = 2\nloops = [{ live = \"rays\" }]\n";

    fn now(main: &[api::Step], background: &[api::Step]) -> api::Course {
        api::Course {
            main: main.to_vec(),
            second: Vec::new(),
            background: background.to_vec(),
        }
    }

    #[test]
    fn a_song_without_a_course_gets_one_at_its_end() {
        let written = course(SONG, &now(&[(0.0, 1), (12.25, 3)], &[(0.0, 2)])).unwrap();
        let expected = format!(
            "{SONG}\n[course]\nmain = [\n    [0, 1], [12.25, 3],\n]\nbackground = [\n    [0, 2],\n]\n"
        );
        assert_eq!(written, expected);
        assert_eq!(
            course(SONG, &now(&[], &[])).unwrap(),
            SONG,
            "nothing is new"
        );
        let bare = SONG.trim_end().replace('\n', "\r\n");
        let written = course(&bare, &now(&[(4.0, 0)], &[])).unwrap();
        let expected = format!("{bare}\r\n\r\n[course]\r\nmain = [\r\n    [4, 0],\r\n]\r\n");
        assert_eq!(written, expected);
    }

    #[test]
    fn only_a_list_that_is_different_is_written_anew() {
        let song = format!(
            "{SONG}\n[course]  # as it is sung\nmain = [[0, 1], [8, 3]]  # both\n# and behind\n\
             background = [[0.50, 2]]\n"
        );
        let same = now(&[(0.0, 1), (8.0, 3)], &[(0.5, 2)]);
        assert_eq!(course(&song, &same).unwrap(), song);
        let moved = now(&[(0.0, 1), (9.5, 3)], &[(0.5, 2)]);
        let expected = song.replace("[[0, 1], [8, 3]]", "[\n    [0, 1], [9.5, 3],\n]");
        assert_eq!(course(&song, &moved).unwrap(), expected);
        let gone = now(&[], &[(1.0, 2)]);
        let expected = song.replace("[[0, 1], [8, 3]]", "[]");
        let expected = expected.replace("[[0.50, 2]]", "[\n    [1, 2],\n]");
        assert_eq!(course(&song, &gone).unwrap(), expected);
    }

    #[test]
    fn a_new_list_stands_under_the_name_of_the_table() {
        let song = format!("{SONG}\n[course]\nmain = [[0, 1]]\n");
        let written = course(&song, &now(&[(0.0, 1)], &[(0.0, 2)])).unwrap();
        let expected = song.replace("[course]\n", "[course]\nbackground = [\n    [0, 2],\n]\n");
        assert_eq!(written, expected);
        let bare = format!("{SONG}\n[course]");
        let written = course(&bare, &now(&[(0.0, 1)], &[])).unwrap();
        assert_eq!(written, format!("{bare}\nmain = [\n    [0, 1],\n]\n"));
    }

    #[test]
    fn eight_steps_stand_on_a_line() {
        let steps: Vec<api::Step> = (0..9).map(|i| (f64::from(i), 1)).collect();
        let written = course(SONG, &now(&steps, &[])).unwrap();
        let lines = written.lines().filter(|line| line.starts_with("    ["));
        let counts: Vec<_> = lines.map(|line| line.matches('[').count()).collect();
        assert_eq!(counts, [8, 1]);
    }

    #[test]
    fn what_cannot_be_written_is_refused() {
        let wrong = course(SONG, &now(&[(4.0, 1), (2.0, 3)], &[])).unwrap_err();
        let why = "song 900: the course, main at beat 2: the beats have to go up";
        assert_eq!(wrong, Refused::Wrong(why.into()));
        let wrong = course(SONG, &now(&[], &[(0.0, 7)])).unwrap_err();
        let why = "song 900: the course, background at beat 0: the song has no number 7 there";
        assert_eq!(wrong, Refused::Wrong(why.into()));
        let line = SONG.replacen("bpm", "course = { main = [[0, 1]] }\nbpm", 1);
        let steps = now(&[(1.0, 1)], &[]);
        assert_eq!(course(&line, &steps).unwrap_err(), Refused::Course);
        let remark = format!("{SONG}\n[course]\nmain = [\n  [0, 1], # why\n]\n");
        assert_eq!(course(&remark, &steps).unwrap_err(), Refused::Course);
    }
}
