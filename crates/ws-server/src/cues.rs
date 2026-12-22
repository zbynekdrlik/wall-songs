//! What Ableton's notes mean, and what is on because of them. There is no clock here: what is on
//! at a moment follows from the notes that arrived up to that moment, so a recorded run gives the
//! same pictures again.
//!
//! The rules, with their reasons, are in the design on zbynekdrlik/wall-songs#4.

use crate::tempo::{Taps, Tempo};
use std::collections::VecDeque;
use std::time::Instant;
use ws_midi::{Heard, Note};
use ws_model::{Playing, SecondPlace, Song, Stage, Track};

/// How long a phrase takes to leave when the other track takes its place.
pub const LEAVE_SECONDS: f64 = 0.15;

/// What a note asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// A song, by the number of its deck in Arena.
    Deck(u16),
    /// A phrase of the song that is on, by the number it has in the song file.
    Phrase(Track, u16),
}

/// On both channels of the phrases: Arena brings that track to the front. Ableton sends it with
/// every phrase, and a phrase that starts sends the other track away by itself, so there is
/// nothing left to do.
const TO_THE_FRONT: u8 = 99;

impl Cue {
    /// The map of Arena's MIDI preset. `None` for a released key, which leaves everything as it
    /// is, and for notes that are not for the texts.
    pub fn of(note: &Note) -> Option<Cue> {
        let number = u16::from(note.number);
        match note.channel {
            _ if note.velocity == 0 => None,
            12 => Some(Cue::Deck(number + 2)),
            10 => Some(Cue::Deck(number + 102)),
            14 | 9 if note.number == TO_THE_FRONT => None,
            14 => Some(Cue::Phrase(Track::Main, number + 1)),
            9 => Some(Cue::Phrase(Track::Second, number + 1)),
            _ => None,
        }
    }

    /// The note that asks for this; `None` when there is none.
    pub fn note(self) -> Option<Note> {
        let (channel, number) = match self {
            Cue::Deck(deck @ 2..=129) => (12, deck - 2),
            Cue::Deck(deck @ 130..=229) => (10, deck - 102),
            Cue::Phrase(Track::Main, phrase @ 1..=128) => (14, phrase - 1),
            Cue::Phrase(Track::Second, phrase @ 1..=128) => (9, phrase - 1),
            _ => return None,
        };
        let note = Note {
            channel,
            number: number as u8,
            velocity: 100,
        };
        (Cue::of(&note) == Some(self)).then_some(note)
    }
}

/// As it is written in a file with notes.
impl std::fmt::Display for Cue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cue::Deck(deck) => write!(f, "deck {deck}"),
            Cue::Phrase(track, number) => write!(f, "{} {number}", track.name()),
        }
    }
}

/// What became of a cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Another song, or the phrase starts.
    Taken,
    /// The song is on already: nothing changes.
    SameSong,
    /// A phrase, but nobody said of which song.
    NoSong,
}

/// Which song has to be there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// No note came yet: the song that plays by itself, when there is one.
    Alone,
    /// Notes come, but the one of the song was not among them.
    Unknown,
    Deck(u16),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Begun {
    track: Track,
    number: u16,
    at: Instant,
}

/// The notes so far.
#[derive(Debug, Default)]
pub struct Cues {
    /// Arrived, but after the moment of the last picture.
    waiting: VecDeque<Heard>,
    heard: bool,
    deck: Option<u16>,
    /// The phrases of this song in the order they were asked for, as far back as they matter.
    begun: Vec<Begun>,
    taps: Taps,
    /// Of this song, from its last full count.
    tempo: Option<Tempo>,
}

/// Arena's tempo tap in the same MIDI preset.
fn is_tap(note: &Note) -> bool {
    (note.channel, note.number) == (1, 69) && note.velocity > 0
}

impl Cues {
    /// Adds a note; notes come in the order of their times.
    pub fn push(&mut self, heard: Heard) {
        self.waiting.push_back(heard);
    }

    /// Goes on to `now` and returns the cues that were due. A note that arrived later waits for
    /// the next picture; its phrase is then that much further.
    pub fn advance(&mut self, now: Instant) -> Vec<(Heard, Cue, Effect)> {
        let mut due = Vec::new();
        while let Some(heard) = self.waiting.pop_front_if(|heard| heard.at <= now) {
            if is_tap(&heard.note) {
                self.taps.tap(heard.at);
                // While the same song is counted in again, the tempo known so far holds.
                self.tempo = self.taps.tempo().or(self.tempo);
            }
            if let Some(cue) = Cue::of(&heard.note) {
                due.push((heard, cue, self.take(cue, heard.at)));
            }
        }
        due
    }

    fn take(&mut self, cue: Cue, at: Instant) -> Effect {
        self.heard = true;
        match cue {
            Cue::Deck(deck) if self.deck == Some(deck) => Effect::SameSong,
            Cue::Deck(deck) => {
                self.deck = Some(deck);
                self.begun.clear();
                self.taps.another_song(at);
                self.tempo = None;
                Effect::Taken
            }
            Cue::Phrase(..) if self.deck.is_none() => Effect::NoSong,
            Cue::Phrase(track, number) => {
                self.begun.push(Begun { track, number, at });
                // What was before the last phrase of the other track cannot be seen any more.
                let other = self.begun.iter().rposition(|b| b.track != track);
                self.begun.drain(..other.unwrap_or(self.begun.len() - 1));
                Effect::Taken
            }
        }
    }

    pub fn want(&self) -> Want {
        match self.deck {
            Some(deck) => Want::Deck(deck),
            None if self.heard => Want::Unknown,
            None => Want::Alone,
        }
    }

    /// The tempo that Ableton tapped for the song that is on.
    pub fn tempo(&self) -> Option<Tempo> {
        self.tempo
    }

    /// Seconds of `song` as it is written: the band may play it faster or slower than its file
    /// says, and everything in it, the beats, the motions and the lengths, goes with the band.
    fn written(&self, song: &Song, from: Instant, now: Instant) -> f64 {
        let faster = self.tempo.map_or(1.0, |t| t.faster_than(song.bpm));
        seconds(from, now) * faster
    }

    /// The phrases of `song` that are on. When both tracks stand in the same place of the wall, a
    /// phrase that starts sends away the one of the other track.
    pub fn stage(&self, song: &Song, now: Instant) -> Stage {
        let one_place = song.second_place == SecondPlace::Centre;
        Track::ALL.map(|track| {
            let last = self.begun.iter().rposition(|b| b.track == track)?;
            let begun = self.begun[last];
            let phrase = position(song, &begun)?;
            let seconds = self.written(song, begun.at, now);
            let beats = song.track(track)[phrase].beats;
            if beats.is_some_and(|beats| seconds >= beats * 60.0 / song.bpm) {
                return None;
            }
            // Those after it are all of the other track. One that the song does not have sends
            // nobody away: an empty column of Arena clears its own layer only.
            let mut others = self.begun[last + 1..].iter();
            let sent_away = others.find(|b| one_place && position(song, b).is_some());
            let strength = sent_away.map_or(1.0, |other| {
                1.0 - self::seconds(other.at, now) / LEAVE_SECONDS
            });
            (strength > 0.0).then_some(Playing {
                strength: strength as f32,
                ..Playing::new(phrase, seconds)
            })
        })
    }

    /// Seconds of the song since its latest phrase started: the beats are counted from there.
    pub fn since_phrase(&self, song: &Song, now: Instant) -> Option<f64> {
        let mut begun = self.begun.iter().rev();
        let latest = begun.find(|begun| position(song, begun).is_some())?;
        Some(self.written(song, latest.at, now))
    }

    /// The phrases asked for last that `song` does not have.
    pub fn missing(&self, song: &Song) -> Vec<Cue> {
        let last = |track| self.begun.iter().rfind(|b| b.track == track);
        let begun = Track::ALL.into_iter().filter_map(last);
        begun
            .filter(|begun| position(song, begun).is_none())
            .map(|begun| Cue::Phrase(begun.track, begun.number))
            .collect()
    }
}

fn position(song: &Song, begun: &Begun) -> Option<usize> {
    let mut phrases = song.track(begun.track).iter();
    phrases.position(|phrase| phrase.number == begun.number)
}

fn seconds(from: Instant, to: Instant) -> f64 {
    to.saturating_duration_since(from).as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    /// 120 beats a minute: a beat is half a second. The numbers are not the positions.
    const PHRASES: &str = r#"
        number = 900
        title = "x"
        bpm = 120
        [[main]]
        number = 1
        text = "a"
        beats = 8
        [[main]]
        number = 3
        text = "b"
        [[second]]
        number = 1
        text = "c"
        [[second]]
        number = 2
        text = "d"
        beats = 1
    "#;

    fn song(second_place: &str) -> Song {
        let head = format!("second_place = \"{second_place}\"");
        Song::from_toml(&(head + PHRASES)).unwrap()
    }

    struct Run {
        song: Song,
        start: Instant,
        cues: Cues,
    }

    impl Run {
        /// The song in deck 6 with these cues, in milliseconds from the start.
        fn new(list: &[(u64, Cue)]) -> Run {
            let mut run = Run {
                song: song("centre"),
                start: Instant::now(),
                cues: Cues::default(),
            };
            run.push(0, Cue::Deck(6));
            for (at, cue) in list {
                run.push(*at, *cue);
            }
            run
        }

        fn push(&mut self, at: u64, cue: Cue) {
            self.push_note(at, cue.note().unwrap());
        }

        fn push_note(&mut self, at: u64, note: Note) {
            let at = self.start + MS(at);
            self.cues.push(Heard { at, note });
        }

        fn advance(&mut self, at: u64) -> Vec<(Cue, Effect)> {
            let due = self.cues.advance(self.start + MS(at));
            due.into_iter().map(|(_, cue, e)| (cue, e)).collect()
        }

        /// Position in the track, milliseconds and percent of the strength, by track.
        fn on(&mut self, at: u64, one_place: bool) -> [Option<(usize, u64, u64)>; 2] {
            self.advance(at);
            let song = song(if one_place { "centre" } else { "below" });
            let stage = self.cues.stage(&song, self.start + MS(at));
            stage.map(|on| {
                let on = on?;
                let ms = (on.seconds * 1000.0).round() as u64;
                Some((on.phrase, ms, (on.strength * 100.0).round() as u64))
            })
        }
    }

    const fn main(number: u16) -> Cue {
        Cue::Phrase(Track::Main, number)
    }

    const fn second(number: u16) -> Cue {
        Cue::Phrase(Track::Second, number)
    }

    #[test]
    fn the_map_is_that_of_arenas_preset() {
        let of = |channel, number| {
            Cue::of(&Note {
                channel,
                number,
                velocity: 1,
            })
        };
        assert_eq!(of(12, 0), Some(Cue::Deck(2)));
        assert_eq!(of(12, 127), Some(Cue::Deck(129)));
        assert_eq!(of(10, 0), Some(Cue::Deck(102)));
        assert_eq!(of(10, 127), Some(Cue::Deck(229)));
        assert_eq!(of(14, 0), Some(main(1)));
        assert_eq!(of(9, 127), Some(second(128)));
        for other in [1, 8, 11, 13, 15, 16] {
            assert_eq!(of(other, 5), None, "channel {other}");
        }
        for channel in [9, 10, 12, 14] {
            let released = Note {
                channel,
                number: 5,
                velocity: 0,
            };
            assert_eq!(Cue::of(&released), None, "channel {channel}");
        }
    }

    #[test]
    fn every_cue_has_its_note_and_no_other_has() {
        let all = |cue: fn(u16) -> Cue| {
            let there = (0..=300).filter(|n| cue(*n).note().is_some());
            for number in there.clone() {
                assert_eq!(Cue::of(&cue(number).note().unwrap()), Some(cue(number)));
            }
            (
                there.clone().min().unwrap(),
                there.clone().max().unwrap(),
                there.count(),
            )
        };
        assert_eq!(all(Cue::Deck), (2, 229, 228));
        // Without the one that brings the track to the front.
        assert_eq!(all(main), (1, 128, 127));
        assert_eq!(all(second), (1, 128, 127));
    }

    #[test]
    fn a_phrase_starts_when_its_note_arrived_and_not_at_the_picture() {
        let mut run = Run::new(&[(1000, main(1))]);
        assert_eq!(run.on(999, true), [None, None], "it has not arrived yet");
        assert_eq!(run.on(1000, true), [Some((0, 0, 100)), None]);
        // The picture came 13 ms after the note.
        assert_eq!(run.on(1013, true), [Some((0, 13, 100)), None]);
    }

    #[test]
    fn a_note_that_arrives_after_the_moment_of_the_picture_waits_for_the_next() {
        let mut run = Run::new(&[(10, main(1)), (20, main(3))]);
        assert_eq!(run.advance(9), [(Cue::Deck(6), Effect::Taken)]);
        assert_eq!(run.advance(19), [(main(1), Effect::Taken)]);
        assert_eq!(run.advance(20), [(main(3), Effect::Taken)]);
        assert_eq!(run.advance(5000), []);
    }

    #[test]
    fn a_phrase_replaces_the_one_of_its_track_at_once() {
        for one_place in [true, false] {
            let mut run = Run::new(&[(0, main(1)), (500, main(3))]);
            assert_eq!(run.on(499, one_place)[0], Some((0, 499, 100)));
            assert_eq!(run.on(500, one_place), [Some((1, 0, 100)), None]);
        }
    }

    #[test]
    fn the_same_phrase_again_starts_from_its_beginning() {
        let mut run = Run::new(&[(0, main(1)), (700, main(1))]);
        assert_eq!(run.on(699, true)[0], Some((0, 699, 100)));
        assert_eq!(run.on(710, true)[0], Some((0, 10, 100)));
    }

    #[test]
    fn in_one_place_a_phrase_sends_the_other_track_away() {
        let mut run = Run::new(&[(0, main(3)), (1000, second(1)), (3000, main(1))]);
        assert_eq!(run.on(999, true), [Some((1, 999, 100)), None]);
        assert_eq!(
            run.on(1000, true),
            [Some((1, 1000, 100)), Some((0, 0, 100))]
        );
        // The one that leaves goes on with its motion and gets weaker.
        assert_eq!(
            run.on(1075, true),
            [Some((1, 1075, 50)), Some((0, 75, 100))]
        );
        assert_eq!(run.on(1150, true), [None, Some((0, 150, 100))]);
        assert_eq!(run.on(2999, true), [None, Some((0, 1999, 100))]);
        // And back again.
        assert_eq!(
            run.on(3030, true),
            [Some((0, 30, 100)), Some((0, 2030, 80))]
        );
        assert_eq!(run.on(3200, true), [Some((0, 200, 100)), None]);
    }

    #[test]
    fn in_two_places_both_tracks_stay_on() {
        let mut run = Run::new(&[(0, main(3)), (1000, second(1))]);
        for at in [1000, 1075, 1150, 60_000] {
            let expected = [Some((1, at, 100)), Some((0, at - 1000, 100))];
            assert_eq!(run.on(at, false), expected);
        }
    }

    #[test]
    fn a_phrase_ends_after_its_length_even_while_it_leaves() {
        for one_place in [true, false] {
            let mut run = Run::new(&[(0, main(1))]);
            assert!(run.on(3999, one_place)[0].is_some(), "8 beats");
            assert_eq!(run.on(4000, one_place), [None, None]);
        }
        let mut run = Run::new(&[(0, second(2)), (450, main(3))]);
        assert_eq!(run.on(499, true)[1], Some((1, 499, 67)));
        assert_eq!(run.on(500, true)[1], None, "its own end came first");
    }

    /// As it came from Ableton on 22 December 2026: with every phrase comes note 99 of its
    /// channel, which in Arena brings that track to the front.
    #[test]
    fn the_note_that_brings_a_track_to_the_front_is_not_a_phrase() {
        let to_the_front = |track| Note {
            number: 99,
            ..Cue::Phrase(track, 1).note().unwrap()
        };
        let mut run = Run::new(&[(0, main(3))]);
        run.push_note(0, to_the_front(Track::Main));
        run.push(2000, second(1));
        run.push_note(2000, to_the_front(Track::Second));
        for one_place in [true, false] {
            assert_eq!(run.on(1000, one_place), [Some((1, 1000, 100)), None]);
        }
        assert_eq!(run.on(2500, true), [None, Some((0, 500, 100))]);
        assert_eq!(run.cues.missing(&run.song), []);
    }

    #[test]
    fn a_phrase_the_song_does_not_have_empties_only_its_own_track() {
        for one_place in [true, false] {
            let mut run = Run::new(&[(0, main(3)), (1000, main(2))]);
            assert_eq!(run.on(1000, one_place), [None, None]);
            assert_eq!(run.cues.missing(&run.song), [main(2)]);
            // Arena: an empty column on one layer, the new text on the other one.
            let mut run = Run::new(&[(0, main(3)), (1000, second(1)), (1000, main(2))]);
            assert_eq!(run.on(1500, one_place), [None, Some((0, 500, 100))]);
            assert_eq!(run.cues.missing(&run.song), [main(2)]);
        }
        let mut run = Run::new(&[(0, second(9)), (0, main(2))]);
        run.advance(0);
        assert_eq!(
            run.cues.missing(&run.song),
            [main(2), second(9)],
            "by track"
        );
    }

    #[test]
    fn who_was_sent_away_does_not_come_back_when_the_other_track_gets_empty() {
        let mut run = Run::new(&[(0, main(3)), (1000, second(1)), (2000, second(9))]);
        assert_eq!(run.on(2500, true), [None, None]);
        assert_eq!(run.on(2500, false), [Some((1, 2500, 100)), None]);
    }

    #[test]
    fn another_song_is_empty_until_its_first_phrase() {
        let mut run = Run::new(&[(0, main(3)), (0, second(1)), (1000, Cue::Deck(7))]);
        assert_eq!(run.on(1000, false), [None, None]);
        assert_eq!(run.cues.want(), Want::Deck(7));
        assert_eq!(run.cues.missing(&run.song), []);
        run.push(1200, main(1));
        assert_eq!(run.on(1300, false), [Some((0, 100, 100)), None]);
    }

    #[test]
    fn the_same_song_again_changes_nothing() {
        let mut run = Run::new(&[(0, main(3)), (1000, Cue::Deck(6))]);
        run.advance(999);
        assert_eq!(run.advance(1000), [(Cue::Deck(6), Effect::SameSong)]);
        assert_eq!(run.on(1500, true)[0], Some((1, 1500, 100)));
    }

    #[test]
    fn a_released_key_and_other_notes_change_nothing() {
        let mut run = Run::new(&[(0, main(3))]);
        let released = Note {
            velocity: 0,
            ..main(3).note().unwrap()
        };
        run.push_note(100, released);
        let background = Note {
            channel: 13,
            number: 5,
            velocity: 100,
        };
        run.push_note(200, background);
        assert_eq!(run.advance(300).len(), 2, "the song and the phrase");
        assert_eq!(run.on(300, true)[0], Some((1, 300, 100)));
    }

    #[test]
    fn until_a_song_is_named_there_is_nothing_to_play() {
        let mut cues = Cues::default();
        assert_eq!(cues.want(), Want::Alone);
        let at = Instant::now();
        let mut hear = |note| {
            cues.push(Heard { at, note });
            let due = cues.advance(at);
            (due.first().map(|(_, _, effect)| *effect), cues.want())
        };
        let background = Note {
            channel: 13,
            number: 5,
            velocity: 100,
        };
        assert_eq!(
            hear(background),
            (None, Want::Alone),
            "not one for the texts"
        );
        let phrase = main(1).note().unwrap();
        assert_eq!(hear(phrase), (Some(Effect::NoSong), Want::Unknown));
        let deck = Cue::Deck(6).note().unwrap();
        assert_eq!(hear(deck), (Some(Effect::Taken), Want::Deck(6)));
        assert_eq!(cues.stage(&song("below"), at), [None, None]);
    }

    #[test]
    fn the_beat_counts_from_the_latest_phrase_there_is() {
        let mut run = Run::new(&[(0, main(3)), (400, second(1)), (900, main(2))]);
        let mut since = |at| {
            run.advance(at);
            let since = run.cues.since_phrase(&run.song, run.start + MS(at));
            since.map(|s| (s * 1000.0).round() as u64)
        };
        assert_eq!(since(300), Some(300));
        assert_eq!(since(500), Some(100));
        assert_eq!(since(1000), Some(600), "the last one does not exist");
        assert_eq!(Run::new(&[]).cues.since_phrase(&run.song, run.start), None);
    }

    impl Run {
        /// Taps this many milliseconds apart, the first one at `at`.
        fn tap(&mut self, at: u64, apart: u64, count: u64) {
            for tap in 0..count {
                let note = Note {
                    channel: 1,
                    number: 69,
                    velocity: 100,
                };
                self.push_note(at + tap * apart, note);
            }
        }
    }

    #[test]
    fn a_song_goes_with_the_tempo_that_ableton_taps() {
        // The file says 120 beats a minute, the band plays 150: a quarter faster.
        let mut run = Run::new(&[]);
        run.tap(0, 400, 8);
        run.push(4000, main(1));
        assert_eq!(run.on(4400, true)[0], Some((0, 500, 100)), "after a beat");
        let tempo = run.cues.tempo().unwrap();
        assert!((tempo.bpm - 150.0).abs() < 1e-6, "{tempo:?}");
        let since = run.cues.since_phrase(&run.song, run.start + MS(4400));
        assert!((since.unwrap() - 0.5).abs() < 1e-6, "{since:?}");
        assert!(run.on(7199, true)[0].is_some());
        assert_eq!(run.on(7200, true)[0], None, "8 beats of the band");
    }

    #[test]
    fn a_phrase_leaves_equally_fast_in_every_tempo() {
        let mut run = Run::new(&[]);
        run.tap(0, 250, 8);
        run.push(3000, main(3));
        run.push(4000, second(1));
        assert_eq!(run.on(4075, false)[1], Some((0, 75, 100)), "240 is 120");
        assert_eq!(run.on(4075, true)[0], Some((1, 1075, 50)));
        let mut run = Run::new(&[]);
        run.tap(0, 400, 8);
        run.push(4000, main(3));
        run.push(5000, second(1));
        assert_eq!(run.on(5075, true)[0], Some((1, 1344, 50)));
    }

    #[test]
    fn the_tempo_belongs_to_its_song() {
        let mut run = Run::new(&[]);
        run.tap(0, 400, 8);
        run.advance(3000);
        let first = run.cues.tempo();
        assert!(first.is_some());
        // The same song from its start: until it is counted in again, the known tempo holds.
        run.push(10_000, Cue::Deck(6));
        run.tap(10_000, 400, 2);
        run.advance(11_000);
        assert_eq!(run.cues.tempo(), first);
        // Another one: only its own taps count, also the one just before its note.
        run.tap(19_990, 500, 1);
        run.push(20_000, Cue::Deck(7));
        run.advance(20_400);
        assert_eq!(run.cues.tempo(), None);
        run.tap(20_490, 500, 2);
        run.advance(21_100);
        assert_eq!(run.cues.tempo(), None, "two beats are not enough");
        run.tap(21_490, 500, 1);
        run.advance(21_490);
        let tempo = run.cues.tempo().unwrap();
        assert!((tempo.bpm - 120.0).abs() < 1e-6, "{tempo:?}");
    }

    #[test]
    fn only_the_tap_of_arenas_preset_is_a_tap() {
        let mut run = Run::new(&[]);
        let taps = [(1, 68, 100), (2, 69, 100), (1, 69, 0)];
        for (i, (channel, number, velocity)) in taps.into_iter().enumerate() {
            for beat in 0..8 {
                let note = Note {
                    channel,
                    number,
                    velocity,
                };
                run.push_note(i as u64 * 10_000 + beat * 500, note);
            }
        }
        run.advance(60_000);
        assert_eq!(run.cues.tempo(), None);
        let mut cues = Cues::default();
        let note = Note {
            channel: 1,
            number: 69,
            velocity: 100,
        };
        let at = Instant::now();
        cues.push(Heard { at, note });
        assert_eq!(cues.advance(at), [], "a tap asks for nothing");
        assert_eq!(cues.want(), Want::Alone, "and does not start a song");
    }

    #[test]
    fn what_cannot_be_seen_any_more_is_forgotten() {
        let turns: Vec<_> = (0..500)
            .map(|i| (i * 10, if i % 2 == 0 { main(3) } else { second(1) }))
            .collect();
        let mut run = Run::new(&turns);
        assert_eq!(run.on(4_999, true), [Some((1, 19, 94)), Some((0, 9, 100))]);
        assert_eq!(run.cues.begun.len(), 2);
    }
}
