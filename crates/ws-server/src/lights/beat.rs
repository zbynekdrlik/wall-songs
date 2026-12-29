//! The lights take the tempo of a song at its beginning, so that nobody has to tap it there
//! (zbynekdrlik/wall-songs#103). What somebody taps at the lights after it stays: they are told
//! again only when what they were told is not true any more.

use std::time::{Duration, Instant};
use ws_model::Step;

/// So many beats a minute more or less are another tempo.
const OTHER: f64 = 0.5;
/// So much of a beat off, the lights would hit beside the band.
const OFF: f64 = 0.25;
/// Within a song another tempo has to stand for so long: while the band slows down, every moment
/// has one of its own.
const STANDS: Duration = Duration::from_secs(1);
/// Beats in a bar.
const BAR: f64 = 4.0;

/// How the band plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// The number of the song, when anybody named one.
    pub song: Option<u16>,
    /// Beats a minute.
    pub bpm: f64,
    /// A moment in which a bar begins. `None` when only the tempo is known.
    pub one: Option<Instant>,
}

impl Beat {
    /// How long after `now` the next bar begins, or this one in that moment.
    pub fn next_one(&self, now: Instant) -> Option<Duration> {
        let bar = BAR * 60.0 / self.bpm;
        let seconds = -since(self.one?, now);
        Some(Duration::from_secs_f64(seconds.rem_euclid(bar)))
    }

    /// Whether this still says how the band plays, when `now` is what it does.
    fn holds(&self, now: &Beat) -> bool {
        let beside = match (self.one, now.one) {
            (Some(told), Some(one)) => {
                let beats = since(told, one) * now.bpm / 60.0;
                (beats - beats.round()).abs() > OFF
            }
            (None, Some(_)) => true,
            (_, None) => false,
        };
        self.song == now.song && (self.bpm - now.bpm).abs() <= OTHER && !beside
    }
}

/// Seconds from one moment to another, which can be the earlier one.
fn since(from: Instant, to: Instant) -> f64 {
    let later = to.saturating_duration_since(from).as_secs_f64();
    later - from.saturating_duration_since(to).as_secs_f64()
}

/// Beats from this place of a song to the next one that begins a bar. A background of its course
/// begins with a bar. Without one every beat can be the first.
pub fn to_one(backgrounds: &[Step], beat: f64) -> f64 {
    let is_bar = |step: &&Step| step.beat > 0.0 && step.number > 0;
    let mut bars = backgrounds.iter().filter(is_bar).map(|step| step.beat);
    let first = bars.next();
    let last = bars.take_while(|bar| *bar <= beat).last();
    let (from, every) = last.or(first).map_or((0.0, 1.0), |bar| (bar, BAR));
    (from - beat).rem_euclid(every)
}

/// Finds the moments in which the lights have to be told.
#[derive(Debug, Default)]
pub struct Follower {
    told: Option<Beat>,
    /// It is played like this, but not for long yet.
    other: Option<(Beat, Instant)>,
}

impl Follower {
    /// `now` is how the band plays at this picture, `None` while nobody knows of any.
    pub fn step(&mut self, now: Option<Beat>, at: Instant) -> Option<Beat> {
        let new = now.filter(|now| !self.told.is_some_and(|told| told.holds(now)));
        let Some(new) = new else {
            self.other = None;
            return None;
        };
        if self.told.is_some_and(|told| told.song == new.song) {
            let same = self.other.filter(|(other, _)| other.holds(&new));
            let (_, from) = *self.other.insert(same.unwrap_or((new, at)));
            if at.saturating_duration_since(from) < STANDS {
                return None;
            }
        }
        (self.told, self.other) = (Some(new), None);
        self.told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band plays this song from `zero` on, a bar begins there.
    fn beat(song: u16, bpm: f64, zero: Instant) -> Option<Beat> {
        Some(Beat {
            song: Some(song),
            bpm,
            one: Some(zero),
        })
    }

    fn after(from: Instant, seconds: f64) -> Instant {
        from + Duration::from_secs_f64(seconds)
    }

    #[test]
    fn a_song_is_told_once_and_the_next_one_at_once() {
        let mut follower = Follower::default();
        let zero = Instant::now();
        let first = beat(900, 120.0, zero);
        assert_eq!(follower.step(None, zero), None);
        assert_eq!(follower.step(first, zero), first);
        // The same beat, said of a later bar and a little beside.
        let later = beat(900, 120.4, after(zero, 8.05));
        assert_eq!(follower.step(later, after(zero, 8.0)), None);
        assert_eq!(follower.step(None, after(zero, 9.0)), None, "a stop");
        assert_eq!(follower.step(later, after(zero, 20.0)), None);
        let next = beat(901, 120.0, zero);
        assert_eq!(follower.step(next, after(zero, 21.0)), next);
    }

    #[test]
    fn a_little_beside_is_still_the_same() {
        let zero = Instant::now();
        let told = beat(900, 120.0, zero).unwrap();
        let holds = |bpm, seconds| told.holds(&beat(900, bpm, after(zero, seconds)).unwrap());
        // A quarter of a beat takes an eighth of a second.
        assert!(holds(120.5, 0.0) && holds(119.5, 0.0) && holds(120.0, 0.125));
        assert!(!holds(120.6, 0.0) && !holds(119.4, 0.0) && !holds(120.0, 0.13));
        assert!(holds(120.0, 0.375) && !holds(120.0, 0.37));
    }

    #[test]
    fn in_a_song_another_tempo_or_beat_has_to_stand() {
        let mut follower = Follower::default();
        let zero = Instant::now();
        let at = |seconds| after(zero, seconds);
        assert!(follower.step(beat(900, 83.0, zero), zero).is_some());
        // The band slows down.
        for (seconds, bpm) in [(10.0, 82.0), (10.6, 80.0), (11.2, 76.0), (11.8, 72.0)] {
            let slower = beat(900, bpm, zero);
            assert_eq!(follower.step(slower, at(seconds)), None, "{bpm}");
        }
        let slow = beat(900, 72.0, zero);
        assert_eq!(follower.step(slow, at(12.7)), None);
        assert_eq!(follower.step(slow, at(12.8)), slow);
        // It begins again, a third of a beat beside.
        let again = beat(900, 72.0, at(20.0 / 72.0));
        assert_eq!(follower.step(again, at(14.0)), None);
        assert_eq!(follower.step(slow, at(14.5)), None, "only for a moment");
        assert_eq!(follower.step(again, at(15.0)), None);
        assert_eq!(follower.step(again, at(16.0)), again);
    }

    #[test]
    fn a_tempo_without_the_beat_is_told_and_then_the_beat() {
        let mut follower = Follower::default();
        let zero = Instant::now();
        let tapped = Some(Beat {
            one: None,
            ..beat(900, 120.2, zero).unwrap()
        });
        assert_eq!(follower.step(tapped, zero), tapped);
        let known = beat(900, 120.0, zero);
        assert_eq!(follower.step(known, zero), None);
        assert_eq!(follower.step(known, after(zero, 1.0)), known);
        assert_eq!(follower.step(tapped, after(zero, 2.0)), None);
    }

    #[test]
    fn a_background_of_the_course_begins_a_bar() {
        let steps =
            |steps: &[(f64, u16)]| steps.iter().copied().map(Step::from).collect::<Vec<_>>();
        let song = steps(&[(0.0, 1), (85.0, 2), (134.0, 1), (354.0, 0)]);
        for (beat, wait) in [
            (0.0, 1.0),
            (0.75, 0.25),
            (1.0, 0.0),
            (85.5, 3.5),
            (133.0, 0.0),
            (134.0, 0.0),
            (134.5, 3.5),
            (360.0, 2.0),
        ] {
            assert_eq!(to_one(&song, beat), wait, "{beat}");
        }
        let one = steps(&[(0.0, 1), (298.0, 0)]);
        assert_eq!(to_one(&one, 3.75), 0.25, "nobody knows the bars");
        assert_eq!(to_one(&[], 3.75), 0.25);
    }

    #[test]
    fn the_next_bar_is_counted_from_any_moment() {
        let zero = Instant::now();
        // A bar takes two seconds.
        let beat = beat(900, 120.0, after(zero, 10.0)).unwrap();
        let next = |seconds| beat.next_one(after(zero, seconds)).unwrap().as_secs_f64();
        for (seconds, wait) in [(9.5, 0.5), (0.5, 1.5), (10.5, 1.5), (31.0, 1.0)] {
            assert!((next(seconds) - wait).abs() < 1e-6, "{seconds}");
        }
        let unknown = Beat { one: None, ..beat };
        assert_eq!(unknown.next_one(zero), None);
    }
}
