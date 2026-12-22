//! What the engine and the output say about themselves. They write about once a second, readers
//! copy; nobody holds the lock while working.

use crate::VERSION;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use ws_api::{Engine, EngineState, Output, Status};

pub struct Board {
    started: Instant,
    engine: Mutex<Engine>,
    output: Mutex<Output>,
}

impl Default for Board {
    fn default() -> Board {
        Board {
            started: Instant::now(),
            engine: Mutex::default(),
            output: Mutex::default(),
        }
    }
}

/// A thread that panicked while writing has at worst left an older value.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Board {
    pub fn status(&self) -> Status {
        Status {
            version: VERSION.into(),
            uptime_s: self.started.elapsed().as_secs(),
            engine: lock(&self.engine).clone(),
            output: lock(&self.output).clone(),
        }
    }

    pub fn engine(&self, write: impl FnOnce(&mut Engine)) {
        write(&mut lock(&self.engine));
    }

    pub fn output(&self, write: impl FnOnce(&mut Output)) {
        write(&mut lock(&self.output));
    }

    /// The engine starts from the beginning. The reason of the last failure stays until it draws,
    /// so that an engine that fails again and again does not hide it half of the time.
    pub fn starting(&self) {
        self.engine(|engine| {
            *engine = Engine {
                error: engine.error.take(),
                ..Engine::default()
            }
        });
        self.output(|output| *output = Output::default());
    }

    pub fn failed(&self, error: String) {
        self.engine(|engine| {
            engine.state = EngineState::Failed;
            engine.error = Some(error);
        });
        self.output(|output| output.state = Default::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::OutputState;

    #[test]
    fn a_failure_stays_visible_while_the_engine_starts_again() {
        let board = Board::default();
        board.engine(|engine| (engine.state, engine.pictures) = (EngineState::Drawing, 100));
        board.output(|output| (output.state, output.sent) = (OutputState::Sending, 100));
        board.failed("no card".into());
        let status = board.status();
        assert_eq!(status.engine.state, EngineState::Failed);
        assert_eq!(
            status.output.state,
            OutputState::Starting,
            "it does not send"
        );
        assert_eq!(
            status.engine.pictures, 100,
            "how far it came is still known"
        );
        board.starting();
        let status = board.status();
        assert_eq!(status.engine.state, EngineState::Starting);
        assert_eq!(status.engine.error.as_deref(), Some("no card"));
        assert_eq!((status.engine.pictures, status.output.sent), (0, 0));
    }
}
