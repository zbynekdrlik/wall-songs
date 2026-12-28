//! What arrived, in a text file: written while it arrives, or by hand for a preview without
//! Ableton and Presenter.
//!
//! ```text
//! # A line is a time and a note; what follows # is a remark.
//! 0       deck 6      # the song in deck 6
//! 4.5     main 1      # phrase 1 of the main track, 4.5 seconds after the start
//! 1:07.5  second 2    # after a minute and 7.5 seconds
//! 1:20    text 20 Radujme sa!\nVeseľme sa!
//! 1:30    text 20
//! ```
//!
//! The last two are slides of Presenter: the song and its text up to the end of the line, `\n`
//! starts a new line and `\\` is a `\`. Without a text nothing is on. A word instead of the number
//! is a presentation that is not a song of the band, `text -` is none at all.
//!
//! `at 143 452.5 127` says where AbleSet is: the song, the beat since its start and the beats a
//! minute with which it goes on. `at -` is when nothing plays.
//!
//! What the operator does on the page `/live` begins with `tap`: `tap main 3`, `tap second 2` and
//! `tap text 163 Radujme sa!` start a phrase or a slide, `tap source notes` and `tap source
//! presenter` say where the song has its text from, `tap off` and `tap on` are for the text,
//! `tap black on` and `tap black off` for the black picture, `tap type all Silno` and `tap type
//! 163 Silno` for the type of animation (`-` instead of the name: as it was prepared).
//!
//! wall-songs itself writes the full date and time and the note as it came:
//! `2026-12-22T18:02:11.1045123Z 12 4 100  # deck 6` (channel, number, velocity; velocity 0 is a
//! released key). Both ways of writing a note can be used with both kinds of time, but one file
//! has one kind of time. A file with dates starts at its first note. `# start` is where wall-songs
//! itself started.

use crate::choices::Choose;
use crate::cues::Cue;
use crate::input::{Input, Tap};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use tracing::warn;
use ws_api::Source;
use ws_midi::Note;
use ws_model::Track;
use ws_rig::ableset::Place;
use ws_rig::presenter::{Page, Presentation, Slide};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recording {
    /// Notes and slides with their times from the start, in order.
    pub list: Vec<(Duration, Input)>,
    /// The presentations of the slides, made of what is on in the file.
    pub texts: Vec<Arc<Presentation>>,
}

impl Recording {
    pub fn read(path: &Path) -> Result<Recording, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string());
        text.and_then(|text| Recording::parse(&text))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Recording, String> {
        let mut list: Vec<(Duration, Input)> = Vec::new();
        let mut texts = Vec::new();
        let mut first = None;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            let (time, what) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            if time.is_empty() || time.starts_with('#') {
                continue;
            }
            let before = list.last().map(|(before, _)| *before).unwrap_or_default();
            let entry = Time::parse(time).and_then(|time| {
                let at = time.since(*first.get_or_insert(time), before)?;
                Ok((at, input(what, &mut texts)?))
            });
            list.push(entry.map_err(|e| format!("line {}: {e}", i + 1))?);
        }
        let texts = texts.into_iter().map(Arc::new).collect();
        Ok(Recording { list, texts })
    }
}

/// The first word and the rest, without the spaces around them.
fn word(written: &str) -> (&str, &str) {
    let written = written.trim();
    let (word, rest) = written
        .split_once(char::is_whitespace)
        .unwrap_or((written, ""));
    (word, rest.trim())
}

/// What follows the time in a line.
fn input(written: &str, texts: &mut Vec<Presentation>) -> Result<Input, String> {
    Ok(match word(written) {
        ("text", text) => Input::Slide(slide(text, texts)?),
        ("tap", what) => Input::Tap(tap(what, texts)?),
        ("at", "?") => Input::Away,
        ("at", place) => Input::Place(self::place(place)?),
        _ => Input::Note(note(written)?),
    })
}

/// What follows the word `at`.
fn place(written: &str) -> Result<Option<Place>, String> {
    let plain = written.split('#').next().unwrap_or_default();
    let words: Vec<&str> = plain.split_whitespace().collect();
    let place = match words[..] {
        ["-"] => Some(None),
        [song, beat, bpm] => number(song, beat, bpm).map(Some),
        _ => None,
    };
    fn number(song: &str, beat: &str, bpm: &str) -> Option<Place> {
        let finite = |written: &str| written.parse().ok().filter(|n: &f64| n.is_finite());
        Some(Place {
            song: song.parse().ok()?,
            beat: finite(beat)?,
            bpm: finite(bpm)?,
        })
    }
    place.ok_or_else(|| format!("{written:?} is not a place; see docs/notes.md"))
}

/// What follows the word `tap`.
fn tap(written: &str, texts: &mut Vec<Presentation>) -> Result<Tap, String> {
    let wrong = || format!("{written:?} is not a tap; see docs/notes.md");
    // Only the text of a slide can have a # of its own.
    let plain = || word(written.split('#').next().unwrap_or_default());
    let tap = match word(written) {
        ("text", text) => Tap::Slide(slide(text, texts)?),
        ("type", choice) => {
            let (song, name) = word(choice);
            if name.is_empty() {
                return Err(wrong());
            }
            Tap::Type(Choose {
                song: (song != "all").then(|| song.into()),
                name: (name != "-").then(|| name.into()),
            })
        }
        _ => match plain() {
            ("source", "notes") => Tap::Source(Source::Notes),
            ("source", "presenter") => Tap::Source(Source::Presenter),
            ("off", "") => Tap::Hide(true),
            ("on", "") => Tap::Hide(false),
            ("black", "on") => Tap::Black(true),
            ("black", "off") => Tap::Black(false),
            (name, number) => {
                let track = Track::ALL.into_iter().find(|track| track.name() == name);
                let number = number.parse().map_err(|_| wrong())?;
                Tap::Phrase(track.ok_or_else(wrong)?, number)
            }
        },
    };
    Ok(tap)
}

/// The song and the text of a slide. Its presentation gets it as one more page.
fn slide(written: &str, texts: &mut Vec<Presentation>) -> Result<Slide, String> {
    let (song, text) = word(written);
    let text = unescape(text);
    if song.is_empty() || (song == "-" && !text.is_empty()) {
        return Err("a text belongs to a song: `text 20 Radujme sa!`".into());
    }
    if song == "-" {
        return Ok(Slide::default());
    }
    let number = song.parse::<u16>().ok();
    let id = number.map_or_else(|| song.to_string(), |number| number.to_string());
    let known = texts.iter().position(|known| known.id == id);
    let known = known.unwrap_or_else(|| {
        texts.push(Presentation {
            id: id.clone(),
            name: format!("{song} (záznam)"),
            number,
            ..Presentation::default()
        });
        texts.len() - 1
    });
    let pages = &mut texts[known].pages;
    let page = (!text.is_empty()).then(|| (pages.len() + 1).to_string());
    if let Some(page) = &page {
        pages.push(Page {
            id: page.clone(),
            text: text.clone(),
        });
    }
    Ok(Slide {
        presentation: Some(id),
        library: None,
        number,
        id: page,
        text,
    })
}

fn escape(text: &str) -> String {
    text.replace('\\', r"\\").replace('\n', r"\n")
}

fn unescape(text: &str) -> String {
    let mut parts = text.split(r"\\").map(|part| part.replace(r"\n", "\n"));
    let first = parts.next().unwrap_or_default();
    parts.fold(first, |text, part| text + "\\" + &part)
}

/// What wall-songs writes comes on several ways, and two lines can cross. They came together then.
const CROSSED: time::Duration = time::Duration::milliseconds(100);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Time {
    Date(OffsetDateTime),
    FromStart(Duration),
}

impl Time {
    fn parse(text: &str) -> Result<Time, String> {
        let wrong = || format!("{text:?} is not a time");
        if text.contains('T') {
            let date = OffsetDateTime::parse(text, &Rfc3339).map_err(|_| wrong())?;
            return Ok(Time::Date(date));
        }
        let (minutes, seconds) = match text.split_once(':') {
            Some((minutes, seconds)) => (minutes.parse::<u32>().map_err(|_| wrong())?, seconds),
            None => (0, text),
        };
        let seconds: f64 = seconds.parse().map_err(|_| wrong())?;
        if text.contains(':') && seconds >= 60.0 {
            return Err(wrong());
        }
        Duration::try_from_secs_f64(f64::from(minutes) * 60.0 + seconds)
            .map(Time::FromStart)
            .map_err(|_| wrong())
    }

    /// The time from the start of a file whose first line has the time `first`. The line before
    /// this one has the time `before`.
    fn since(self, first: Time, before: Duration) -> Result<Duration, String> {
        let earlier = || String::from("this is earlier than the line before");
        match (self, first) {
            (Time::FromStart(time), Time::FromStart(_)) => {
                (time >= before).then_some(time).ok_or_else(earlier)
            }
            (Time::Date(date), Time::Date(first)) => {
                let since = date - first;
                let back = before - since;
                if back > CROSSED {
                    return Err(earlier());
                }
                Ok(Duration::try_from(since).unwrap_or_default().max(before))
            }
            _ => Err("dates and times from the start cannot be mixed in one file".into()),
        }
    }
}

/// `deck 6`, `main 1`, `second 2`, or channel, number and velocity; then perhaps a remark.
fn note(written: &str) -> Result<Note, String> {
    let written = written.split('#').next().unwrap_or_default();
    let words: Vec<&str> = written.split_whitespace().collect();
    let wrong = || {
        let written = words.join(" ");
        format!(
            "{written:?} is not a note; it is `deck 6`, `main 1`, `second 2`, \
             `background 1`, `channel number velocity` or `text 20 …`"
        )
    };
    let number = |text: &str, range: std::ops::RangeInclusive<u8>| {
        let number = text.parse::<u8>().ok().filter(|n| range.contains(n));
        number.ok_or_else(wrong)
    };
    match words[..] {
        [what, which] => {
            let which = which.parse::<u16>().map_err(|_| wrong())?;
            let cue = match what {
                "deck" => Cue::Deck(which),
                "main" => Cue::Phrase(Track::Main, which),
                "second" => Cue::Phrase(Track::Second, which),
                "background" => Cue::Background(which),
                _ => return Err(wrong()),
            };
            cue.note()
                .ok_or_else(|| format!("no note of Ableton means `{cue}`"))
        }
        [channel, key, velocity] => Ok(Note {
            channel: number(channel, 1..=16)?,
            number: number(key, 0..=127)?,
            velocity: number(velocity, 0..=127)?,
        }),
        _ => Err(wrong()),
    }
}

fn text_line(slide: &Slide) -> String {
    let song = match (&slide.presentation, slide.number) {
        (None, _) => "-".into(),
        (Some(_), Some(number)) => number.to_string(),
        (Some(id), None) => id.clone(),
    };
    let line = format!("text {song} {}", escape(&slide.text));
    line.trim_end().into()
}

fn tap_line(tap: &Tap) -> String {
    let written = |on: bool| if on { "on" } else { "off" };
    match tap {
        Tap::Phrase(track, number) => format!("{} {number}", track.name()),
        Tap::Slide(slide) => text_line(slide),
        Tap::Source(Source::Notes) => "source notes".into(),
        Tap::Source(Source::Presenter) => "source presenter".into(),
        Tap::Hide(hide) => written(!hide).into(),
        Tap::Black(black) => format!("black {}", written(*black)),
        Tap::Type(Choose { song, name }) => {
            let song = song.as_deref().unwrap_or("all");
            format!("type {song} {}", name.as_deref().unwrap_or("-"))
        }
    }
}

/// What a line that wall-songs wrote itself says, and when that arrived; `None` for any other.
pub(crate) fn dated(line: &str, texts: &mut Vec<Presentation>) -> Option<(SystemTime, Input)> {
    let (time, what) = word(line);
    let Ok(Time::Date(date)) = Time::parse(time) else {
        return None;
    };
    Some((date.into(), input(what, texts).ok()?))
}

pub const DAY: Duration = Duration::from_hours(24);

/// The line that wall-songs writes when it starts, a remark for everything that plays the file.
pub const START: &str = "# start";

/// What wall-songs wrote itself.
#[derive(Default)]
pub struct Kept {
    /// In order.
    pub list: Vec<(SystemTime, Input)>,
    /// The presentations of the slides.
    pub texts: Vec<Presentation>,
    /// Where it started: before these places of the list.
    pub starts: Vec<usize>,
}

/// What wall-songs wrote in `root` on the days of these two moments and on those between them. A
/// line that cannot be read is left out: the end of the program may have cut it.
pub fn kept(root: &Path, from: SystemTime, to: SystemTime) -> Kept {
    let mut kept = Kept::default();
    let day = |at: SystemTime| OffsetDateTime::from(at).date();
    let mut now = Some(day(from));
    while let Some(day) = now.filter(|now| *now <= day(to)) {
        let file = root.join("logs").join(format!("notes.{day}.txt"));
        let bytes = crate::files::read(&file).unwrap_or_else(|e| {
            warn!(file = %file.display(), error = %e, "what was on is not known");
            None
        });
        // The last letter can be cut too.
        for line in String::from_utf8_lossy(&bytes.unwrap_or_default()).lines() {
            if line == START {
                kept.starts.push(kept.list.len());
            }
            kept.list.extend(dated(line, &mut kept.texts));
        }
        now = day.next_day();
    }
    kept
}

/// The line of something that arrived; `None` for what is not on by itself.
pub fn line(time: &str, input: &Input) -> Option<String> {
    let line = match input {
        Input::Note(note) => {
            let Note {
                channel,
                number,
                velocity,
            } = note;
            match Cue::of(note) {
                Some(cue) => format!("{time} {channel} {number} {velocity}  # {cue}"),
                None => format!("{time} {channel} {number} {velocity}"),
            }
        }
        Input::Slide(slide) => format!("{time} {}", text_line(slide)),
        Input::Place(None) => format!("{time} at -"),
        Input::Away => format!("{time} at ?"),
        Input::Place(Some(Place { song, beat, bpm })) => {
            format!("{time} at {song} {beat:.2} {bpm}")
        }
        Input::Tap(tap) => format!("{time} tap {}", tap_line(tap)),
        Input::Live(_) | Input::Ahead(_) => return None,
    };
    Some(line + "\n")
}

/// After such a pause the clock may be set again without disturbing the times within a song.
const PAUSE: Duration = Duration::from_secs(60);

/// The date and time of a note. The times between notes are those of the steady clock, exactly;
/// the clock of the computer may be corrected in the middle of a song. In a long pause it is
/// asked again, so the recording and the log do not drift apart over weeks.
pub struct Clock {
    set: (Instant, SystemTime),
    last: Instant,
}

impl Clock {
    pub fn start(at: Instant, date: SystemTime) -> Clock {
        Clock {
            set: (at, date),
            last: at,
        }
    }

    /// The date of `at`; `now` asks the clock of the computer for the same moment.
    pub fn date(&mut self, at: Instant, now: impl FnOnce() -> SystemTime) -> String {
        if at.saturating_duration_since(self.last) >= PAUSE {
            self.set = (at, now());
        }
        self.last = at;
        let (set, date) = self.set;
        let date = OffsetDateTime::from(date + at.saturating_duration_since(set));
        // Only a year over 9999 cannot be written.
        date.format(&Rfc3339).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn cues(text: &str) -> Vec<(Duration, String)> {
        let cue = |input| match input {
            Input::Note(note) => Cue::of(&note).unwrap().to_string(),
            other => panic!("not a note: {other:?}"),
        };
        let list = Recording::parse(text).unwrap().list;
        list.into_iter().map(|(at, n)| (at, cue(n))).collect()
    }

    /// A power failure can end it in the middle of a letter.
    #[test]
    fn a_cut_letter_takes_only_its_line_along() {
        let folder = crate::testing::Folder::new("cut-letter");
        let file = folder.write("logs/notes.2026-12-22.txt", "");
        let mut bytes =
            b"2026-12-22T19:00:00Z 12 4 100\n2026-12-22T19:00:01Z text 163 Vese\xc4".to_vec();
        bytes.extend(b"\n# start\n2026-12-22T19:05:00Z 14 1 100\n");
        std::fs::write(file, bytes).unwrap();
        let (now, _) = dated("2026-12-22T19:06:00Z 1 1 1", &mut Vec::new()).unwrap();
        let kept = kept(&folder.0, now, now);
        let notes = kept
            .list
            .iter()
            .filter(|(_, input)| matches!(input, Input::Note(_)));
        assert_eq!((notes.count(), kept.starts), (2, vec![2]));
    }

    #[test]
    fn a_file_can_be_written_by_hand() {
        let text = "# a song\n\n0 deck 6 # its deck\n4.5  main 1\n  59.999\tsecond 128\n\
                    1:07.5 deck 229\n61:00 main 2";
        assert_eq!(
            cues(text),
            [
                (MS(0), "deck 6".into()),
                (MS(4_500), "main 1".into()),
                (MS(59_999), "second 128".into()),
                (MS(67_500), "deck 229".into()),
                (MS(3_660_000), "main 2".into()),
            ]
        );
        assert_eq!(
            cues("2 main 1")[0].0,
            MS(2000),
            "the pause before it counts"
        );
    }

    /// Notes, slides and places come on threads of their own, so two of them can be written in
    /// the other order than they came.
    #[test]
    fn recorded_lines_that_crossed_are_read() {
        let line =
            |micros: u32, note: u8| format!("2026-12-22T18:00:00.{micros:06}Z 14 {note} 100");
        let text = [line(500, 0), line(480, 1), line(900, 2), line(899, 3)].join("\n");
        let list = Recording::parse(&text).unwrap().list;
        let times: Vec<_> = list.iter().map(|(at, _)| at.as_micros()).collect();
        assert_eq!(times, [0, 0, 400, 400]);
        let most = [line(0, 0), line(500_000, 1), line(400_000, 2)].join("\n");
        assert_eq!(Recording::parse(&most).unwrap().list.len(), 3);
        let much = [line(0, 0), line(500_000, 1), line(399_999, 2)].join("\n");
        let error = Recording::parse(&much).unwrap_err();
        assert!(error.starts_with("line 3: "), "{error}");
        assert!(
            Recording::parse("1 main 1\n0.9999 main 2").is_err(),
            "written by hand"
        );
    }

    #[test]
    fn the_sample_file_is_a_whole_run() {
        let sample = cues(include_str!("../../../assets/sample/notes.txt"));
        assert_eq!(sample[0], (MS(0), "deck 6".into()));
        assert!(sample.len() > 3);
    }

    #[test]
    fn what_was_written_is_read_back_exactly() {
        let start = Instant::now();
        let mut clock = Clock::start(start, SystemTime::now());
        let note = |channel, number, velocity| Note {
            channel,
            number,
            velocity,
        };
        // The date starts with the first note, wherever the service was started.
        // The clock of Windows counts in steps of 100 nanoseconds.
        let steps = [0, 1, 1_234_567, 590_000_001, 2_000_000_000];
        let times = steps.map(|steps| Duration::from_nanos(100 * steps));
        let notes = [
            note(12, 4, 100),
            note(14, 0, 1),
            note(14, 0, 0),
            note(9, 127, 127),
            note(15, 5, 64),
        ];
        let first = start + MS(7);
        let mut text = String::new();
        for (time, note) in times.into_iter().zip(&notes) {
            // A computer whose clock is right: it shows the same as the steady one.
            let at = first + time;
            let right = clock.set.1 + (at - clock.set.0);
            text += &line(&clock.date(at, || right), &Input::Note(*note)).unwrap();
        }
        let expected: Vec<_> = times.into_iter().zip(notes.map(Input::Note)).collect();
        assert_eq!(Recording::parse(&text).unwrap().list, expected, "{text}");
        assert!(text.contains(" 12 4 100  # deck 6\n"), "{text}");
        assert!(text.ends_with(" 15 5 64\n"), "it means nothing: {text}");
    }

    #[test]
    fn slides_are_written_and_read_with_their_texts() {
        let slide = |song: &str, number, page: Option<&str>, text: &str| {
            Input::Slide(Slide {
                presentation: Some(song.into()),
                library: None,
                number,
                id: page.map(String::from),
                text: text.into(),
            })
        };
        let lines = r"
            0    text 020 Nám, nám\nnarodil sa # 1
            1    text 20
            2    text 20  Haj \\ haj \\n
            3    text oznam Radujme sa!
            4    text 20 Nám, nám\nnarodil sa # 1
            5    text -";
        let read = Recording::parse(lines).unwrap();
        // A # belongs to the text here.
        let first = "Nám, nám\nnarodil sa # 1";
        let expected = [
            slide("20", Some(20), Some("1"), first),
            slide("20", Some(20), None, ""),
            slide("20", Some(20), Some("2"), r"Haj \ haj \n"),
            slide("oznam", None, Some("1"), "Radujme sa!"),
            slide("20", Some(20), Some("3"), first),
            Input::Slide(Slide::default()),
        ];
        let list: Vec<_> = read.list.iter().map(|(_, input)| input.clone()).collect();
        assert_eq!(list, expected);
        let texts = |i: usize| {
            let pages = read.texts[i].pages.iter();
            pages.map(|page| &*page.text).collect::<Vec<_>>()
        };
        assert_eq!(texts(0), [first, r"Haj \ haj \n", first]);
        assert_eq!(texts(1), ["Radujme sa!"]);
        let numbers: Vec<_> = read.texts.iter().map(|text| text.number).collect();
        assert_eq!(numbers, [Some(20), None]);

        // Written while they arrive, they are read back the same.
        let written: String = (0..)
            .zip(&list)
            .map(|(s, input)| line(&s.to_string(), input).unwrap())
            .collect();
        assert_eq!(Recording::parse(&written).unwrap().list, read.list);
        assert_eq!(line("0", &Input::Ahead(Vec::new())), None);
    }

    #[test]
    fn taps_are_written_and_read() {
        let lines = "\
            0 tap main 3 # by hand\n\
            1 tap second 128\n\
            2 tap text 163 Radujme sa!\\nVeseľme sa! # 1\n\
            3 tap source presenter\n\
            4 tap source notes\n\
            5 tap off\n\
            6 tap on\n\
            7 tap black on\n\
            8 tap black off\n\
            9 tap type all Slovo po slove\n\
            10 tap type 163 -\n\
            11 tap type oznam Silno\n";
        let read = Recording::parse(lines).unwrap();
        let choose = |song: Option<&str>, name: Option<&str>| {
            Tap::Type(Choose {
                song: song.map(String::from),
                name: name.map(String::from),
            })
        };
        let slide = Slide {
            presentation: Some("163".into()),
            number: Some(163),
            id: Some("1".into()),
            text: "Radujme sa!\nVeseľme sa! # 1".into(),
            ..Slide::default()
        };
        let expected = [
            Tap::Phrase(Track::Main, 3),
            Tap::Phrase(Track::Second, 128),
            Tap::Slide(slide.clone()),
            Tap::Source(Source::Presenter),
            Tap::Source(Source::Notes),
            Tap::Hide(true),
            Tap::Hide(false),
            Tap::Black(true),
            Tap::Black(false),
            choose(None, Some("Slovo po slove")),
            choose(Some("163"), None),
            choose(Some("oznam"), Some("Silno")),
        ];
        let expected: Vec<_> = expected.into_iter().map(Input::Tap).collect();
        let list: Vec<_> = read.list.iter().map(|(_, input)| input.clone()).collect();
        assert_eq!(list, expected);
        assert_eq!(read.texts[0].pages[0].text, slide.text);
        let written: String = (0..)
            .zip(&list)
            .map(|(s, input)| line(&s.to_string(), input).unwrap())
            .collect();
        assert_eq!(written, lines.replace(" # by hand", ""));
    }

    #[test]
    fn the_clock_is_set_again_only_in_a_long_pause() {
        let start = Instant::now();
        let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let mut clock = Clock::start(start, date);
        // The clock of the computer was put forward by an hour.
        let mut at = |ms| {
            let now = date + MS(ms) + Duration::from_secs(3600);
            clock.date(start + MS(ms), || now)
        };
        assert_eq!(at(1_500), "2001-09-09T01:46:41.5Z");
        assert_eq!(at(61_499), "2001-09-09T01:47:41.499Z", "within a song");
        assert_eq!(at(121_499), "2001-09-09T02:48:41.499Z", "after a pause");
        assert_eq!(at(121_500), "2001-09-09T02:48:41.5Z");
    }

    #[test]
    fn a_mistake_is_told_with_its_line() {
        for (text, reason) in [
            ("0 deck 6\nsoon main 1", "line 2: \"soon\" is not a time"),
            ("0 deck 6\n\n3 main 1\n2 main 2", "line 4: this is earlier"),
            ("1:60 main 1", "\"1:60\" is not a time"),
            ("-1 main 1", "\"-1\" is not a time"),
            ("nan main 1", "\"nan\" is not a time"),
            ("2026-13-01T00:00:00Z main 1", "is not a time"),
            ("0 main 1\n2026-12-22T18:00:00Z main 1", "cannot be mixed"),
            (
                "2026-12-22T18:00:01Z main 1\n2026-12-22T18:00:00Z main 1",
                "line 2: this is earlier",
            ),
            ("0", "is not a note"),
            ("0 third 1", "\"third 1\" is not a note"),
            ("0 tap", "\"\" is not a tap"),
            ("0 tap third 1", "\"third 1\" is not a tap"),
            ("0 tap main x", "is not a tap"),
            ("0 tap type Silno", "\"type Silno\" is not a tap"),
            ("0 tap black", "is not a tap"),
            ("0 tap text", "a text belongs to a song"),
            ("0 main one", "is not a note"),
            ("0 main 0", "no note of Ableton means `main 0`"),
            ("0 second 129", "no note of Ableton means `second 129`"),
            ("0 deck 1", "no note of Ableton means `deck 1`"),
            ("0 deck 230", "no note of Ableton means `deck 230`"),
            ("0 0 1 100", "is not a note"),
            ("0 17 1 100", "is not a note"),
            ("0 1 128 100", "is not a note"),
            ("0 1 1 128", "is not a note"),
            ("0 1 1 1 1", "is not a note"),
            ("0 text", "a text belongs to a song"),
            ("0 text - Haj", "a text belongs to a song"),
            ("0 texts 20 Haj", "is not a note"),
        ] {
            let error = Recording::parse(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
        assert_eq!(Recording::parse("# nothing\n"), Ok(Recording::default()));
        let error = Recording::read(Path::new("/nowhere/notes.txt")).unwrap_err();
        assert!(error.contains("notes.txt"), "{error}");
    }

    #[test]
    fn a_place_is_written_and_read() {
        let text = "0 at 143 452.5 127  # the last chorus\n1.5 at -\n2 at 20 0 104.5";
        let place = |song, beat, bpm| Some(Place { song, beat, bpm });
        let expected = [place(143, 452.5, 127.0), None, place(20, 0.0, 104.5)];
        let read = Recording::parse(text).unwrap().list;
        let read: Vec<_> = read.into_iter().map(|(_, input)| input).collect();
        assert_eq!(read, expected.map(Input::Place));
        assert_eq!(line("7", &read[0]).unwrap(), "7 at 143 452.50 127\n");
        assert_eq!(line("7", &read[1]).unwrap(), "7 at -\n");
        // Nobody knows it.
        let away = Recording::parse("7 at ?").unwrap().list;
        assert_eq!(away[0].1, Input::Away);
        assert_eq!(line("7", &away[0].1).unwrap(), "7 at ?\n");
        for wrong in [
            "",
            "143",
            "143 1",
            "143 1 2 3",
            "x 1 2",
            "143 inf 2",
            "143 1 nan",
            "- -",
        ] {
            let error = Recording::parse(&format!("0 at {wrong}")).unwrap_err();
            assert!(error.contains("is not a place"), "{error}");
        }
    }
}
