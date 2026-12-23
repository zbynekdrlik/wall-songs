//! The clock as Windows has it: a counter and how far it gets in a second. `Instant` and dstack
//! read the same one.

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Nanoseconds since some moment before the computer started.
#[allow(unsafe_code)] // two plain calls that fill a number
pub fn now() -> i64 {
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
