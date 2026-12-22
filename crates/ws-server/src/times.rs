//! How long something takes, over any number of pictures in a fixed memory.

use std::time::Duration;
use ws_api::Spread;

/// The width of a bucket: the times are known to a twentieth of a millisecond.
const STEP: Duration = Duration::from_micros(50);
/// Times over 200 ms are counted in the last bucket; the longest one is kept exactly.
const BUCKETS: usize = 4000;

pub struct Times {
    counts: Vec<u64>,
    total: u64,
    max: Duration,
}

impl Default for Times {
    fn default() -> Times {
        Times {
            counts: vec![0; BUCKETS],
            total: 0,
            max: Duration::ZERO,
        }
    }
}

impl Times {
    pub fn add(&mut self, time: Duration) {
        let bucket = (time.as_nanos() / STEP.as_nanos()) as usize;
        self.counts[bucket.min(BUCKETS - 1)] += 1;
        self.total += 1;
        self.max = self.max.max(time);
    }

    pub fn spread(&self) -> Spread {
        Spread {
            p50: self.percentile(50),
            p99: self.percentile(99),
            max: milliseconds(self.max),
        }
    }

    /// The upper end of the bucket that holds the percentile, but never over the longest time.
    fn percentile(&self, percent: u64) -> f32 {
        let wanted = (self.total * percent).div_ceil(100);
        let mut seen = 0;
        for (bucket, count) in self.counts.iter().enumerate() {
            seen += count;
            if seen >= wanted && seen > 0 {
                return milliseconds((STEP * (bucket as u32 + 1)).min(self.max));
            }
        }
        0.0
    }
}

pub fn milliseconds(time: Duration) -> f32 {
    time.as_secs_f32() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_measured_is_zero() {
        assert_eq!(Times::default().spread(), Spread::default());
    }

    #[test]
    fn the_percentiles_are_those_of_the_times() {
        let mut times = Times::default();
        for ms in 1..=100 {
            times.add(Duration::from_millis(ms));
        }
        let Spread { p50, p99, max } = times.spread();
        assert!((p50 - 50.0).abs() < 0.06, "{p50}");
        assert!((p99 - 99.0).abs() < 0.06, "{p99}");
        assert_eq!(max, 100.0);
    }

    #[test]
    fn one_long_time_is_the_maximum_and_not_the_median() {
        let mut times = Times::default();
        for _ in 0..999 {
            times.add(Duration::from_micros(2010));
        }
        times.add(Duration::from_secs(3));
        let Spread { p50, p99, max } = times.spread();
        assert!((p50 - 2.05).abs() < 1e-4 && p50 == p99, "{p50} {p99}");
        assert_eq!(max, 3000.0);
    }

    #[test]
    fn a_percentile_is_never_over_the_longest_time() {
        let mut times = Times::default();
        times.add(Duration::from_micros(1));
        assert_eq!(times.spread().p99, 0.001);
    }
}
