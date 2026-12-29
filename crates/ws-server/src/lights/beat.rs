//! The lights take the tempo of a song at its beginning, so that nobody has to tap it there
//! (zbynekdrlik/wall-songs#103). What somebody taps at the lights after it stays: within a song
//! they are told again only when what they were told is not true any more.

use std::time::{Duration, Instant};
use ws_model::Step;

/// So many beats a minute more or less are another tempo.
const OTHER: f64 = 0.5;
/// So much of a beat off, the lights would hit beside the band.
const OFF: f64 = 0.25;
/// Within a song another tempo has to stand for so long: while the band slows down, every moment
/// has one of its own.
const SETTLED: Duration = Duration::from_secs(1);
/// After so long without a song the next one begins, also when it is the same. The band stops for
/// a moment to go on somewhere else in the song, and that is no beginning.
const OVER: Duration = Duration::from_secs(2);
/// Beats in a bar.
const BAR: f64 = 4.0;

/// How the band plays a song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// Its number.
    pub song: u16,
    /// Beats a minute.
    pub bpm: f64,
    /// A moment in which a bar begins.
    pub one: Instant,
}

impl Beat {
    /// How long after `now` the next bar begins, or this one in that moment.
    pub fn next_one(&self, now: Instant) -> Duration {
        let bar = BAR * 60.0 / self.bpm;
        Duration::from_secs_f64((-since(self.one, now)).rem_euclid(bar))
    }

    /// Whether lights that go by this are still right, when `now` is how the band plays.
    fn holds(&self, now: &Beat) -> bool {
        let beats = since(self.one, now.one) * self.bpm / 60.0;
        let beside = (beats - beats.round()).abs();
        self.song == now.song && (self.bpm - now.bpm).abs() <= OTHER && beside <= OFF
    }
}

/// What AbleSet knows of the band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Band {
    Plays(Beat),
    /// No song is played.
    Stands,
    /// AbleSet does not answer, so the band can be playing on.
    Unknown,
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

/// What the lights have to go by.
#[derive(Debug, Default)]
enum Told {
    /// This program has just started. What plays now began before, and the lights have its tempo
    /// or somebody has tapped another one since.
    #[default]
    Unheard,
    /// Nothing: the next song begins.
    Nothing,
    Beat(Beat),
}

/// Finds the moments in which the lights have to be told.
#[derive(Debug, Default)]
pub struct Follower {
    told: Told,
    /// It is played like this, but not for long yet.
    other: Option<(Beat, Instant)>,
    /// Since when no song is played.
    stands: Option<Instant>,
}

impl Follower {
    /// `Some` when the lights are to go by something else than at the picture before: by this
    /// beat, or by nothing any more.
    pub fn step(&mut self, band: Band, at: Instant) -> Option<Option<Beat>> {
        let now = match band {
            Band::Unknown => {
                self.other = None;
                return None;
            }
            Band::Stands => return self.stand(at),
            Band::Plays(now) => now,
        };
        self.stands = None;
        match &self.told {
            Told::Unheard => {
                self.told = Told::Beat(now);
                return None;
            }
            Told::Beat(told) if told.holds(&now) => {
                self.other = None;
                return None;
            }
            Told::Beat(told) if told.song == now.song => {
                let same = self.other.filter(|(other, _)| other.holds(&now));
                let (_, from) = *self.other.insert(same.unwrap_or((now, at)));
                if at.saturating_duration_since(from) < SETTLED {
                    return None;
                }
            }
            Told::Nothing | Told::Beat(_) => {}
        }
        (self.told, self.other) = (Told::Beat(now), None);
        Some(Some(now))
    }

    fn stand(&mut self, at: Instant) -> Option<Option<Beat>> {
        self.other = None;
        let since = *self.stands.get_or_insert(at);
        match self.told {
            Told::Unheard => {
                self.told = Told::Nothing;
                None
            }
            Told::Beat(_) if at.saturating_duration_since(since) >= OVER => {
                self.told = Told::Nothing;
                Some(None)
            }
            Told::Nothing | Told::Beat(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band plays this song, and a bar begins at `one`.
    fn beat(song: u16, bpm: f64, one: Instant) -> Beat {
        Beat { song, bpm, one }
    }

    fn after(from: Instant, seconds: f64) -> Instant {
        from + Duration::from_secs_f64(seconds)
    }

    /// Nothing has been played yet at `zero`.
    fn follower(zero: Instant) -> Follower {
        let mut follower = Follower::default();
        assert_eq!(follower.step(Band::Stands, zero), None);
        follower
    }

    #[test]
    fn a_song_is_told_once_and_the_next_one_at_once() {
        let zero = Instant::now();
        let mut follower = follower(zero);
        let mut plays = |beat, seconds| follower.step(Band::Plays(beat), after(zero, seconds));
        let first = beat(900, 120.0, zero);
        assert_eq!(plays(first, 0.0), Some(Some(first)));
        // The same beat, said of a later bar and a little beside.
        assert_eq!(plays(beat(900, 120.4, after(zero, 8.05)), 8.0), None);
        let next = beat(901, 120.0, zero);
        assert_eq!(plays(next, 21.0), Some(Some(next)), "without a stop");
        assert_eq!(plays(next, 22.0), None);
    }

    #[test]
    fn the_same_song_after_a_stop_begins_again() {
        let zero = Instant::now();
        let at = |seconds| after(zero, seconds);
        let mut follower = follower(zero);
        let song = beat(900, 120.0, zero);
        let plays = Band::Plays(song);
        assert_eq!(follower.step(plays, zero), Some(Some(song)));
        // The band goes on after a moment, and AbleSet does not answer for a while.
        assert_eq!(follower.step(Band::Stands, at(10.0)), None);
        assert_eq!(follower.step(Band::Stands, at(11.9)), None);
        assert_eq!(follower.step(plays, at(12.0)), None);
        assert_eq!(follower.step(Band::Unknown, at(20.0)), None);
        assert_eq!(follower.step(Band::Unknown, at(60.0)), None);
        assert_eq!(follower.step(plays, at(61.0)), None);
        // It is over, also when AbleSet did not answer in between, and nobody goes by it now.
        assert_eq!(follower.step(Band::Stands, at(70.0)), None);
        assert_eq!(follower.step(Band::Unknown, at(71.0)), None);
        assert_eq!(follower.step(Band::Stands, at(72.0)), Some(None));
        assert_eq!(follower.step(Band::Stands, at(73.0)), None);
        assert_eq!(follower.step(plays, at(80.0)), Some(Some(song)), "at once");
    }

    #[test]
    fn what_played_before_a_start_is_left_to_the_lights() {
        let zero = Instant::now();
        let mut follower = Follower::default();
        assert_eq!(follower.step(Band::Unknown, zero), None);
        let song = beat(900, 120.0, zero);
        for seconds in [0.3, 1.3, 9.0] {
            let step = follower.step(Band::Plays(song), after(zero, seconds));
            assert_eq!(step, None, "{seconds}");
        }
        let next = beat(901, 90.0, zero);
        let step = follower.step(Band::Plays(next), after(zero, 10.0));
        assert_eq!(step, Some(Some(next)));
    }

    #[test]
    fn a_little_beside_is_still_the_same() {
        let zero = Instant::now();
        let told = beat(900, 120.0, zero);
        let holds = |bpm, seconds| told.holds(&beat(900, bpm, after(zero, seconds)));
        // A quarter of a beat takes an eighth of a second.
        assert!(holds(120.5, 0.0) && holds(119.5, 0.0) && holds(120.0, 0.125));
        assert!(!holds(120.6, 0.0) && !holds(119.4, 0.0) && !holds(120.0, 0.13));
        assert!(holds(120.0, 0.375) && !holds(120.0, 0.37));
    }

    #[test]
    fn the_lights_run_at_the_tempo_that_they_were_told() {
        let zero = Instant::now();
        let told = beat(900, 72.3, zero);
        // The bars of the band, from the same moment on.
        let bar = |count: f64| after(zero, count * 4.0 * 60.0 / 72.0);
        assert!(told.holds(&beat(900, 72.0, bar(10.0))));
        assert!(
            !told.holds(&beat(900, 72.0, bar(20.0))),
            "a third of a beat"
        );
    }

    #[test]
    fn in_a_song_another_tempo_or_beat_has_to_stand() {
        let zero = Instant::now();
        let at = |seconds| after(zero, seconds);
        let mut follower = follower(zero);
        let mut plays = |beat, seconds| follower.step(Band::Plays(beat), at(seconds));
        assert!(plays(beat(900, 83.0, zero), 0.0).is_some());
        // The band slows down.
        for (seconds, bpm) in [(10.0, 82.0), (10.6, 80.0), (11.2, 76.0), (11.8, 72.0)] {
            assert_eq!(plays(beat(900, bpm, zero), seconds), None, "{bpm}");
        }
        let slow = beat(900, 72.0, zero);
        assert_eq!(plays(slow, 12.7), None);
        assert_eq!(plays(slow, 12.8), Some(Some(slow)));
        // It jumps a third of a beat beside.
        let beside = beat(900, 72.0, at(20.0 / 72.0));
        assert_eq!(plays(beside, 14.0), None);
        assert_eq!(plays(slow, 14.5), None, "only for a moment");
        assert_eq!(plays(beside, 15.0), None);
        assert_eq!(plays(beside, 16.0), Some(Some(beside)));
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
        let beat = beat(900, 120.0, after(zero, 10.0));
        let next = |seconds| beat.next_one(after(zero, seconds)).as_secs_f64();
        for (seconds, wait) in [(9.5, 0.5), (0.5, 1.5), (10.5, 1.5), (31.0, 1.0)] {
            assert!((next(seconds) - wait).abs() < 1e-6, "{seconds}");
        }
    }
}
