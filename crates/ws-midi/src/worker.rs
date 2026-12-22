//! A thread that ends when its owner lets go of it.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

/// Dropping it stops the thread and waits for its end.
pub struct Worker {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

/// The side of the thread.
pub(crate) struct Stop(Receiver<()>);

impl Stop {
    /// Waits; `true` when the thread has to end now.
    pub(crate) fn after(&self, time: Duration) -> bool {
        self.0.recv_timeout(time) != Err(RecvTimeoutError::Timeout)
    }
}

impl Worker {
    pub(crate) fn spawn(
        name: &str,
        work: impl FnOnce(Stop) + Send + 'static,
    ) -> std::io::Result<Worker> {
        let (stop, stopped) = channel();
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || work(Stop(stopped)))?;
        Ok(Worker {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            // A panic was written by the panic hook already; there is nothing to add here.
            let _ = thread.join();
        }
    }
}
