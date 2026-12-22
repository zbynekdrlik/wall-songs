//! Notes from a list, at their times. They go the same way as those from a port.

use crate::note::{Heard, Note, Sink};
use crate::worker::Worker;
use std::time::{Duration, Instant};

/// How often it is asked whether everything is ready.
const ASK: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Played {
    /// The moment from which the times of the list count.
    Begun(Instant),
    Ended,
}

/// Plays the notes once, as soon as `ready` says so. Every note carries the moment it belongs to,
/// not the moment this thread woke up, so the times between the notes are exactly those of the
/// list. `notes` are in the order of their times.
pub fn play(
    notes: Vec<(Duration, Note)>,
    ready: impl Fn() -> bool + Send + 'static,
    hear: Sink,
    mut told: impl FnMut(Played) + Send + 'static,
) -> std::io::Result<Worker> {
    Worker::spawn("replay", move |stop| {
        while !ready() {
            if stop.after(ASK) {
                return;
            }
        }
        let start = Instant::now();
        told(Played::Begun(start));
        for (time, note) in notes {
            let at = start + time;
            if stop.after(at.saturating_duration_since(Instant::now())) {
                return;
            }
            hear(Heard { at, note });
        }
        told(Played::Ended);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;

    const PATIENCE: Duration = Duration::from_secs(30);

    fn note(number: u8) -> Note {
        Note {
            channel: 14,
            number,
            velocity: 100,
        }
    }

    #[test]
    fn notes_come_in_their_order_with_exactly_the_times_of_the_list() {
        let times = [0, 0, 30, 45].map(Duration::from_millis);
        let list: Vec<_> = times.iter().zip(1..).map(|(t, n)| (*t, note(n))).collect();
        let (hear, heard) = channel();
        let (tell, told) = channel();
        let ready = Arc::new(AtomicBool::new(false));
        let asked = ready.clone();
        let _player = play(
            list,
            move || asked.load(Ordering::Relaxed),
            Arc::new(move |note| hear.send((note, Instant::now())).unwrap()),
            move |played| tell.send(played).unwrap(),
        );
        assert!(
            heard.recv_timeout(Duration::from_millis(150)).is_err(),
            "it is not ready yet"
        );
        ready.store(true, Ordering::Relaxed);
        let Ok(Played::Begun(start)) = told.recv_timeout(PATIENCE) else {
            panic!("it does not begin");
        };
        let got = [(); 4].map(|()| heard.recv_timeout(PATIENCE).unwrap());
        assert_eq!(told.recv_timeout(PATIENCE), Ok(Played::Ended));
        assert_eq!(got.map(|(heard, _)| heard.note.number), [1, 2, 3, 4]);
        assert_eq!(got.map(|(heard, _)| heard.at - start), times);
        for (heard, came) in got {
            assert!(came >= heard.at, "never before its time");
        }
    }

    #[test]
    fn it_can_be_stopped_in_a_long_pause() {
        let (tell, told) = channel();
        let start = Instant::now();
        let player = play(
            vec![(Duration::from_secs(3600), note(1))],
            || true,
            Arc::new(|_| panic!("it was stopped")),
            move |played| tell.send(played).unwrap(),
        );
        let begun = told.recv_timeout(PATIENCE);
        assert!(matches!(begun, Ok(Played::Begun(_))), "{begun:?}");
        drop(player);
        assert!(start.elapsed() < PATIENCE);
        assert!(told.recv().is_err(), "it did not get to the end");
    }
}
