//! The priority class of this program. The MIDI library of Windows raises the whole program when it
//! opens a port on a PC that does without MMCSS (`EnableMmcss` in microsoft/MIDI). Then every
//! thread of ours, also one that only prepares songs, goes before the programs that hear the band.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::Class;

/// Only Windows has them.
#[cfg(not(windows))]
pub struct Class;

#[cfg(not(windows))]
impl Class {
    pub fn now() -> Class {
        Class
    }

    pub fn keep(&self) {}
}
