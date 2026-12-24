//! Whether something that comes again and again still comes.

use std::time::{Duration, Instant};

/// Longer than a pause of a program that works (0.74 s at the worst, #2), and than a receiver
/// needs for its first picture.
const LATE: Duration = Duration::from_secs(3);

pub struct Beat {
    /// When it came last, or since when it is awaited.
    last: Instant,
    came: bool,
}

impl Beat {
    pub fn awaited(now: Instant) -> Beat {
        Beat {
            last: now,
            came: false,
        }
    }

    pub fn comes(&mut self, now: Instant) {
        (self.last, self.came) = (now, true);
    }

    /// `None` while it may only be too early for the first one.
    pub fn goes_on(&self, now: Instant) -> Option<bool> {
        match now - self.last > LATE {
            true => Some(false),
            false => self.came.then_some(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_on_until_the_next_one_is_late() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut beat = Beat::awaited(start);
        assert_eq!(beat.goes_on(at(3000)), None, "the first one may still come");
        assert_eq!(beat.goes_on(at(3001)), Some(false));
        beat.comes(at(5000));
        assert_eq!(beat.goes_on(at(8000)), Some(true));
        assert_eq!(beat.goes_on(at(8001)), Some(false));
        beat.comes(at(9000));
        assert_eq!(beat.goes_on(at(9000)), Some(true), "it goes on again");
    }
}
