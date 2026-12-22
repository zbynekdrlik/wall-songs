//! When the next picture is due.

use std::time::Duration;

/// The clock of the pictures. Picture `n` is due exactly `n / fps` after the start, so the pace
/// never drifts, and a delay is not made up for by a hurry: the pictures that were missed are
/// left out.
pub struct Pace {
    fps: u32,
    next: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    /// Since the start.
    pub at: Duration,
    /// Pictures left out just before this one.
    pub missed: u64,
}

impl Pace {
    pub fn new(fps: u32) -> Pace {
        Pace { fps, next: 0 }
    }

    /// When the next picture is due.
    pub fn next(&self) -> Duration {
        self.time_of(self.next)
    }

    /// The picture to draw at `now`, which is at or after [`Pace::next`].
    pub fn take(&mut self, now: Duration) -> Due {
        let mut number = self.next;
        while self.time_of(number + 1) <= now {
            number += 1;
        }
        let missed = number - self.next;
        self.next = number + 1;
        Due {
            at: self.time_of(number),
            missed,
        }
    }

    fn time_of(&self, number: u64) -> Duration {
        let fps = u64::from(self.fps);
        Duration::from_secs(number / fps) + Duration::from_secs(number % fps) / self.fps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn sixty_pictures_are_exactly_one_second_even_after_a_day() {
        let mut pace = Pace::new(60);
        for second in [0, 1, 86_400] {
            pace.next = second * 60;
            assert_eq!(pace.next(), Duration::from_secs(second));
        }
        pace.next = 1;
        assert_eq!(pace.next().as_nanos(), 16_666_666);
    }

    #[test]
    fn on_time_nothing_is_missed() {
        let mut pace = Pace::new(50);
        for n in 0..200 {
            assert_eq!(pace.next(), MS(n * 20));
            let due = pace.take(MS(n * 20 + 19));
            assert_eq!(
                due,
                Due {
                    at: MS(n * 20),
                    missed: 0
                }
            );
        }
    }

    #[test]
    fn a_delay_leaves_pictures_out_and_the_pace_goes_on() {
        let mut pace = Pace::new(50);
        pace.take(MS(0));
        assert_eq!(
            pace.take(MS(85)),
            Due {
                at: MS(80),
                missed: 3
            }
        );
        assert_eq!(pace.next(), MS(100));
        assert_eq!(
            pace.take(MS(100)),
            Due {
                at: MS(100),
                missed: 0
            }
        );
    }
}
