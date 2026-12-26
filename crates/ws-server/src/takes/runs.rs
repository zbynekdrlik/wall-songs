//! The course of a song as it was played: Ableton's notes, each at the beat where AbleSet was.
//! Whoever wants to lead a song by its place in AbleSet begins with that.

use super::starts::TOGETHER;
use crate::cues::Cue;
use crate::input::Input;
use std::time::{Duration, SystemTime};
use ws_model::{Course, Song, Step, Track};
use ws_rig::ableset::Place;

/// AbleSet is asked four times a second: a stop or a jump is known this much later at most.
const LATE: Duration = Duration::from_millis(600);
/// The same place told anew is this close to the awaited one, in beats.
const GOES_ON: f64 = 1.0;
/// A note this close to a quarter of a beat was meant for it, in beats.
const MEANT: f64 = 0.06;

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
}

/// The best of them: the newest one of those that are about as long as the longest.
pub fn best(runs: Vec<Run>) -> Option<Run> {
    let longest = runs.iter().map(Run::length).fold(0.0, f64::max);
    let mut whole = runs.into_iter().rev();
    whole.find(|run| run.length() > 0.0 && run.length() >= longest * 0.95)
}

/// Every time that the song was played, in the order of the time.
pub fn runs(song: &Song, arrived: &[(SystemTime, Input)], until: SystemTime) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut open: Option<(Run, Vec<(f64, Cue)>)> = None;
    // A note can come before AbleSet has said that it plays.
    let mut early: Vec<(SystemTime, Cue)> = Vec::new();
    let mut last = SystemTime::UNIX_EPOCH;
    for (at, input) in arrived.iter().take_while(|(at, _)| *at <= until) {
        last = *at;
        match input {
            Input::Note(note) => {
                let Some(cue @ (Cue::Phrase(..) | Cue::Background(_))) = Cue::of(note) else {
                    continue;
                };
                early.retain(|(noted, _)| *noted + LATE >= *at);
                early.push((*at, cue));
                if let Some((run, cues)) = &mut open {
                    cues.push((run.beat(*at), cue));
                }
            }
            Input::Place(place) => {
                let its = |place: &Place| place.song == song.number && place.bpm > 0.0;
                let place = place.filter(its);
                let goes_on = open.as_ref().zip(place).is_some_and(|((run, _), place)| {
                    place.bpm == run.bpm && (run.beat(*at) - place.beat).abs() < GOES_ON
                });
                if goes_on {
                    continue;
                }
                runs.extend(open.take().and_then(|open| closed(song, open, *at)));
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
                    let cues = early.filter(|(beat, _)| *beat >= -MEANT).collect();
                    (run, cues)
                });
            }
            _ => {}
        }
    }
    // Nobody knows what was after the last news: wall-songs may have been turned off.
    let end = until.min(last + LATE);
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
        laid(steps, track.is_none())
    };
    run.course = Course {
        main: of(Some(Track::Main)),
        second: of(Some(Track::Second)),
        background: of(None),
    };
    Some(run)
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
        let line = |line: &str| {
            let (seconds, what) = line.trim().split_once(' ').unwrap();
            let at = time::OffsetDateTime::from(time(seconds.parse().unwrap()));
            let at = at.format(&time::format_description::well_known::Rfc3339);
            dated(&format!("{} {what}", at.unwrap()), &mut Vec::new()).unwrap()
        };
        let song = Song::from_toml(SONG).unwrap();
        let arrived: Vec<_> = lines.lines().map(line).collect();
        runs(&song, &arrived, time(until))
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
    fn a_note_at_the_very_end_belongs_to_what_comes_next() {
        // The band goes back to beat 40, and the note there comes before AbleSet says so.
        let lines = "0 at 900 0 120\n9.8 main 3\n10 at 900 40.3 120\n20 at -";
        let all = runs_of(lines, 100.0);
        assert_eq!(steps(&all[0].course.main), []);
        assert_eq!(steps(&all[1].course.main), [(39.9, 3)]);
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
    }
}
