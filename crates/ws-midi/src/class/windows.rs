//! The priority class as Windows has it.

use windows::Win32::System::Threading::{
    GetCurrentProcess, GetPriorityClass, PROCESS_CREATION_FLAGS, SetPriorityClass,
};

/// 0 when it cannot be read.
#[allow(unsafe_code)] // two plain calls about this program
pub fn read() -> u32 {
    unsafe { GetPriorityClass(GetCurrentProcess()) }
}

#[allow(unsafe_code)] // two plain calls about this program
pub fn set(class: u32) -> Result<(), String> {
    unsafe { SetPriorityClass(GetCurrentProcess(), PROCESS_CREATION_FLAGS(class)) }
        .map_err(|e| e.to_string())
}
