//! When something is due: the next picture, the next report.

use std::time::{Duration, Instant};

/// The clock of the pictures. Picture `n` is due exactly `n / fps` after the start, so the pace
/// never drifts, and a delay is not made up for by a hurry: the pictures that were missed are
/// left out.
pub struct Pace {
    start: Instant,
    fps: u32,
    next: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    /// The moment it was due.
    pub instant: Instant,
    /// The same since the start.
    pub at: Duration,
    /// Pictures left out just before this one.
    pub missed: u64,
}

impl Pace {
    pub fn new(fps: u32, start: Instant) -> Pace {
        Pace {
            start,
            fps,
            next: 0,
        }
    }

    /// When the next picture is due.
    pub fn next(&self) -> Instant {
        self.start + self.time_of(self.next)
    }

    /// The picture to draw at `now`, which is at or after [`Pace::next`].
    pub fn take(&mut self, now: Instant) -> Due {
        let mut number = self.next;
        while self.start + self.time_of(number + 1) <= now {
            number += 1;
        }
        let missed = number - self.next;
        self.next = number + 1;
        let at = self.time_of(number);
        Due {
            instant: self.start + at,
            at,
            missed,
        }
    }

    fn time_of(&self, number: u64) -> Duration {
        let fps = u64::from(self.fps);
        Duration::from_secs(number / fps) + Duration::from_secs(number % fps) / self.fps
    }
}

/// Something that is done from time to time by a loop that turns more often.
pub struct Every {
    period: Duration,
    last: Instant,
}

impl Every {
    pub fn new(period: Duration, start: Instant) -> Every {
        Every {
            period,
            last: start,
        }
    }

    /// Whether it is to be done now; then the period starts again.
    pub fn due(&mut self, now: Instant) -> bool {
        let due = now.saturating_duration_since(self.last) >= self.period;
        if due {
            self.last = now;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn sixty_pictures_are_exactly_one_second_even_after_a_day() {
        let start = Instant::now();
        let mut pace = Pace::new(60, start);
        for second in [0, 1, 86_400] {
            pace.next = second * 60;
            assert_eq!(pace.next(), start + Duration::from_secs(second));
        }
        pace.next = 1;
        assert_eq!((pace.next() - start).as_nanos(), 16_666_666);
    }

    #[test]
    fn on_time_nothing_is_missed() {
        let start = Instant::now();
        let mut pace = Pace::new(50, start);
        for n in 0..200 {
            assert_eq!(pace.next(), start + MS(n * 20));
            let due = pace.take(start + MS(n * 20 + 19));
            assert_eq!((due.at, due.missed), (MS(n * 20), 0));
            assert_eq!(due.instant, start + due.at);
        }
    }

    #[test]
    fn a_delay_leaves_pictures_out_and_the_pace_goes_on() {
        let start = Instant::now();
        let mut pace = Pace::new(50, start);
        let mut take = |ms| {
            let due = pace.take(start + MS(ms));
            (due.at, due.missed)
        };
        assert_eq!(take(0), (MS(0), 0));
        assert_eq!(take(85), (MS(80), 3));
        assert_eq!(take(100), (MS(100), 0));
    }

    #[test]
    fn a_report_is_due_once_in_a_period() {
        let start = Instant::now();
        let mut every = Every::new(MS(1000), start);
        let mut due = |ms| every.due(start + MS(ms));
        assert_eq!([due(0), due(999), due(1000)], [false, false, true]);
        // It counts from the last time, so a delay is not followed by two reports.
        assert_eq!([due(1001), due(2500), due(3400)], [false, true, false]);
        assert!(due(3500));
    }
}
