//! A library that tells as nstack does, for the test of `notes.rs`.

#![allow(unsafe_code)] // it is called as a library in C is

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null;

type Tell = unsafe extern "C" fn(user: *mut c_void, wrong: c_int, what: *const c_char);

/// # Safety
/// `tell` is called with `user` before this returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nstack_log(tell: Option<Tell>, user: *mut c_void) {
    let Some(tell) = tell else { return };
    for (wrong, what) in [
        (0, c"teller 1.0".as_ptr()),
        (1, null()),
        (1, c"TXT: a listener is gone".as_ptr()),
    ] {
        // SAFETY: as the caller promises.
        unsafe { tell(user, wrong, what) };
    }
}
