//! The clock of the computer that every program on it reads the same. `Instant` is the same clock,
//! but it does not give its number away.

#[cfg(windows)]
mod counter;

#[cfg(windows)]
pub use counter::now;
use std::time::{Duration, Instant};

/// Nanoseconds since some moment before the computer started.
#[cfg(unix)]
pub fn now() -> i64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    now.tv_sec * 1_000_000_000 + now.tv_nsec
}

/// The `Instant` of a moment of this clock. A moment that has not come yet is now.
pub fn instant(at: i64) -> Instant {
    let (instant, now) = (Instant::now(), now());
    let ago = Duration::from_nanos(u64::try_from(now.saturating_sub(at)).unwrap_or(0));
    instant.checked_sub(ago).unwrap_or(instant)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_like_the_clock_of_the_standard_library() {
        let (start, begin) = (Instant::now(), now());
        std::thread::sleep(Duration::from_millis(50));
        let (end, passed) = (now(), start.elapsed());
        let counted = Duration::from_nanos((end - begin) as u64);
        assert!(counted >= Duration::from_millis(50), "{counted:?}");
        assert!(counted <= passed, "{counted:?} {passed:?}");
        // It counts all the time since then, not only the part of the last second.
        assert!(begin > 1_000_000_000, "{begin}");
    }

    #[test]
    fn a_moment_is_found_again() {
        let start = Instant::now();
        let found = instant(now() - 3_000_000_000);
        let ago = found.elapsed();
        // A busy machine takes its time between the looks at the clocks.
        let most = Duration::from_secs(3) + start.elapsed();
        assert!(
            (Duration::from_secs(3)..=most).contains(&ago),
            "{ago:?} {most:?}"
        );

        let soon = instant(now() + 1_000_000_000);
        assert!(soon <= Instant::now(), "never in the future");
        assert!(
            instant(i64::MIN) <= Instant::now(),
            "a number that cannot be"
        );
    }
}
