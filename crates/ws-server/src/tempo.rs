//! The tempo as Ableton tells it: at the start of a song it taps the beat, the same way as for
//! Arena. The taps are eight, one a beat, and a few milliseconds off (zbynekdrlik/wall-songs#4).

use std::time::{Duration, Instant};

/// A longer pause between two taps begins a new count: 33 beats a minute is slower than any song.
const PAUSE: Duration = Duration::from_millis(1800);
/// The first tap comes together with the note of the song, and up to 50 ms early: it only starts
/// the count.
const LEFT_OUT: usize = 1;
/// So many taps after the first one are enough to tell the tempo.
const ENOUGH: usize = 3;

/// The beats, as a straight line through the taps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tempo {
    pub bpm: f64,
}

/// The taps of the count that goes on or was the last one.
#[derive(Debug, Default)]
pub struct Taps(Vec<Instant>);

impl Taps {
    pub fn tap(&mut self, at: Instant) {
        let last = self.0.last();
        if last.is_some_and(|last| at.saturating_duration_since(*last) > PAUSE) {
            self.0.clear();
        }
        self.0.push(at);
    }

    /// Another song: taps of the one before it are not for it. The note of the song and its first
    /// tap come together, in any order.
    pub fn another_song(&mut self, at: Instant) {
        const TOGETHER: Duration = Duration::from_millis(100);
        let together = |tap: &Instant| at.saturating_duration_since(*tap) <= TOGETHER;
        self.0.retain(together);
    }

    /// The tempo, once there are taps enough. The line with the smallest squares: a tap that came
    /// a little late moves it less than it would move the average of the gaps.
    pub fn tempo(&self) -> Option<Tempo> {
        let taps = self.0.get(LEFT_OUT..)?;
        if taps.len() < ENOUGH {
            return None;
        }
        let seconds = |tap: &Instant| (*tap - taps[0]).as_secs_f64();
        let middle = (taps.len() - 1) as f64 / 2.0;
        let (mut up, mut down) = (0.0, 0.0);
        for (beat, tap) in taps.iter().enumerate() {
            let from_middle = beat as f64 - middle;
            up += from_middle * seconds(tap);
            down += from_middle * from_middle;
        }
        let beat = up / down;
        (beat > 0.0).then_some(Tempo { bpm: 60.0 / beat })
    }
}

impl Tempo {
    /// How much faster than its file the song is played. Who taps every second beat, or two taps
    /// a beat, means the same tempo: the nearest one counts.
    pub fn faster_than(self, bpm: f64) -> f64 {
        let far = |ratio: &f64| ratio.log2().abs();
        [self.bpm / 2.0, self.bpm, self.bpm * 2.0]
            .map(|tapped| tapped / bpm)
            .into_iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(1.0)
    }
}

/// So many beats a minute a song goes, by the `bpm` of its file and by what was tapped for it.
pub fn of_song(file: Option<f64>, tapped: Option<f64>) -> Option<f64> {
    match (file, tapped) {
        (Some(file), Some(bpm)) => Some(file * Tempo { bpm }.faster_than(file)),
        (file, tapped) => tapped.or(file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tapped(at: &[f64]) -> Taps {
        let start = Instant::now();
        let mut taps = Taps::default();
        for at in at {
            taps.tap(start + Duration::from_secs_f64(*at));
        }
        taps
    }

    fn bpm(at: &[f64]) -> Option<f64> {
        let tempo = tapped(at).tempo()?;
        Some((tempo.bpm * 100.0).round() / 100.0)
    }

    #[test]
    fn eight_taps_of_ableton_give_the_tempo_of_the_song() {
        // As they came on the songs PC on 22 December 2026.
        let slow = [
            33.5767, 34.3673, 35.108, 35.8486, 36.5892, 37.3318, 38.0713, 38.8123,
        ];
        let fast = [
            9.758, 10.2277, 10.6968, 11.1637, 11.6333, 12.1009, 12.5707, 13.0402,
        ];
        let near = |at: &[f64], song: f64| (bpm(at).unwrap() - song).abs() < 0.06;
        assert!(near(&slow, 81.0), "{:?}", bpm(&slow));
        assert!(near(&fast, 128.0), "{:?}", bpm(&fast));
    }

    #[test]
    fn the_first_tap_does_not_count_and_three_more_are_needed() {
        assert_eq!(bpm(&[]), None);
        assert_eq!(bpm(&[0.2, 1.0, 1.5]), None);
        assert_eq!(bpm(&[0.2, 1.0, 1.5, 2.0]), Some(120.0));
    }

    #[test]
    fn a_tap_that_comes_late_moves_the_tempo_only_a_little() {
        let off = bpm(&[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.51]).unwrap();
        assert!(
            (119.7..119.8).contains(&off),
            "the average says 119.6: {off}"
        );
    }

    #[test]
    fn a_pause_begins_a_new_count() {
        let first = [0.0, 0.5, 1.0, 1.5];
        assert_eq!(bpm(&first), Some(120.0));
        let again = [0.0, 0.5, 1.0, 1.5, 3.4, 4.4, 5.4];
        assert_eq!(bpm(&again), None, "only three taps of the new count");
        let again = [0.0, 0.5, 1.0, 1.5, 3.4, 4.4, 5.4, 6.4];
        assert_eq!(bpm(&again), Some(60.0));
        let slow = [0.0, 1.8, 3.6, 5.4];
        assert_eq!(bpm(&slow), Some(33.33), "the slowest one that is one count");
    }

    #[test]
    fn taps_at_one_moment_are_no_tempo() {
        assert_eq!(bpm(&[1.0, 1.0, 1.0, 1.0]), None);
    }

    #[test]
    fn another_song_keeps_only_the_tap_that_came_with_it() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let song = |tap_first: bool| {
            let mut taps = tapped(&[0.0, 0.5, 1.0, 1.5]);
            taps.0 = [0, 500, 1000, 1500].map(at).to_vec();
            if tap_first {
                taps.tap(at(2000));
                taps.another_song(at(2100));
            } else {
                taps.another_song(at(1999));
                taps.tap(at(2000));
            }
            taps
        };
        for tap_first in [true, false] {
            let mut taps = song(tap_first);
            assert_eq!(taps.0, [at(2000)], "{tap_first}");
            assert_eq!(taps.tempo(), None);
            for tap in [3000, 4000, 5000] {
                taps.tap(at(tap));
            }
            assert_eq!(taps.tempo(), Some(Tempo { bpm: 60.0 }));
        }
    }

    #[test]
    fn half_and_double_taps_mean_the_same_tempo() {
        let faster = |tapped, file| Tempo { bpm: tapped }.faster_than(file);
        assert_eq!(faster(120.0, 120.0), 1.0);
        assert_eq!(faster(126.0, 120.0), 1.05);
        assert_eq!(faster(60.0, 120.0), 1.0);
        assert_eq!(faster(240.0, 120.0), 1.0);
        assert_eq!(faster(63.0, 120.0), 1.05);
        assert_eq!(faster(160.0, 120.0), 160.0 / 120.0);
        assert_eq!(faster(90.0, 120.0), 0.75);
    }

    #[test]
    fn a_song_goes_by_its_taps_whichever_beats_they_are_on() {
        assert_eq!(of_song(None, None), None);
        assert_eq!(of_song(Some(120.0), None), Some(120.0));
        assert_eq!(of_song(None, Some(75.0)), Some(75.0));
        for tapped in [63.0, 126.0, 252.0] {
            let bpm = of_song(Some(120.0), Some(tapped)).unwrap();
            assert!((bpm - 126.0).abs() < 1e-9, "{tapped}: {bpm}");
        }
    }
}
