//! The course of a song as it was played: Ableton's notes, and the slides of Presenter where they
//! lead the song, each at the beat where AbleSet was.
//! Whoever wants to lead a song by its place in AbleSet begins with that.

use super::starts::TOGETHER;
use crate::cues::Cue;
use crate::input::Input;
use crate::recording::Kept;
use crate::words;
use std::time::{Duration, SystemTime};
use ws_model::{Course, LedBy, Phrase, Song, Step, Track};
use ws_rig::ableset::Place;
use ws_rig::presenter::Slide;

/// AbleSet is asked four times a second: a stop or a jump is known this much later at most.
const LATE: Duration = Duration::from_millis(600);
/// The same place told anew is this close to the awaited one, in beats.
const GOES_ON: f64 = 1.0;
/// A note this close to a quarter of a beat was meant for it, in beats.
const MEANT: f64 = 0.06;
/// Between two runs that follow each other so many beats can be missing.
const SEAM: f64 = 4.0;

/// A song played from one place on without a stop, a jump or another tempo.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// The moment of beat 0, whether it was played or not.
    pub zero: SystemTime,
    /// Beats a minute, as it was played.
    pub bpm: f64,
    /// From this beat to that one.
    pub from: f64,
    pub to: f64,
    pub course: Course,
}

impl Run {
    pub fn moment(&self, beat: f64) -> SystemTime {
        self.zero + Duration::from_secs_f64(beat.max(0.0) * 60.0 / self.bpm)
    }

    fn beat(&self, at: SystemTime) -> f64 {
        let minutes = |apart: Duration| apart.as_secs_f64() / 60.0;
        match at.duration_since(self.zero) {
            Ok(after) => minutes(after) * self.bpm,
            Err(before) => -minutes(before.duration()) * self.bpm,
        }
    }

    fn length(&self) -> f64 {
        self.to - self.from
    }

    /// As much of it as was played between two moments, when it began there.
    pub fn within(&self, from: SystemTime, to: SystemTime) -> Option<Run> {
        let to = self.to.min(self.beat(to));
        let begins = self.moment(self.from) >= from && self.from < to;
        begins.then(|| Run { to, ..self.clone() })
    }

    /// The beats of which it knows the notes. The place is told a little late.
    fn known(&self) -> (f64, f64) {
        let late = LATE.as_secs_f64() * self.bpm / 60.0;
        ((self.from - late).max(0.0), self.to)
    }
}

/// The notes of the whole song: what a run did not get to comes from the newest other one that
/// did. The band stops and jumps while it tries a song. Also from which beat to which one they are
/// known.
pub fn joined(run: &Run, all: &[Run]) -> (Course, Vec<(f64, f64)>) {
    let mut course = run.course.clone();
    let mut parts = vec![run.known()];
    for other in all.iter().rev() {
        let is_new = |step: &&Step| {
            let in_part = |(from, to): &(f64, f64)| (*from..=*to).contains(&step.beat);
            !parts.iter().any(in_part)
        };
        let lists = [
            (&mut course.main, &other.course.main),
            (&mut course.second, &other.course.second),
            (&mut course.background, &other.course.background),
        ];
        for (list, more) in lists {
            list.extend(more.iter().filter(is_new).copied());
        }
        parts.push(other.known());
    }
    for list in [&mut course.main, &mut course.second, &mut course.background] {
        list.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut whole: Vec<(f64, f64)> = Vec::new();
    for (from, to) in parts {
        match whole.last_mut() {
            Some(last) if from <= last.1 + SEAM => last.1 = last.1.max(to),
            _ => whole.push((from, to)),
        }
    }
    (course, whole)
}

/// The best of them: the newest one of those that are about as long as the longest.
pub fn best(runs: Vec<Run>) -> Option<Run> {
    let longest = runs.iter().map(Run::length).fold(0.0, f64::max);
    let mut whole = runs.into_iter().rev();
    whole.find(|run| run.length() > 0.0 && run.length() >= longest * 0.95)
}

/// Those of these runs that are at least half as long as the longest of them: the band can have
/// played only a piece of the song after it.
pub fn whole<T>(mut runs: Vec<(Run, T)>) -> Vec<(Run, T)> {
    let lengths = runs.iter().map(|(run, _)| run.length());
    let longest = lengths.fold(0.0, f64::max);
    runs.retain(|(run, _)| run.length() >= longest / 2.0);
    runs
}

/// Every time that the song was played, in the order of the time.
pub fn runs(song: &Song, kept: &Kept, until: SystemTime) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut open: Option<(Run, Vec<(f64, Cue)>)> = None;
    // A note can come before AbleSet has said that it plays.
    let mut early: Vec<(SystemTime, Cue)> = Vec::new();
    // The slide that is on, as the phrase that it starts.
    let mut slide: Option<(SystemTime, Cue)> = None;
    let by_slides = song.led_by == LedBy::Presenter;
    // Since when AbleSet does not answer.
    let mut away: Option<SystemTime> = None;
    let mut last = SystemTime::UNIX_EPOCH;
    let arrived = kept.list.iter().enumerate();
    for (place, (at, input)) in arrived.take_while(|(_, (at, _))| *at <= until) {
        // wall-songs was off before that, and nobody knows how the song went on.
        if kept.starts.contains(&place) {
            let end = away.take().unwrap_or(last + LATE);
            runs.extend(open.take().and_then(|open| closed(song, open, end)));
        }
        last = *at;
        match input {
            Input::Note(_) | Input::Slide(_) => {
                let cue = match input {
                    Input::Slide(on) if by_slides => {
                        let cue = Cue::Phrase(Track::Main, phrase_of(song, on));
                        slide = Some((*at, cue));
                        cue
                    }
                    Input::Note(note) => match Cue::of(note) {
                        Some(cue @ Cue::Background(_)) => cue,
                        Some(cue @ Cue::Phrase(..)) if !by_slides => cue,
                        _ => continue,
                    },
                    _ => continue,
                };
                early.retain(|(noted, _)| *noted + LATE >= *at);
                early.push((*at, cue));
                if let Some((run, cues)) = &mut open {
                    cues.push((run.beat(*at), cue));
                }
            }
            // The band can be playing on, and the next place says whether it did.
            Input::Away => _ = away.get_or_insert(*at),
            Input::Place(place) => {
                let end = away.take().unwrap_or(*at);
                let its = |place: &Place| place.song == song.number && place.bpm > 0.0;
                let place = place.filter(its);
                let goes_on = open.as_ref().zip(place).is_some_and(|((run, _), place)| {
                    place.bpm == run.bpm && (run.beat(*at) - place.beat).abs() < GOES_ON
                });
                if goes_on {
                    continue;
                }
                runs.extend(open.take().and_then(|open| closed(song, open, end)));
                open = place.map(|Place { beat, bpm, .. }| {
                    let run = Run {
                        zero: *at - Duration::from_secs_f64(beat.max(0.0) * 60.0 / bpm),
                        bpm,
                        from: beat.max(0.0),
                        to: beat,
                        course: Course::default(),
                    };
                    let near = |(noted, _): &&(SystemTime, Cue)| *noted + LATE >= *at;
                    let early = early.iter().filter(near);
                    let early = early.map(|(noted, cue)| (run.beat(*noted), *cue));
                    let mut cues: Vec<_> = early.filter(|(beat, _)| *beat >= -MEANT).collect();
                    // A slide can be there before the band begins.
                    let on = slide.map(|(noted, cue)| (run.beat(noted), cue));
                    let waits = on.filter(|on| run.known().0 <= 0.0 && !cues.contains(on));
                    if let Some((_, cue)) = waits {
                        cues.insert(0, (0.0, cue));
                    }
                    (run, cues)
                });
            }
            _ => {}
        }
    }
    // Nobody knows what was after the last news: wall-songs may have been turned off.
    let end = until.min(away.unwrap_or(last + LATE));
    runs.extend(open.and_then(|open| closed(song, open, end)));
    runs
}

fn closed(song: &Song, (mut run, cues): (Run, Vec<(f64, Cue)>), at: SystemTime) -> Option<Run> {
    // What came at the very end can belong to what was played next.
    run.to = run.beat(at - LATE);
    if run.to <= run.from {
        return None;
    }
    let of = |track: Option<Track>| {
        let cues = cues.iter().filter(|(beat, _)| *beat <= run.to);
        let steps = cues.filter_map(|(beat, cue)| match (cue, track) {
            (Cue::Phrase(of, number), Some(track)) if *of == track => {
                let has = song.track(track).iter().any(|p| p.number == *number);
                // As in an empty column of Arena, a phrase that is not there empties its track.
                Some((*beat, if has { *number } else { 0 }))
            }
            (Cue::Background(number), None) => {
                let has = song.background.iter().any(|b| b.number == *number);
                has.then_some((*beat, *number))
            }
            _ => None,
        });
        // Presenter tells after a restart once more what is on.
        laid(steps, track.is_none() || song.led_by == LedBy::Presenter)
    };
    run.course = Course {
        main: of(Some(Track::Main)),
        second: of(Some(Track::Second)),
        background: of(None),
    };
    Some(run)
}

/// The phrase with the words of a slide, as on the wall. An empty slide, one of another song and
/// one whose words the song does not have take away what is on.
fn phrase_of(song: &Song, slide: &Slide) -> u16 {
    let heard = words::of(&slide.text);
    let is_it = |phrase: &&Phrase| words::of(&phrase.text) == heard;
    let is_ours = slide.number == Some(song.number) && !heard.is_empty();
    let phrase = song.main.iter().find(is_it).filter(|_| is_ours);
    phrase.map_or(0, |phrase| phrase.number)
}

/// The steps as they are written: what comes twice in one moment counts once, and what is on
/// already does not begin again where it `stays`.
fn laid(cues: impl Iterator<Item = (f64, u16)>, stays: bool) -> Vec<Step> {
    let together = TOGETHER.as_secs_f64();
    let mut steps: Vec<Step> = Vec::new();
    for (beat, number) in cues {
        let beat = meant(beat);
        if steps.last().is_some_and(|last| beat - last.beat < together) {
            steps.pop();
        }
        let on = steps.last().map_or(0, |last| last.number);
        if (stays || number == 0) && on == number {
            continue;
        }
        steps.push(Step { beat, number });
    }
    steps
}

/// The quarter of a beat that a note was meant for; one between them stays where it is.
fn meant(beat: f64) -> f64 {
    let quarter = (beat * 4.0).round() / 4.0;
    let near = (beat - quarter).abs() <= MEANT;
    let beat = if near {
        quarter
    } else {
        (beat * 100.0).round() / 100.0
    };
    beat.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::dated;

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\
        [[main]]\nnumber = 1\ntext = \"a\"\n[[main]]\nnumber = 3\ntext = \"b\"\n\
        [[second]]\nnumber = 1\ntext = \"c\"\n\
        [[background]]\nnumber = 1\nloops = [{ live = \"waves\" }]\n\
        [[background]]\nnumber = 2\nloops = [{ live = \"rays\" }]\n";

    fn time(seconds: f64) -> SystemTime {
        let start = ws_wire::file::stamped("2026-12-22T18-00-00.000000Z").unwrap();
        SystemTime::from(start) + Duration::from_secs_f64(seconds)
    }

    /// Lines `SECONDS WHAT`, as wall-songs writes them after 18:00.
    fn runs_of(lines: &str, until: f64) -> Vec<Run> {
        runs_as(SONG, lines, until)
    }

    fn runs_as(song: &str, lines: &str, until: f64) -> Vec<Run> {
        let line = |line: &str| {
            let (seconds, what) = line.trim().split_once(' ').unwrap();
            let at = time::OffsetDateTime::from(time(seconds.parse().unwrap()));
            let at = at.format(&time::format_description::well_known::Rfc3339);
            dated(&format!("{} {what}", at.unwrap()), &mut Vec::new()).unwrap()
        };
        let song = Song::from_toml(song).unwrap();
        let kept = Kept {
            list: lines.lines().map(line).collect(),
            ..Kept::default()
        };
        runs(&song, &kept, time(until))
    }

    fn steps(steps: &[Step]) -> Vec<(f64, u16)> {
        steps.iter().map(|step| (step.beat, step.number)).collect()
    }

    fn round(value: f64) -> f64 {
        (value * 1000.0).round() / 1000.0
    }

    /// From and to which beat, and at which second beat 0 was.
    fn ends(run: &Run) -> [f64; 3] {
        let zero = run.zero.duration_since(time(0.0)).unwrap().as_secs_f64();
        [run.from, run.to, zero].map(round)
    }

    #[test]
    fn the_notes_are_laid_on_the_beats_of_ableset() {
        // Two beats a second. The first note comes before AbleSet has said that it plays.
        let lines = "10 deck 6\n10.02 main 1\n10.02 background 1\n10.2 at 900 0.4 120\n\
                     12.03 second 1\n14.18 main 3\n14.2 background 1\n16 main 7\n17 main 8\n\
                     18 background 2\n18 background 9\n20 main 1\n20.01 main 3\n30 at -";
        let all = runs_of(lines, 100.0);
        assert_eq!(all.len(), 1);
        let run = &all[0];
        assert_eq!(ends(run), [0.4, 38.8, 10.0]);
        assert_eq!(run.bpm, 120.0);
        assert_eq!(
            steps(&run.course.main),
            [(0.0, 1), (8.36, 3), (12.0, 0), (20.0, 3)]
        );
        assert_eq!(steps(&run.course.second), [(4.0, 1)]);
        assert_eq!(steps(&run.course.background), [(0.0, 1), (16.0, 2)]);
        assert_eq!(run.moment(4.0), time(12.0));
        assert_eq!(run.moment(-4.0), time(10.0));
    }

    #[test]
    fn the_slides_are_laid_on_the_beats_where_they_lead_the_song() {
        let song = SONG.replace("[[second]]\nnumber = 1", "[[main]]\nnumber = 7");
        let song = format!("led_by = \"presenter\"\n{song}");
        let main = |lines: &str| -> Vec<_> {
            let all = runs_as(&song, lines, 100.0);
            all.iter().map(|run| steps(&run.course.main)).collect()
        };
        // Two beats a second. The words count, not how they are written; what the song does not
        // have, an empty slide and one of another song take the text away.
        let lines = "8 text 900 A!\n10 at 900 0 120\n12 text 900 b\n13 text 900 B\n\
                     14 text 900 x\n15 text 900\n16 text 900 c\n18 text 901 a\n20 text 900 a\n\
                     21 main 3\n22 background 2\n30 at -";
        let expected = [
            (0.0, 1),
            (4.0, 3),
            (8.0, 0),
            (12.0, 7),
            (16.0, 0),
            (20.0, 1),
        ];
        assert_eq!(main(lines), [expected]);
        let all = runs_as(&song, lines, 100.0);
        assert_eq!(steps(&all[0].course.background), [(24.0, 2)]);
        // In the middle of the song nobody knows what the slide is from. One that comes together
        // with the place is new.
        let lines = "8 text 900 a\n10 at 900 40 120\n19.8 text 900 b\n20 at 900 64 120\n30 at -";
        assert_eq!(main(lines), [vec![], vec![(63.6, 3)]]);
        // One that comes in the first beat is not from before it.
        let lines = "8 text 900 b\n10.3 text 900 a\n10.5 at 900 1 120\n30 at -";
        assert_eq!(main(lines), [[(0.6, 1)]]);
        // The slide of the song before is no text of this one.
        let lines = "8 text 901 a\n10 at 900 0 120\n12 text 900 b\n30 at -";
        assert_eq!(main(lines), [[(4.0, 3)]]);
        // Where the notes lead, slides are nothing.
        let all = runs_of(
            "8 text 900 a\n10 at 900 0 120\n12 text 900 b\n30 at -",
            100.0,
        );
        assert_eq!(all[0].course, Course::default());
    }

    #[test]
    fn a_jump_a_stop_and_another_song_end_a_run() {
        let lines = "0 at 900 0 120\n1 main 1\n5 at 900 9.6 120\n6 main 3\n\
                     10 at 900 2 120\n10.5 main 1\n15 at 901 3 120\n16 main 3\n\
                     20 at 900 4 120\n21 at 900 6 100\n25 at -\n26 main 1";
        let all = runs_of(lines, 100.0);
        let ends: Vec<_> = all.iter().map(ends).collect();
        let expected = [
            [0.0, 18.8, 0.0],
            [2.0, 10.8, 9.0],
            // Too short to say anything about it.
            [4.0, 4.8, 18.0],
            [6.0, 11.667, 17.4],
        ];
        assert_eq!(ends, expected);
        let main: Vec<_> = all.iter().map(|run| steps(&run.course.main)).collect();
        assert_eq!(
            main,
            [vec![(2.0, 1), (12.0, 3)], vec![(3.0, 1)], vec![], vec![]]
        );
        // It is still being played, or the recording ends there.
        assert_eq!(runs_of("0 at 900 0 120\n4 main 1", 100.0)[0].to, 8.0);
        assert_eq!(runs_of(lines, 3.0)[0].to, 2.0, "up to the last news");
        assert_eq!(runs_of("0 main 1\n1 at 900 0 0", 9.0), []);
        assert_eq!(runs_of("0 at 900 0 120", 0.3), []);
    }

    #[test]
    fn a_song_goes_on_while_ableset_does_not_answer() {
        let of = |lines: &str| {
            let all = runs_of(lines, 100.0);
            let told = |run: &Run| (run.from, run.to, steps(&run.course.main));
            all.iter().map(told).collect::<Vec<_>>()
        };
        // Beat 28 is where the song has to be after four seconds without an answer.
        let lines = "0 at 900 0 120\n2 main 1\n10 at ?\n12 main 3\n14 at 900 28.2 120\n\
                     15 main 1\n20 at -";
        let whole = (0.0, 38.8, vec![(4.0, 1), (24.0, 3), (30.0, 1)]);
        assert_eq!(of(lines), [whole]);
        // It was stopped or went somewhere else meanwhile: nobody knows when.
        let before = (0.0, 18.8, vec![(4.0, 1)]);
        for next in ["at -", "at 901 28 120", "at 900 28 100"] {
            let lines = format!("0 at 900 0 120\n2 main 1\n10 at ?\n12 main 3\n14 {next}");
            assert_eq!(of(&lines)[0], before, "{next}");
        }
        let lines = "0 at 900 0 120\n2 main 1\n10 at ?\n12 main 3\n14 at 900 8 120\n20 at -";
        assert_eq!(of(lines), [before.clone(), (8.0, 18.8, vec![])]);
        // Nothing was heard of it any more.
        let lines = "0 at 900 0 120\n2 main 1\n10 at ?\n12 main 3";
        assert_eq!(of(lines), [before]);
    }

    #[test]
    fn a_note_at_the_very_end_belongs_to_what_comes_next() {
        // The band goes back to beat 40, and the note there comes before AbleSet says so.
        let lines = "0 at 900 0 120\n9.8 main 3\n10 at 900 40.3 120\n20 at -";
        let all = runs_of(lines, 100.0);
        assert_eq!(steps(&all[0].course.main), []);
        assert_eq!(steps(&all[1].course.main), [(39.9, 3)]);
    }

    #[test]
    fn what_was_before_the_first_beat_is_not_of_the_song() {
        // Beat 0 is at the second 1. A hand is not that exact, but half a beat before it is meant
        // for what was played before.
        let first = |at: f64| {
            let all = runs_of(&format!("{at} main 1\n1.1 at 900 0.2 120\n9 at -"), 100.0);
            steps(&all[0].course.main)
        };
        assert_eq!(first(0.98), [(0.0, 1)]);
        assert_eq!(first(0.75), []);
    }

    #[test]
    fn a_place_a_whole_beat_away_is_a_jump_and_two_notes_a_tenth_apart_are_two() {
        let count = |lines| runs_of(lines, 100.0).len();
        assert_eq!(count("0 at 900 0 120\n5 at 900 10.99 120\n9 at -"), 1);
        assert_eq!(count("0 at 900 0 120\n5 at 900 11 120\n9 at -"), 2);
        let all = runs_of("0 at 900 0 120\n0 main 1\n0.05 main 3\n9 at -", 100.0);
        assert_eq!(steps(&all[0].course.main), [(0.0, 1), (0.1, 3)]);
    }

    #[test]
    fn what_one_run_did_not_get_to_comes_from_the_newest_other_one() {
        let run = |from: f64, to: f64, main: &[(f64, u16)]| Run {
            zero: time(0.0),
            bpm: 60.0,
            from,
            to,
            course: Course {
                main: main.iter().copied().map(Step::from).collect(),
                ..Course::default()
            },
        };
        let mut all = [
            run(0.0, 40.0, &[(2.0, 1), (8.0, 3), (30.0, 1), (36.0, 0)]),
            run(4.0, 20.0, &[(4.0, 3), (9.0, 1), (16.0, 1)]),
            run(12.0, 32.0, &[(12.0, 0), (31.5, 3)]),
            run(80.0, 90.0, &[(80.0, 1)]),
        ];
        all[0].course.second = vec![Step::from((38.0, 1))];
        all[1].course.background = vec![Step::from((5.0, 2)), Step::from((13.0, 1))];
        let (course, parts) = joined(&all[2], &all);
        // The one from beat 12 to 32 as it is; up to there what the second knows, then the first.
        let expected = [
            (2.0, 1),
            (4.0, 3),
            (9.0, 1),
            (12.0, 0),
            (31.5, 3),
            (36.0, 0),
            (80.0, 1),
        ];
        assert_eq!(steps(&course.main), expected);
        assert_eq!(steps(&course.second), [(38.0, 1)]);
        assert_eq!(steps(&course.background), [(5.0, 2)]);
        // The place comes up to 0.6 seconds late.
        assert_eq!(parts, [(0.0, 40.0), (79.4, 90.0)]);
        assert_eq!(joined(&all[3], &[]).1, [(79.4, 90.0)]);
        // Four beats between two runs are the jump from one to the other.
        let near = [run(0.6, 10.0, &[]), run(14.6, 20.0, &[])];
        assert_eq!(joined(&near[0], &near).1, [(0.0, 20.0)]);
        let far = [run(0.6, 10.0, &[]), run(14.7, 20.0, &[])];
        assert_eq!(joined(&far[0], &far).1.len(), 2);
    }

    #[test]
    fn a_recording_can_have_a_part_of_a_run() {
        let run = &runs_of("10 at 900 0 120\n12 main 1\n30 at -", 100.0)[0];
        let within = |from: f64, to: f64| run.within(time(from), time(to));
        assert_eq!(within(10.0, 100.0).as_ref(), Some(run));
        assert_eq!(within(10.1, 100.0), None, "it began before the recording");
        assert_eq!(within(0.0, 15.0).unwrap().to, 10.0);
        assert_eq!(within(0.0, 10.0), None);
    }

    #[test]
    fn the_newest_of_the_long_ones_is_the_best() {
        let run = |from: f64, to: f64, second: f64| Run {
            zero: time(second),
            bpm: 120.0,
            from,
            to,
            course: Course::default(),
        };
        let all = [
            run(0.0, 100.0, 1.0),
            run(2.0, 99.0, 2.0),
            run(0.0, 50.0, 3.0),
        ];
        assert_eq!(best(all.to_vec()), Some(all[1].clone()));
        assert_eq!(best(all[2..].to_vec()), Some(all[2].clone()));
        assert_eq!(best(vec![]), None);
        assert_eq!(best(vec![run(3.0, 3.0, 1.0)]), None);
        let chosen = |lengths: &[f64]| {
            let runs = lengths.iter().enumerate();
            let runs = runs.map(|(place, length)| (run(2.0, 2.0 + length, 1.0), place));
            let runs = whole(runs.collect()).into_iter();
            runs.map(|(_, place)| place).collect::<Vec<_>>()
        };
        assert_eq!(chosen(&[50.0, 100.0]), [0, 1]);
        assert_eq!(chosen(&[49.0, 100.0, 80.0]), [1, 2]);
        assert_eq!(chosen(&[]), [0; 0]);
    }
}
