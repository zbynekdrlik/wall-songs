//! The priority class as Windows has it.

use windows::Win32::System::Threading::{
    GetCurrentProcess, GetPriorityClass, PROCESS_CREATION_FLAGS, SetPriorityClass,
};

/// The class the program had when this was made; 0 when it could not be read.
pub struct Class(u32);

impl Class {
    pub fn now() -> Class {
        Class(read())
    }

    /// Puts it back when something else has changed it.
    pub fn keep(&self) {
        let found = read();
        if self.0 == 0 || found == self.0 {
            return;
        }
        let (class, found) = (format!("{:#x}", self.0), format!("{found:#x}"));
        match set(self.0) {
            Ok(()) => tracing::info!(class, found, "the priority of the program is put back"),
            Err(error) => tracing::warn!(class, found, error, "the priority stays as it is"),
        }
    }
}

/// 0 when it cannot be read.
#[allow(unsafe_code)] // two plain calls about this program
fn read() -> u32 {
    unsafe { GetPriorityClass(GetCurrentProcess()) }
}

#[allow(unsafe_code)] // two plain calls about this program
fn set(class: u32) -> Result<(), String> {
    unsafe { SetPriorityClass(GetCurrentProcess(), PROCESS_CREATION_FLAGS(class)) }
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{read, set};
    use crate::note::Sink;
    use crate::port::{Inputs, listen};
    use std::sync::Arc;
    use std::sync::mpsc::{Sender, channel};
    use std::time::{Duration, Instant};
    use windows::Win32::System::Threading::{HIGH_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};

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
