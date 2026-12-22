//! A thread with a short queue in front of it.

use std::ops::ControlFlow;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;

/// Items are worked on one after another by a thread of its own. [`Outbox::offer`] never waits.
pub struct Outbox<T> {
    queue: Option<SyncSender<T>>,
    thread: Option<JoinHandle<()>>,
}

/// Why an item was not taken; it comes back.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused<T> {
    /// The queue is full: the work is slower than the offers.
    Full(T),
    /// The work has ended.
    Ended(T),
}

impl<T: Send + 'static> Outbox<T> {
    /// `depth` items may wait for `work`. The thread ends when `work` breaks or the outbox is
    /// dropped; items that wait at the drop are still worked on.
    pub fn spawn(
        name: &str,
        depth: usize,
        mut work: impl FnMut(T) -> ControlFlow<()> + Send + 'static,
    ) -> std::io::Result<Outbox<T>> {
        let (queue, items) = sync_channel::<T>(depth);
        let thread = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                for item in items {
                    if work(item).is_break() {
                        break;
                    }
                }
            })?;
        Ok(Outbox {
            queue: Some(queue),
            thread: Some(thread),
        })
    }

    pub fn offer(&self, item: T) -> Result<(), Refused<T>> {
        match &self.queue {
            Some(queue) => queue.try_send(item).map_err(|refused| match refused {
                TrySendError::Full(item) => Refused::Full(item),
                TrySendError::Disconnected(item) => Refused::Ended(item),
            }),
            None => Err(Refused::Ended(item)),
        }
    }
}

impl<T> Drop for Outbox<T> {
    fn drop(&mut self) {
        self.queue = None;
        if let Some(thread) = self.thread.take() {
            // An Err here is a panic of the work; it was already reported by the panic hook.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    #[test]
    fn items_are_worked_on_in_order_and_none_is_lost_at_the_end() {
        let (done, seen) = channel();
        let outbox = Outbox::spawn("test", 8, move |n: u32| {
            std::thread::sleep(Duration::from_millis(1));
            done.send(n).unwrap();
            ControlFlow::Continue(())
        })
        .unwrap();
        for n in 0..8 {
            outbox.offer(n).unwrap();
        }
        drop(outbox);
        // `try_iter`: at the end of the drop everything is done already.
        assert_eq!(
            seen.try_iter().collect::<Vec<_>>(),
            (0..8).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_slow_output_never_holds_up_the_one_who_offers() {
        let (release, wait) = channel::<()>();
        let outbox = Outbox::spawn("test", 2, move |_: u32| {
            wait.recv().unwrap();
            ControlFlow::Continue(())
        })
        .unwrap();
        // The work stands still. One item is in its hands, two wait, the rest is refused.
        let start = Instant::now();
        let mut taken = 0;
        while taken < 3 && start.elapsed() < Duration::from_secs(5) {
            taken += u32::from(outbox.offer(taken).is_ok());
        }
        assert_eq!(taken, 3);
        let start = Instant::now();
        for n in 0..1000 {
            assert_eq!(outbox.offer(n), Err(Refused::Full(n)));
        }
        assert!(start.elapsed() < Duration::from_millis(500), "it waited");
        for _ in 0..3 {
            release.send(()).unwrap();
        }
    }

    #[test]
    fn after_the_work_ended_every_offer_says_so() {
        let outbox = Outbox::spawn("test", 1, |_: u32| ControlFlow::Break(())).unwrap();
        outbox.offer(1).unwrap();
        let start = Instant::now();
        while outbox.offer(2) != Err(Refused::Ended(2)) {
            assert!(start.elapsed() < Duration::from_secs(5), "never ended");
            std::thread::yield_now();
        }
    }
}
