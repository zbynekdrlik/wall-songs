//! The way of a picture out: an NDI stream with a thread of its own, so that who draws never waits
//! for it. The texts have one, and so have the backgrounds. The same picture goes to [`spout`]
//! when the configuration asks for it.

use crate::board::Outgoing;
use crate::config::Config;
use crate::guard::Heart;
use crate::pace::Every;
use crate::spout::{self, Way};
use crate::times::{Times, milliseconds};
use ndi_stream::{Frame, Outbox, Stream};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use ws_engine::{Drawn, RING};

/// How often the counters go to the board.
const REPORT: Duration = Duration::from_secs(1);
/// zbynekdrlik/wall-songs#2: the wall must never wait longer than this for a picture.
const LONG_GAP: Duration = Duration::from_millis(50);

/// A picture on its way out.
pub struct Job {
    pub drawn: Drawn,
    pub due: Instant,
}

/// Opens the NDI stream and the thread that feeds it. Without NDI the pictures are still drawn
/// and collected, so that the state shows what is wrong and what works. `over_spout` is the name
/// of the same pictures there.
pub fn open(
    name: &str,
    over_spout: Option<&str>,
    config: &Config,
    board: &Arc<Outgoing>,
) -> Result<Outbox<Job>, String> {
    let stream = match Stream::open(name, None, config.fps, config.ndi.runtime.as_deref()) {
        Ok(stream) => {
            info!(name, runtime = stream.runtime(), "NDI stream open");
            board.sending(stream.runtime(), Instant::now());
            Some(stream)
        }
        Err(e) => {
            error!(name, error = %e, "nothing is sent");
            board.unavailable(e.to_string());
            None
        }
    };
    board.write(|output| output.name = name.into());
    let spout = over_spout.map(|name| spout::open(name, board));
    let spout = spout.transpose().map_err(|e| e.to_string())?;

    let mut sending = Sending {
        name: name.into(),
        stream,
        spout,
        board: board.clone(),
        sent: Sent::default(),
        ready: Times::default(),
        send: Times::default(),
        report: Every::new(REPORT, Instant::now()),
        heart: board.guard.heart(format!("the sending of {name}")),
    };
    let work = move |job: Job| match sending.send(job) {
        Ok(()) => {
            sending.heart.beat();
            ControlFlow::Continue(())
        }
        Err(e) => {
            sending.board.unavailable(e);
            ControlFlow::Break(())
        }
    };
    Outbox::spawn("output", RING, work).map_err(|e| e.to_string())
}

/// The state of the output thread.
struct Sending {
    name: String,
    stream: Option<Stream>,
    spout: Option<Way>,
    board: Arc<Outgoing>,
    sent: Sent,
    ready: Times,
    send: Times,
    report: Every,
    heart: Arc<Heart>,
}

impl Sending {
    fn send(&mut self, job: Job) -> Result<(), String> {
        let picture = Arc::new(job.drawn.wait().map_err(|e| e.to_string())?);
        let handed = Instant::now();
        if let Some(spout) = &self.spout {
            // One that is still busy leaves this picture out.
            let _ = spout.offer(picture.clone());
        }
        self.ready.add(handed.saturating_duration_since(job.due));
        let frame = Frame {
            width: picture.width,
            height: picture.height,
            stride: picture.stride(),
            rgba: picture.rgba(),
            solid: picture.solid,
        };
        if let Some(stream) = &self.stream {
            stream.send(frame).map_err(|e| e.to_string())?;
            self.send.add(handed.elapsed());
            self.board.sent(handed);
            if let Some(gap) = self.sent.add(handed) {
                warn!(
                    name = self.name,
                    gap_ms = milliseconds(gap),
                    "a long gap between two pictures"
                );
            }
        }
        // After it went out, so that the wall never waits for a page.
        self.board.copies.pass(handed, &frame);
        if self.report.due(handed) {
            let receivers = self.stream.as_ref().map_or(0, Stream::receivers);
            self.board.write(|output| {
                output.receivers = receivers;
                output.sent = self.sent.count;
                output.ready = self.ready.spread();
                output.send = self.send.spread();
                output.longest_gap_ms = milliseconds(self.sent.longest);
                output.long_gaps = self.sent.long;
            });
        }
        Ok(())
    }
}

/// The pictures sent and the times between them.
#[derive(Default)]
struct Sent {
    count: u64,
    last: Option<Instant>,
    longest: Duration,
    long: u64,
}

impl Sent {
    /// Returns the gap before this picture when it was too long.
    fn add(&mut self, now: Instant) -> Option<Duration> {
        self.count += 1;
        let gap = now - self.last.replace(now)?;
        self.longest = self.longest.max(gap);
        let too_long = gap > LONG_GAP;
        self.long += u64::from(too_long);
        too_long.then_some(gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_gap_over_fifty_milliseconds_is_long() {
        let start = Instant::now();
        let mut sent = Sent::default();
        let mut at = |ms| sent.add(start + Duration::from_millis(ms));
        assert_eq!(at(1000), None, "nothing before the first picture");
        assert_eq!(at(1017), None);
        assert_eq!(at(1067), None, "exactly 50 ms");
        assert_eq!(at(1118), Some(Duration::from_millis(51)));
        assert_eq!(at(1130), None);
        assert_eq!((sent.longest, sent.long), (Duration::from_millis(51), 1));
        assert_eq!(sent.count, 5);
    }
}
