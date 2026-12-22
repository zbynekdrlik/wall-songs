//! The engine thread: draws a picture when it is due and hands it to the output thread. Neither
//! ever waits for the other: when the output is slow, pictures are left out and counted.

use crate::board::Board;
use crate::config::Config;
use crate::pace::Pace;
use crate::show::Show;
use crate::times::{Times, milliseconds};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use ws_api::{EngineState, OutputState};
use ws_engine::{Drawn, RING, Renderer};
use ws_ndi::{Frame, Outbox, Refused, Stream};

/// How often the counters go to the board.
const REPORT: Duration = Duration::from_secs(1);
/// How often they go to the log.
const LOG: Duration = Duration::from_secs(60);
/// The pause before a failed engine is started again.
const PAUSE: Duration = Duration::from_secs(5);
/// zbynekdrlik/wall-songs#2: the wall must never wait longer than this for a picture.
const LONG_GAP: Duration = Duration::from_millis(50);

/// The running engine. It stops when this is dropped.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            if thread.join().is_err() {
                error!("the engine thread panicked");
            }
        }
    }
}

/// Starts the engine and keeps it running: after a failure it reads its files and opens the
/// graphics card again.
pub fn start(root: PathBuf, board: Arc<Board>) -> std::io::Result<Running> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let thread = std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                board.starting();
                if let Err(e) = run(&root, &board, &stopped) {
                    error!(error = e, "the engine failed, it starts again in a moment");
                    board.failed(e);
                    std::thread::park_timeout(PAUSE);
                }
            }
        })?;
    Ok(Running {
        stop,
        thread: Some(thread),
    })
}

fn run(root: &Path, board: &Arc<Board>, stop: &AtomicBool) -> Result<(), String> {
    let config = Config::load(root)?;
    let show = Show::load(&config, root)?;
    for note in show.notes() {
        warn!(note, "the show is not exactly as written");
    }
    let mut renderer =
        Renderer::new(show.content(), config.width, config.height).map_err(|e| e.to_string())?;
    info!(
        song = show.title(),
        adapter = renderer.adapter(),
        width = config.width,
        height = config.height,
        fps = config.fps,
        "engine ready"
    );
    // The first picture is the slowest: the graphics card gets its programs with it.
    renderer
        .still(&show.scene(0.0))
        .map_err(|e| e.to_string())?;
    let output = open_output(&config, board)?;

    board.engine(|engine| {
        engine.state = EngineState::Drawing;
        engine.error = None;
        engine.adapter = Some(renderer.adapter().into());
        (engine.width, engine.height, engine.fps) = (config.width, config.height, config.fps);
        engine.song = Some(show.title());
        engine.notes = show.notes().to_vec();
    });

    let start = Instant::now();
    let mut pace = Pace::new(config.fps);
    let (mut reported, mut logged) = (start, start);
    let (mut pictures, mut late, mut dropped) = (0u64, 0u64, 0u64);
    let mut times = Times::default();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(pace.next().saturating_sub(start.elapsed()));
        let woke = Instant::now();
        let due = pace.take(woke - start);
        late += due.missed;
        let scene = show.scene(due.at.as_secs_f64());
        match renderer.draw(&scene).map_err(|e| e.to_string())? {
            None => dropped += 1,
            Some(drawn) => {
                let job = Job {
                    drawn,
                    due: start + due.at,
                };
                match output.offer(job) {
                    Ok(()) => pictures += 1,
                    Err(Refused::Full(_)) => dropped += 1,
                    Err(Refused::Ended(_)) => {
                        let reason = board.status().output.error;
                        return Err(reason.unwrap_or_else(|| "the output ended".into()));
                    }
                }
            }
        }
        times.add(woke.elapsed());

        if woke - reported >= REPORT {
            reported = woke;
            let showing = show.showing(due.at.as_secs_f64());
            board.engine(|engine| {
                (engine.pictures, engine.late, engine.dropped) = (pictures, late, dropped);
                engine.draw = times.spread();
                engine.showing = showing;
            });
        }
        if woke - logged >= LOG {
            logged = woke;
            log_minute(board);
        }
    }
    log_minute(board);
    info!("engine stopped");
    Ok(())
}

fn log_minute(board: &Board) {
    let status = board.status();
    let (engine, output) = (status.engine, status.output);
    info!(
        pictures = engine.pictures,
        late = engine.late,
        dropped = engine.dropped,
        draw_ms = ?engine.draw,
        sent = output.sent,
        receivers = output.receivers,
        ready_ms = ?output.ready,
        send_ms = ?output.send,
        longest_gap_ms = output.longest_gap_ms,
        long_gaps = output.long_gaps,
        "running"
    );
}

/// A picture on its way out.
struct Job {
    drawn: Drawn,
    due: Instant,
}

/// Opens the NDI stream and the thread that feeds it. Without NDI the pictures are still drawn
/// and collected, so that the state shows what is wrong and what works.
fn open_output(config: &Config, board: &Arc<Board>) -> Result<Outbox<Job>, String> {
    let name = config.ndi.name.clone();
    let stream = match Stream::open(&name, config.fps, config.ndi.runtime.as_deref()) {
        Ok(stream) => {
            info!(name, runtime = stream.runtime(), "NDI stream open");
            board.output(|output| {
                output.state = OutputState::Sending;
                output.runtime = Some(stream.runtime().into());
            });
            Some(stream)
        }
        Err(e) => {
            error!(name, error = %e, "nothing is sent");
            board.output(|output| {
                output.state = OutputState::Unavailable;
                output.error = Some(e.to_string());
            });
            None
        }
    };
    board.output(|output| output.name = name);

    let mut sending = Sending {
        stream,
        board: board.clone(),
        sent: 0,
        ready: Times::default(),
        send: Times::default(),
        gaps: Gaps::default(),
        reported: Instant::now(),
    };
    let work = move |job: Job| match sending.send(job) {
        Ok(()) => ControlFlow::Continue(()),
        Err(e) => {
            sending.board.output(|output| {
                output.state = OutputState::Unavailable;
                output.error = Some(e);
            });
            ControlFlow::Break(())
        }
    };
    Outbox::spawn("output", RING, work).map_err(|e| e.to_string())
}

/// The state of the output thread.
struct Sending {
    stream: Option<Stream>,
    board: Arc<Board>,
    sent: u64,
    ready: Times,
    send: Times,
    gaps: Gaps,
    reported: Instant,
}

impl Sending {
    fn send(&mut self, job: Job) -> Result<(), String> {
        let picture = job.drawn.wait().map_err(|e| e.to_string())?;
        let handed = Instant::now();
        self.ready.add(handed.saturating_duration_since(job.due));
        if let Some(stream) = &self.stream {
            let frame = Frame {
                width: picture.width,
                height: picture.height,
                stride: picture.stride(),
                rgba: picture.rgba(),
            };
            stream.send(frame).map_err(|e| e.to_string())?;
            self.send.add(handed.elapsed());
            self.sent += 1;
            if let Some(gap) = self.gaps.add(handed) {
                warn!(
                    gap_ms = milliseconds(gap),
                    "a long gap between two pictures"
                );
            }
        }
        if handed - self.reported >= REPORT {
            self.reported = handed;
            let receivers = self.stream.as_ref().map_or(0, Stream::receivers);
            self.board.output(|output| {
                output.receivers = receivers;
                output.sent = self.sent;
                output.ready = self.ready.spread();
                output.send = self.send.spread();
                output.longest_gap_ms = milliseconds(self.gaps.longest);
                output.long_gaps = self.gaps.long;
            });
        }
        Ok(())
    }
}

/// The times between pictures.
#[derive(Default)]
struct Gaps {
    last: Option<Instant>,
    longest: Duration,
    long: u64,
}

impl Gaps {
    /// Returns the gap before this picture when it was too long.
    fn add(&mut self, now: Instant) -> Option<Duration> {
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
        let mut gaps = Gaps::default();
        let mut at = |ms| gaps.add(start + Duration::from_millis(ms));
        assert_eq!(at(1000), None, "nothing before the first picture");
        assert_eq!(at(1017), None);
        assert_eq!(at(1067), None, "exactly 50 ms");
        assert_eq!(at(1118), Some(Duration::from_millis(51)));
        assert_eq!(at(1130), None);
        assert_eq!((gaps.longest, gaps.long), (Duration::from_millis(51), 1));
    }
}
