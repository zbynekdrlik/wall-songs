//! When the phrases of a song began, by what wall-songs heard then: it goes through the notes and
//! slides of that time in the same way as when it draws the wall.

use crate::cues::{Began, Cues, Want, What};
use crate::input::{Arrived, Input};
use crate::library::Index;
use crate::words;
use std::time::{Duration, Instant, SystemTime};
use ws_model::{SecondPlace, Song, Track};
use ws_rig::ableset::Place;

/// What began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A phrase by its number, from Ableton or from the operator.
    Phrase(Track, u16),
    /// A slide by its words; an empty one, or one of another song, has none.
    Words(Vec<String>),
}

impl Heard {
    fn track(&self) -> Track {
        match self {
            Heard::Phrase(track, _) => *track,
            Heard::Words(_) => Track::Main,
        }
    }
}

/// A place at which something of the song began.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub what: Heard,
    pub at: SystemTime,
    /// The beat of the song in AbleSet, when AbleSet played it.
    pub beat: Option<f64>,
    /// Seconds of the song up to there.
    pub second: f64,
    /// How much faster the song was played than its file says.
    pub faster: f64,
    /// So many seconds later it had to go; `None` when nothing came after it.
    pub lasts: Option<f64>,
}

/// The same while it is still being followed.
struct Open {
    what: Heard,
    at: Instant,
    place: Option<Place>,
    /// Since when the song was on.
    since: Instant,
    faster: f64,
    until: Option<Instant>,
}

/// Goes through what arrived, up to a moment, and returns everything that began while `song` was
/// on, in the order of the time.
pub fn starts(
    song: &Song,
    index: &Index,
    arrived: Vec<(SystemTime, Input)>,
    until: SystemTime,
) -> Vec<Start> {
    let Some(first) = arrived.first().map(|(at, _)| *at) else {
        return Vec::new();
    };
    let zero = Instant::now();
    let mut cues = Cues::default();
    let mut now = zero;
    let mut since = None;
    let mut all: Vec<Open> = Vec::new();
    for (at, input) in arrived.into_iter().take_while(|(at, _)| *at <= until) {
        // The clock of the PC may have been set back.
        now = now.max(zero + at.duration_since(first).unwrap_or_default());
        cues.push(Arrived { at: now, input });
        cues.advance(now, index);
        let want = cues.want(index);
        if !is_on(&want, song) {
            // Another song sends everything away.
            if since.take().is_some() {
                end(&mut all, now, |_| true);
            }
            continue;
        }
        let since = *since.get_or_insert(now);
        let faster = cues.tempo().map_or(1.0, |t| t.faster_than(song.bpm));
        for Began { what, at, place } in cues.began(&want) {
            let what = heard(&what, song);
            let mut known = all.iter_mut().rev();
            match known.find(|open| open.at == at && open.what == what) {
                // AbleSet tells a little late where it was.
                Some(known) => (known.place, known.faster) = (place, faster),
                None => {
                    end(&mut all, at, |open| goes(open, &what, song));
                    all.push(Open {
                        what,
                        at,
                        place,
                        since,
                        faster,
                        until: None,
                    });
                }
            }
        }
    }
    let date = |at: Instant| first + (at - zero);
    let starts = all.into_iter().map(|open| {
        let place = open.place.filter(|place| place.song == song.number);
        let by_place = place.filter(|place| place.bpm > 0.0);
        let second = by_place.map(|place| place.beat * 60.0 / place.bpm);
        let since = || seconds(open.since, open.at);
        Start {
            at: date(open.at),
            beat: place.map(|place| place.beat),
            second: second.unwrap_or_else(since).max(0.0),
            faster: open.faster,
            lasts: open.until.map(|until| seconds(open.at, until)),
            what: open.what,
        }
    });
    starts.collect()
}

fn is_on(want: &Want, song: &Song) -> bool {
    match want {
        Want::Phrases(number) => *number == song.number,
        Want::Text { number, .. } => *number == Some(song.number),
        Want::Alone | Want::Unknown | Want::Deck(_) => false,
    }
}

fn heard(what: &What, song: &Song) -> Heard {
    match what {
        What::Phrase(track, number) => Heard::Phrase(*track, *number),
        What::Slide(slide) if slide.number == Some(song.number) => {
            Heard::Words(words::of(&slide.text))
        }
        What::Slide(_) => Heard::Words(Vec::new()),
    }
}

/// Whether something that begins sends this one away, as on the wall: what has the same track
/// always does, and one of the other track when both stand in one place and the song has it.
fn goes(open: &Open, new: &Heard, song: &Song) -> bool {
    let has = match new {
        Heard::Phrase(track, number) => song.track(*track).iter().any(|p| p.number == *number),
        Heard::Words(_) => true,
    };
    open.what.track() == new.track() || (song.second_place == SecondPlace::Centre && has)
}

fn end(all: &mut [Open], at: Instant, which: impl Fn(&Open) -> bool) {
    let open = all.iter_mut().filter(|open| open.until.is_none());
    for open in open.filter(|open| which(open)) {
        open.until = Some(at);
    }
}

fn seconds(from: Instant, to: Instant) -> f64 {
    let passed: Duration = to.saturating_duration_since(from);
    passed.as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::Decks;
    use crate::library::{InFile, Key};
    use crate::recording::dated;
    use std::sync::Arc;

    /// 120 beats a minute: a beat is half a second.
    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\
        [[main]]\nnumber = 1\ntext = \"Narodil sa\"\n[[main]]\nnumber = 3\ntext = \"Haj\"\n\
        [[second]]\nnumber = 1\ntext = \"Radujme sa!\"";

    /// Deck 6 is song 900, which has phrases, and deck 7 is 901, which has none.
    fn index() -> Index {
        let file = |number: u16, has_phrases| {
            let key = Key::File(number.to_string().into());
            let backgrounds = Arc::default();
            let file = InFile {
                key,
                has_phrases,
                backgrounds,
            };
            (number, file)
        };
        Index {
            decks: Decks::parse("6 = 900\n7 = 901").unwrap(),
            songs: [file(900, true), file(901, false)].into(),
            ..Index::default()
        }
    }

    fn time(seconds: f64) -> SystemTime {
        let start = ws_wire::file::stamped("2026-12-22T18-00-00.000000Z").unwrap();
        SystemTime::from(start) + Duration::from_secs_f64(seconds)
    }

    /// Lines `SECONDS WHAT`, as wall-songs writes them after 18:00.
    fn starts_of(song: &str, lines: &str, until: f64) -> Vec<Start> {
        let line = |line: &str| {
            let (seconds, what) = line.trim().split_once(' ').unwrap();
            let at = time::OffsetDateTime::from(time(seconds.parse().unwrap()));
            let at = at.format(&time::format_description::well_known::Rfc3339);
            dated(&format!("{} {what}", at.unwrap()), &mut Vec::new()).unwrap()
        };
        let song = Song::from_toml(song).unwrap();
        let arrived = lines.lines().map(line).collect();
        starts(&song, &index(), arrived, time(until))
    }

    /// What began, when, and how long it was on.
    fn told(starts: &[Start]) -> Vec<(String, f64, Option<f64>)> {
        let round = |seconds: f64| (seconds * 1000.0).round() / 1000.0;
        let told = starts.iter().map(|start| {
            let what = match &start.what {
                Heard::Phrase(track, number) => format!("{} {number}", track.name()),
                Heard::Words(words) => words.join(" "),
            };
            let at = start.at.duration_since(time(0.0)).unwrap().as_secs_f64();
            (what, round(at), start.lasts.map(round))
        });
        told.collect()
    }

    fn one(what: &str, at: f64, lasts: Option<f64>) -> (String, f64, Option<f64>) {
        (what.into(), at, lasts)
    }

    #[test]
    fn the_notes_of_a_song_say_when_its_phrases_began() {
        let lines = "0 deck 7\n1 main 1\n5 deck 6\n6 main 1\n8 second 1\n9.5 second 9\n10 main 3\n\
                     12 main 1\n14 deck 7\n15 main 3\n20 deck 6\n21.25 main 3";
        let expected = [
            one("main 1", 6.0, Some(2.0)),
            one("second 1", 8.0, Some(1.5)),
            one("second 9", 9.5, Some(0.5)),
            one("main 3", 10.0, Some(2.0)),
            one("main 1", 12.0, Some(2.0)),
            one("main 3", 21.25, None),
        ];
        let all = starts_of(SONG, lines, 100.0);
        assert_eq!(told(&all), expected);
        // Nobody knows where AbleSet was: the song began with its note.
        let seconds: Vec<f64> = all.iter().map(|start| start.second).collect();
        assert_eq!(seconds, [1.0, 3.0, 4.5, 5.0, 7.0, 1.25]);
        assert!(all.iter().all(|s| s.beat.is_none() && s.faster == 1.0));
        assert_eq!(told(&starts_of(SONG, lines, 9.5)).len(), 3);
        assert_eq!(told(&starts_of(SONG, lines, 9.4)).len(), 2);
        assert_eq!(starts_of(SONG, "0 main 1\n1 deck 9\n2 main 1", 9.0), []);
        assert_eq!(
            starts(&Song::from_toml(SONG).unwrap(), &index(), vec![], time(9.0)),
            []
        );
    }

    #[test]
    fn on_two_places_of_the_wall_a_phrase_ends_only_the_one_of_its_track() {
        let below = format!("second_place = \"below\"\n{SONG}");
        let lines = "0 deck 6\n1 main 1\n2 second 1\n4 main 3\n7 second 1";
        let expected = [
            one("main 1", 1.0, Some(3.0)),
            one("second 1", 2.0, Some(5.0)),
            one("main 3", 4.0, None),
            one("second 1", 7.0, None),
        ];
        assert_eq!(told(&starts_of(&below, lines, 100.0)), expected);
        // A phrase that the song does not have empties only its own track.
        let lines = "0 deck 6\n1 main 1\n2 second 9\n4 main 9";
        let expected = [
            one("main 1", 1.0, Some(3.0)),
            one("second 9", 2.0, None),
            one("main 9", 4.0, None),
        ];
        assert_eq!(told(&starts_of(SONG, lines, 100.0)), expected);
    }

    #[test]
    fn ableset_says_where_in_the_song_it_was_also_a_moment_later() {
        let lines = "0 deck 6\n0 at 900 8 60\n2 main 1\n9 main 3\n9.4 at 900 100.4 60\n\
                     30 at 901 4 60\n31 main 3\n40 at -\n41 main 1";
        let starts = starts_of(SONG, lines, 100.0);
        let places = starts.iter().map(|start| {
            let round = |seconds: f64| (seconds * 1000.0).round() / 1000.0;
            (start.beat.map(round), round(start.second))
        });
        // The third began while AbleSet played another song, the last when it did not play.
        let expected = [
            (Some(10.0), 10.0),
            (Some(100.0), 100.0),
            (None, 31.0),
            (None, 41.0),
        ];
        assert_eq!(places.collect::<Vec<_>>(), expected);
        // Without a tempo a beat has no length.
        let still = starts_of(SONG, "0 deck 6\n1 at 900 8 0\n2 main 1", 9.0);
        assert_eq!((still[0].beat, still[0].second), (Some(8.0), 2.0));
        let early = starts_of(SONG, "0 deck 6\n2 main 1\n2.5 at 900 0 60", 9.0);
        assert_eq!((early[0].beat, early[0].second), (Some(-0.5), 0.0));
    }

    #[test]
    fn a_song_that_is_counted_in_faster_is_faster() {
        let mut lines = String::from("0 deck 6\n");
        for tap in 0..8 {
            lines += &format!("{:.1} 1 69 100\n", f64::from(tap) * 0.4);
        }
        let starts = starts_of(SONG, &(lines + "5 main 1"), 9.0);
        assert!((starts[0].faster - 1.25).abs() < 1e-3, "{starts:?}");
    }

    #[test]
    fn the_slides_of_presenter_are_told_by_their_words() {
        let song = SONG.replace("900", "901");
        let lines = "0 text 901 NARODIL sa…\n3 text 901\n5 text 901 Radujme sa!\n\
                     6 text oznam Vitajte\n8 text 901 Narodil sa\n9 text -\n10 deck 6";
        let expected = [
            one("narodil sa", 0.0, Some(3.0)),
            one("", 3.0, Some(2.0)),
            one("radujme sa", 5.0, Some(1.0)),
        ];
        assert_eq!(told(&starts_of(&song, lines, 5.5))[..2], expected[..2]);
        let all = told(&starts_of(&song, lines, 100.0));
        assert_eq!(all[..3], expected);
        assert_eq!(all.last().unwrap(), &one("", 9.0, Some(1.0)));
        // Song 900 is led by notes, so its slides are nothing here.
        assert_eq!(starts_of(SONG, "0 text 900 Narodil sa", 9.0), []);
    }

    #[test]
    fn a_clock_that_was_set_back_changes_no_order() {
        let lines = "0 deck 6\n5 main 1\n3 main 3\n8 main 1";
        let expected = [
            one("main 1", 5.0, Some(0.0)),
            one("main 3", 5.0, Some(3.0)),
            one("main 1", 8.0, None),
        ];
        assert_eq!(told(&starts_of(SONG, lines, 100.0)), expected);
    }
}
