//! Notes in a text file: written while they arrive, or by hand for a preview without Ableton.
//!
//! ```text
//! # A line is a time and a note; what follows # is a remark.
//! 0       deck 6      # the song in deck 6
//! 4.5     main 1      # phrase 1 of the main track, 4.5 seconds after the start
//! 1:07.5  second 2    # after a minute and 7.5 seconds
//! ```
//!
//! wall-songs itself writes the full date and time and the note as it came:
//! `2026-12-22T18:02:11.1045123Z 12 4 100  # deck 6` (channel, number, velocity; velocity 0 is a
//! released key). Both ways of writing a note can be used with both kinds of time, but one file
//! has one kind of time. A file with dates starts at its first note.

use crate::cues::Cue;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use ws_midi::Note;
use ws_model::Track;

/// Notes with their times from the start, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording(pub Vec<(Duration, Note)>);

impl Recording {
    pub fn read(path: &Path) -> Result<Recording, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string());
        text.and_then(|text| Recording::parse(&text))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Recording, String> {
        let mut notes: Vec<(Duration, Note)> = Vec::new();
        let mut first = None;
        for (i, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or_default();
            let mut words = line.split_whitespace();
            let Some(time) = words.next() else { continue };
            let rest: Vec<&str> = words.collect();
            let entry = Time::parse(time).and_then(|time| {
                let at = time.since(*first.get_or_insert(time))?;
                if notes.last().is_some_and(|(before, _)| at < *before) {
                    return Err("this is earlier than the line before".into());
                }
                Ok((at, note(&rest)?))
            });
            notes.push(entry.map_err(|e| format!("line {}: {e}", i + 1))?);
        }
        Ok(Recording(notes))
    }
}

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

    /// The time from the start of a file whose first line has the time `first`.
    fn since(self, first: Time) -> Result<Duration, String> {
        match (self, first) {
            (Time::FromStart(time), Time::FromStart(_)) => Ok(time),
            (Time::Date(date), Time::Date(first)) => (date - first)
                .try_into()
                .map_err(|_| "this is earlier than the first line".into()),
            _ => Err("dates and times from the start cannot be mixed in one file".into()),
        }
    }
}

/// `deck 6`, `main 1`, `second 2`, or channel, number and velocity.
fn note(words: &[&str]) -> Result<Note, String> {
    let wrong = || {
        let written = words.join(" ");
        format!(
            "{written:?} is not a note; it is `deck 6`, `main 1`, `second 2` \
             or `channel number velocity`"
        )
    };
    let number = |text: &str, range: std::ops::RangeInclusive<u8>| {
        let number = text.parse::<u8>().ok().filter(|n| range.contains(n));
        number.ok_or_else(wrong)
    };
    match words {
        [what, which] => {
            let which = which.parse::<u16>().map_err(|_| wrong())?;
            let cue = match *what {
                "deck" => Cue::Deck(which),
                "main" => Cue::Phrase(Track::Main, which),
                "second" => Cue::Phrase(Track::Second, which),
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

/// The date and the note of a line that wall-songs wrote itself; `None` for any other.
pub fn dated(line: &str) -> Option<(SystemTime, Note)> {
    let mut words = line.split('#').next()?.split_whitespace();
    let Ok(Time::Date(date)) = Time::parse(words.next()?) else {
        return None;
    };
    let rest: Vec<&str> = words.collect();
    Some((date.into(), note(&rest).ok()?))
}

/// The line of a note that arrived.
pub fn line(time: &str, note: &Note) -> String {
    let Note {
        channel,
        number,
        velocity,
    } = note;
    match Cue::of(note) {
        Some(cue) => format!("{time} {channel} {number} {velocity}  # {cue}\n"),
        None => format!("{time} {channel} {number} {velocity}\n"),
    }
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
        let Recording(notes) = Recording::parse(text).unwrap();
        let cue = |note| Cue::of(&note).unwrap().to_string();
        notes.into_iter().map(|(at, n)| (at, cue(n))).collect()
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
            note(13, 5, 64),
        ];
        let first = start + MS(7);
        let mut text = String::new();
        for (time, note) in times.into_iter().zip(&notes) {
            // A computer whose clock is right: it shows the same as the steady one.
            let at = first + time;
            let right = clock.set.1 + (at - clock.set.0);
            text += &line(&clock.date(at, || right), note);
        }
        let expected = times.into_iter().zip(notes).collect();
        assert_eq!(Recording::parse(&text), Ok(Recording(expected)), "{text}");
        assert!(text.contains(" 12 4 100  # deck 6\n"), "{text}");
        assert!(text.ends_with(" 13 5 64\n"), "it means nothing: {text}");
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
        ] {
            let error = Recording::parse(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
        assert_eq!(Recording::parse("# nothing\n"), Ok(Recording(Vec::new())));
        let error = Recording::read(Path::new("/nowhere/notes.txt")).unwrap_err();
        assert!(error.contains("notes.txt"), "{error}");
    }
}
