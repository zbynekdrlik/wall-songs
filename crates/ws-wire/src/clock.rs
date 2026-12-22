//! The clock of the computer that every program on it reads the same. `Instant` is the same clock,
//! but it does not give its number away.

use std::time::{Duration, Instant};

/// Nanoseconds since some moment before the computer started.
#[cfg(unix)]
pub fn now() -> i64 {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    now.tv_sec * 1_000_000_000 + now.tv_nsec
}

/// Nanoseconds since some moment before the computer started.
#[cfg(windows)]
#[allow(unsafe_code)] // two plain calls that fill a number
pub fn now() -> i64 {
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let (mut ticks, mut second) = (0, 0);
    // Both are written by the calls, which cannot fail since Windows XP.
    let read = unsafe {
        QueryPerformanceFrequency(&mut second).and_then(|()| QueryPerformanceCounter(&mut ticks))
    };
    if read.is_err() || second == 0 {
        return 0;
    }
    (i128::from(ticks) * 1_000_000_000 / i128::from(second)) as i64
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
    }

    #[test]
    fn a_moment_is_found_again() {
        let (before, at, after) = (Instant::now(), now(), Instant::now());
        std::thread::sleep(Duration::from_millis(20));
        let found = instant(at);
        // The two clocks are read one after the other.
        let near = Duration::from_millis(5);
        assert!(found + near >= before && found <= after + near);
        assert!(found.elapsed() >= Duration::from_millis(15));

        let soon = instant(now() + 1_000_000_000);
        assert!(soon <= Instant::now(), "never in the future");
        assert!(
            instant(i64::MIN) <= Instant::now(),
            "a number that cannot be"
        );
    }
}
