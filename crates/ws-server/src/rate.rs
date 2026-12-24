//! How fast the pictures go out.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The pictures of so long a time are counted. Long enough that a few late ones do not matter,
/// short enough that a stream that stands still is told after half a second.
const WHILE: Duration = Duration::from_secs(10);

/// The times of the pictures of the last while.
#[derive(Debug, Default)]
pub struct Rate {
    /// The stream is open since then.
    since: Option<Instant>,
    sent: VecDeque<Instant>,
}

impl Rate {
    /// The stream was opened now, or there is none.
    pub fn begin(&mut self, since: Option<Instant>) {
        self.since = since;
        self.sent.clear();
    }

    pub fn sent(&mut self, at: Instant) {
        self.sent.push_back(at);
        self.forget(at);
    }

    fn forget(&mut self, now: Instant) {
        let old = |at: &Instant| now.saturating_duration_since(*at) >= WHILE;
        while self.sent.front().is_some_and(old) {
            self.sent.pop_front();
        }
    }

    /// When the last picture went out, if that was in the last while.
    pub fn last(&self) -> Option<Instant> {
        self.sent.back().copied()
    }

    /// Pictures a second over the last while; `None` until the stream is open for that long.
    pub fn rate(&mut self, now: Instant) -> Option<f32> {
        self.forget(now);
        let open = now.saturating_duration_since(self.since?);
        (open >= WHILE).then(|| self.sent.len() as f32 / WHILE.as_secs_f32())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: Duration = Duration::from_millis(20);

    #[test]
    fn it_counts_the_pictures_of_the_last_while() {
        let start = Instant::now();
        let mut rate = Rate::default();
        assert_eq!(rate.rate(start), None, "there is no stream");
        rate.begin(Some(start));
        let mut now = start;
        for _ in 0..1_000 {
            now += PICTURE;
            rate.sent(now);
            let known = now - start >= WHILE;
            assert_eq!(rate.rate(now), known.then_some(50.0), "{:?}", now - start);
        }
        assert_eq!(rate.sent.len(), 500, "older ones are forgotten");
        // It stands still.
        assert_eq!(rate.rate(now + WHILE / 20), Some(47.5));
        assert_eq!(rate.rate(now + WHILE), Some(0.0));

        // A new stream has no past.
        assert_eq!(rate.last(), None);
        rate.sent(now - PICTURE);
        rate.sent(now);
        assert_eq!(rate.last(), Some(now));
        rate.begin(Some(now));
        assert_eq!(rate.last(), None);
        assert_eq!(rate.rate(now + WHILE - PICTURE), None);
        assert_eq!(rate.rate(now + WHILE), Some(0.0));
        rate.begin(None);
        assert_eq!(rate.rate(now + WHILE), None);
    }
}
