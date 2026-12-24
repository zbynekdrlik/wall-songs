//! The priority class of this program. The MIDI library of Windows raises the whole program when it
//! opens a port on a PC that does without MMCSS (`EnableMmcss` in microsoft/MIDI). Then every
//! thread of ours, also one that only prepares songs, goes before the programs that hear the band.

#[cfg(windows)]
mod windows;

/// The class the program had when this was made. Only Windows has them.
pub struct Class(#[cfg(windows)] u32);

#[cfg(windows)]
impl Class {
    pub fn now() -> Class {
        Class(windows::read())
    }

    /// Puts it back when something else has changed it.
    pub fn keep(&self) {
        let found = windows::read();
        if self.0 == 0 || found == self.0 {
            return;
        }
        let (class, found) = (format!("{:#x}", self.0), format!("{found:#x}"));
        match windows::set(self.0) {
            Ok(()) => tracing::info!(class, found, "the priority of the program is put back"),
            Err(error) => tracing::warn!(class, found, error, "the priority stays as it is"),
        }
    }
}

#[cfg(not(windows))]
impl Class {
    pub fn now() -> Class {
        Class()
    }

    pub fn keep(&self) {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::windows::{read, set};
    use crate::note::Sink;
    use crate::port::{Inputs, listen};
    use ::windows::Win32::System::Threading::{HIGH_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};
    use std::sync::Arc;
    use std::sync::mpsc::{Sender, channel};
    use std::time::{Duration, Instant};

    /// Does with the program what the library of Windows does.
    struct Raising(Sender<u32>);

    impl Inputs for Raising {
        type Open = ();

        fn names(&mut self) -> Result<Vec<String>, String> {
            Ok(vec!["Ableton-FOH".into()])
        }

        fn open(&mut self, _: &str, _: Sink) -> Result<(), String> {
            set(HIGH_PRIORITY_CLASS.0)?;
            self.0.send(read()).map_err(|e| e.to_string())
        }
    }

    #[test]
    fn an_open_port_leaves_the_program_its_class() {
        set(NORMAL_PRIORITY_CLASS.0).unwrap();
        let (tell, raised) = channel();
        let hear: Sink = Arc::new(|_| {});
        let _listener = listen(Raising(tell), "Ableton".into(), hear, |_| {}).unwrap();
        let patience = Duration::from_secs(30);
        assert_eq!(raised.recv_timeout(patience), Ok(HIGH_PRIORITY_CLASS.0));
        let start = Instant::now();
        while read() != NORMAL_PRIORITY_CLASS.0 {
            assert!(start.elapsed() < patience, "the class stays {:#x}", read());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
