//! When the phrases of a song began, by what wall-songs heard then: it goes through the notes and
//! slides of that time in the same way as when it draws the wall.

use crate::cues::{Began, Cue, Cues, Want, What};
use crate::input::{Arrived, Input};
use crate::library::Index;
use crate::words;
use std::time::{Duration, Instant, SystemTime};
use ws_model::{SecondPlace, Song, Track};
use ws_rig::ableset::Place;

/// The note of a song and its first phrase come together, in any order.
pub const TOGETHER: Duration = Duration::from_millis(100);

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
    /// Since when the song was on. When it is played twice, the second time has another one.
    since: Instant,
    faster: f64,
    until: Option<Instant>,
}

impl Open {
    /// After a restart Presenter tells again which slide is on, and that is written like a new
    /// one. So the same words again are taken for the slide that goes on. Two slides one after the
    /// other with the same words look the same here: they are one place, as long as both.
    fn is_told_again(&self, what: &Heard, at: Instant) -> bool {
        let is_on = self.at <= at && self.until.is_none_or(|until| at < until);
        is_on && matches!(what, Heard::Words(_)) && self.what == *what
    }
}

/// Goes on this long after the moment at which the course begins something, so that it has begun.
const TICK: Duration = Duration::from_millis(1);

/// What has begun so far of `song`.
struct Follower<'a> {
    song: &'a Song,
    index: &'a Index,
    cues: Cues,
    /// Since when the song is on.
    since: Option<Instant>,
    /// Whether a note of the song has come since.
    noted: bool,
    /// The last time that a note brought it on.
    brought: Instant,
    all: Vec<Open>,
}

impl Follower<'_> {
    fn is_on(&self) -> bool {
        is_on(&self.cues.want(self.index), self.song)
    }

    /// Goes on to `now`. What the course of the song begins before that is looked at one by one:
    /// the cues know only what has just begun.
    fn go_on(&mut self, mut now: Instant, until: Instant) -> Instant {
        let mut before = None;
        while let Some(step) = self.cues.next_step(self.index) {
            // What begins later stays the next one.
            if before == Some(step) {
                break;
            }
            before = Some(step);
            now = now.max(step + TICK).min(until);
            self.cues.advance(now, self.index);
            self.look(now, None);
        }
        now.max(until)
    }

    /// Writes down what has begun. `named` says that a note has just named the song, and whether
    /// the song was on before it.
    fn look(&mut self, now: Instant, named: Option<bool>) {
        let (song, all) = (self.song, &mut self.all);
        let want = self.cues.want(self.index);
        if !is_on(&want, song) {
            // Another song sends everything away.
            if self.since.take().is_some() {
                end(all, now, |_| true);
            }
            self.noted = false;
            return;
        }
        if let Some(was_on) = named {
            if !was_on {
                self.brought = now;
            }
            // What is on now belongs to the time that begins. When the song was played already
            // and is played once more, only a phrase that came together with the note does.
            for open in all.iter_mut().filter(|open| open.until.is_none()) {
                if !self.noted || seconds(open.at, now) <= TOGETHER.as_secs_f64() {
                    open.since = now;
                }
            }
            (self.since, self.noted) = (Some(now), true);
        }
        let since = *self.since.get_or_insert(now);
        let faster = self.cues.tempo();
        let faster = faster.map_or(1.0, |tempo| tempo.faster_than(song.bpm));
        for Began { what, at, place } in self.cues.began(&want) {
            let what = heard(&what, song);
            // A slide that waited for its song is seen from the note of the song on.
            let (at, place) = if at < self.brought {
                (self.brought, None)
            } else {
                (at, place)
            };
            let mut known = all.iter_mut().rev();
            if let Some(known) = known.find(|open| open.at == at && open.what == what) {
                // AbleSet tells a little late where it was.
                if known.since == since {
                    (known.place, known.faster) = (place, faster);
                }
                continue;
            }
            if all.iter().any(|open| open.is_told_again(&what, at)) {
                continue;
            }
            end(all, at, |open| goes(open, &what, song));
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
    let mut now = zero;
    let mut follower = Follower {
        song,
        index,
        cues: Cues::default(),
        since: None,
        noted: false,
        brought: zero,
        all: Vec::new(),
    };
    let steady = |at: SystemTime| zero + at.duration_since(first).unwrap_or_default();
    for (at, input) in arrived.into_iter().take_while(|(at, _)| *at <= until) {
        // The clock of the PC may have been set back.
        now = follower.go_on(now, now.max(steady(at)));
        let names =
            matches!(&input, Input::Note(note) if matches!(Cue::of(note), Some(Cue::Deck(_))));
        // A slide can have waited until the song before was over, and be on since then.
        follower.cues.advance(now, index);
        let was_on = follower.is_on();
        follower.cues.push(Arrived { at: now, input });
        follower.cues.advance(now, index);
        follower.look(now, names.then_some(was_on));
    }
    // After the last news the song went on.
    follower.go_on(now, now.max(steady(until)));
    let all = follower.all;
    let date = |at: Instant| first + (at - zero);
    // The decks may have had other songs then. When AbleSet played another one, that was heard.
    let its = |open: &Open| open.place.is_none_or(|place| place.song == song.number);
    let starts = all.into_iter().filter(its).map(|open| {
        let place = open.place;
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
    fn index(song: &Song) -> Index {
        let file = |number: u16, has_phrases| {
            let key = Key::File(number.to_string().into());
            let backgrounds = Arc::default();
            let file = InFile {
                key,
                has_phrases,
                backgrounds,
                course: Arc::new(song.course.clone()),
                colours: ws_model::Colours::default(),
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
        starts(&song, &index(&song), arrived, time(until))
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
        let song = Song::from_toml(SONG).unwrap();
        assert_eq!(starts(&song, &index(&song), vec![], time(9.0)), []);
    }

    #[test]
    fn what_the_course_begins_between_two_notes_is_known_too() {
        let song = format!(
            "{SONG}\n[course]\nmain = [[2, 1], [6, 3], [10, 0], [60, 1]]\nsecond = [[4, 1]]"
        );
        let expected = [
            one("main 1", 1.0, Some(1.0)),
            one("second 1", 2.0, Some(1.0)),
            one("main 3", 3.0, Some(2.0)),
            one("main 0", 5.0, None),
        ];
        // Nothing arrives while the song goes on; the recording ends in its ninth second.
        let all = starts_of(&song, "0 deck 6\n0 at 900 0 120", 9.0);
        assert_eq!(told(&all), expected);
        let beats: Vec<_> = all.iter().map(|start| start.beat).collect();
        assert_eq!(beats, [Some(2.0), Some(4.0), Some(6.0), Some(10.0)]);
        let all = starts_of(&song, "0 deck 6\n0 at 900 0 120\n8 at -", 100.0);
        assert_eq!(told(&all), expected);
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
                     30 at 903 4 60\n31 main 3\n40 at -\n41 main 1";
        let starts = starts_of(SONG, lines, 100.0);
        let places = starts.iter().map(|start| {
            let round = |seconds: f64| (seconds * 1000.0).round() / 1000.0;
            (start.beat.map(round), round(start.second))
        });
        // The third began while AbleSet played a song that is not here: the deck was that one's
        // then. At the last one it did not play.
        let expected = [(Some(10.0), 10.0), (Some(100.0), 100.0), (None, 41.0)];
        assert_eq!(places.collect::<Vec<_>>(), expected);
        // Without a tempo a beat has no length.
        let still = starts_of(SONG, "0 deck 6\n1 at 900 8 0\n2 main 1", 9.0);
        assert_eq!((still[0].beat, still[0].second), (Some(8.0), 2.0));
        let first = starts_of(SONG, "0 at 900 8 60\n1 deck 6\n1 main 1", 9.0);
        assert_eq!(
            first[0].beat,
            Some(9.0),
            "together with the note of its song"
        );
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
    fn a_slide_that_is_told_again_after_a_restart_goes_on() {
        let song = SONG.replace("900", "901");
        let lines = "0 text 901 Haj\n2 text 901 Haj\n3 at -\n4 text 901 Narodil sa\n5 at -\n\
                     6 text 901 Haj\n7 text 901\n8 text 901 Haj\n9 text 901 Narodil sa\n\
                     9 text 901 Haj";
        let expected = [
            one("haj", 0.0, Some(4.0)),
            one("narodil sa", 4.0, Some(2.0)),
            one("haj", 6.0, Some(1.0)),
            one("", 7.0, Some(1.0)),
            one("haj", 8.0, Some(1.0)),
            one("narodil sa", 9.0, Some(0.0)),
            one("haj", 9.0, None),
        ];
        assert_eq!(told(&starts_of(&song, lines, 100.0)), expected);
        // A note is never told again: the phrase begins once more.
        let twice = starts_of(SONG, "0 deck 6\n1 main 1\n3 main 1", 100.0);
        let expected = [one("main 1", 1.0, Some(2.0)), one("main 1", 3.0, None)];
        assert_eq!(told(&twice), expected);
    }

    #[test]
    fn a_song_that_is_played_twice_begins_twice() {
        let count = |from: f64, beat: f64| {
            let tap = |tap: u32| format!("{:.2} 1 69 100\n", from + f64::from(tap) * beat);
            (0..8).map(tap).collect::<String>()
        };
        // First 25 percent faster than the file, then as it says. The first phrase comes a
        // moment before the note of the song.
        let lines = [
            "0 deck 6\n",
            &count(0.0, 0.4),
            "5 main 3\n59.9 main 1\n60 deck 6\n",
            &count(60.0, 0.5),
            "70 main 3\n70.2 deck 6\n71 at -",
        ];
        let all = starts_of(SONG, &lines.concat(), 100.0);
        let expected = [
            one("main 3", 5.0, Some(54.9)),
            one("main 1", 59.9, Some(10.1)),
            one("main 3", 70.0, None),
        ];
        assert_eq!(told(&all), expected);
        let faster: Vec<f64> = all.iter().map(|s| (s.faster * 100.0).round()).collect();
        assert_eq!(faster, [125.0, 100.0, 100.0]);
        let seconds: Vec<f64> = all.iter().map(|s| s.second.round()).collect();
        assert_eq!(seconds, [5.0, 0.0, 10.0]);
    }

    #[test]
    fn a_slide_can_be_there_before_the_band_begins() {
        let song = SONG.replace("900", "901");
        let count = |from: f64| {
            let tap = |tap: u32| format!("{:.1} 1 69 100\n", from + f64::from(tap) * 0.4);
            (0..8).map(tap).collect::<String>()
        };
        // Presenter names the song, and the note of it only says how fast it goes.
        let lines = [
            "0 text 901 Haj\n1 text 901 Narodil sa\n3 deck 7\n",
            &count(3.0),
            "9 text 901 Haj",
        ];
        let all = starts_of(&song, &lines.concat(), 100.0);
        let expected = [
            one("haj", 0.0, Some(1.0)),
            one("narodil sa", 1.0, Some(8.0)),
            one("haj", 9.0, None),
        ];
        assert_eq!(told(&all), expected);
        let facts: Vec<_> = all.iter().map(|s| (s.second, s.faster > 1.2)).collect();
        assert_eq!(facts, [(0.0, false), (0.0, true), (6.0, true)]);

        // While the song before still goes, the slide waits for the note.
        let lines = "0 deck 6\n0 at 900 0 60\n5 main 1\n8 text 901 Haj\n12 deck 7\n\
                     12.2 at 901 0.2 60\n20 text 901 Narodil sa\n21 at 901 9 60";
        let all = starts_of(&song, lines, 100.0);
        let expected = [one("haj", 12.0, Some(8.0)), one("narodil sa", 20.0, None)];
        assert_eq!(told(&all), expected);
        let seconds: Vec<_> = all.iter().map(|s| (s.second * 10.0).round()).collect();
        assert_eq!(seconds, [0.0, 80.0]);
        // But not longer than 20 seconds after the last note, also when nothing else came then.
        let late = "0 deck 6\n5 main 1\n8 text 901 Haj\n40 deck 7";
        let expected = [one("haj", 25.0, None)];
        assert_eq!(told(&starts_of(&song, late, 100.0)), expected);
    }

    #[test]
    fn a_slide_of_the_song_before_is_none_of_this_one() {
        // The band begins while Presenter still has the last slide of the song before.
        let song = SONG.replace("900", "901");
        let lines = "0 text 900 Haj\n1 deck 7\n5 text 901 Narodil sa";
        let expected = [one("", 1.0, Some(4.0)), one("narodil sa", 5.0, None)];
        assert_eq!(told(&starts_of(&song, lines, 9.0)), expected);
    }

    /// The end of a phrase is counted here once more, so it has to be the end on the wall.
    #[test]
    fn a_phrase_is_on_as_long_as_on_the_wall() {
        let lines = "0 deck 6\n1 main 1\n2 second 1\n3 main 3\n4 main 9\n5 second 1\n\
                     6 second 9\n7 main 1\n8 deck 6\n9 second 1";
        for place in ["centre", "below"] {
            let text = format!("second_place = \"{place}\"\n{SONG}");
            let song = Song::from_toml(&text).unwrap();
            let zero = Instant::now();
            let mut cues = Cues::default();
            for (second, line) in lines.lines().enumerate() {
                let until = second as f64;
                let line = format!("2026-12-22T18:00:0{line}").replacen(' ', "Z ", 1);
                let (_, input) = dated(&line, &mut Vec::new()).unwrap();
                let at = zero + Duration::from_secs(second as u64);
                cues.push(Arrived { at, input });
                // Late enough that what had to leave is gone.
                let now = at + Duration::from_millis(990);
                cues.advance(now, &index(&song));
                let stage = cues.stage(&cues.want(&index(&song)), &song, now);
                let on_wall = Track::ALL.map(|track| {
                    let playing = stage[track as usize].as_ref()?;
                    let phrase = &song.track(track)[playing.phrase];
                    playing.leaving.is_none().then_some(phrase.number)
                });
                let all = starts_of(&text, lines, until);
                let here = Track::ALL.map(|track| {
                    let open = |start: &&Start| start.lasts.is_none();
                    let mut open = all.iter().filter(open).map(|start| &start.what);
                    open.find_map(|what| match what {
                        Heard::Phrase(of, 9) if *of == track => None,
                        Heard::Phrase(of, number) if *of == track => Some(*number),
                        _ => None,
                    })
                });
                assert_eq!(here, on_wall, "{place} {line}");
            }
        }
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
