//! The engine thread: draws a picture when it is due and hands it to the output thread. Neither
//! ever waits for the other: when the output is slow, pictures are left out and counted.

use crate::board::Board;
use crate::config::Config;
use crate::cues::{Cue, Cues, Due as Taken, Effect};
use crate::hearing::Hearing;
use crate::input::Arrived;
use crate::library::{Index, Library};
use crate::live::shown;
use crate::pace::{Due, Every, Pace};
use crate::show::Show;
use crate::stand::Stand;
use crate::texts::Texts;
use crate::times::{Times, milliseconds};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use ws_api::{EngineState, OutputState};
use ws_engine::{Drawn, RING};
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
/// graphics card again. What `outside` said stays known over a failure.
pub fn start(root: PathBuf, board: Arc<Board>, mut outside: Outside) -> std::io::Result<Running> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let thread = std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                board.starting();
                if let Err(e) = run(&root, &board, &stopped, &mut outside) {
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

/// What comes from outside, and what came so far.
pub struct Outside {
    arriving: Receiver<Arrived>,
    /// From before this start.
    before: Vec<Arrived>,
    cues: Cues,
    texts: Texts,
    hearing: Hearing,
}

fn run(
    root: &Path,
    board: &Arc<Board>,
    stop: &AtomicBool,
    outside: &mut Outside,
) -> Result<(), String> {
    let config = Config::load(root)?;
    let mut library = Library::open(root, &config)?;
    outside.go_on(&library.index());
    // After a failure: what arrived meanwhile.
    outside.take();
    library.set_texts(&outside.texts);
    let index = library.index();
    outside.listen(Instant::now(), &index, board);
    let want = outside.cues.want(&index);
    let size = [config.width, config.height];
    let (stand, first) = Stand::start(library, want.clone(), size, board.clone())?;
    let mut show = Show::new(stand, first, want);
    info!(
        song = show.song().map(|song| song.title()),
        adapter = show.adapter(),
        width = config.width,
        height = config.height,
        fps = config.fps,
        "engine ready"
    );
    let output = open_output(&config, board)?;

    board.engine(|engine| {
        engine.state = EngineState::Drawing;
        engine.error = None;
        engine.adapter = Some(show.adapter().into());
        (engine.width, engine.height, engine.fps) = (config.width, config.height, config.fps);
    });
    tell_song(&show, board);
    // What is on the picture, for the page of the operator.
    let mut told = None;

    let start = Instant::now();
    let mut pace = Pace::new(config.fps, start);
    let (mut report, mut log) = (Every::new(REPORT, start), Every::new(LOG, start));
    let mut counts = Counts::default();
    let mut times = Times::default();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(pace.next().saturating_duration_since(Instant::now()));
        let woke = Instant::now();
        let due = pace.take(woke);
        if outside.take() {
            show.keep(outside.texts.clone());
        }
        let (heard, news) = outside.listen(due.instant, show.index(), board);
        // A song is often chosen long before it is played, a phrase only when it is. A slide or a
        // tap may come without the band as well.
        if heard.iter().any(|cue| matches!(cue, Cue::Phrase(..))) {
            outside.hearing.phrase(due.instant);
        }
        let cues = &outside.cues;
        let want = cues.want(show.index());
        let changed = show.follow(want.clone());
        if changed {
            tell_song(&show, board);
        }
        // A phrase can be asked for before its song is open.
        for cue in show
            .song()
            .map_or(vec![], |song| cues.missing(&want, song.song()))
        {
            if changed || heard.contains(&cue) {
                warn!(%cue, "the song has no such phrase, its track is empty");
            }
        }
        let seconds = due.at.as_secs_f64();
        let job = show
            .draw(cues, due.instant, seconds, outside.hearing.at(due.instant))
            .map_err(|e| e.to_string())?
            .map(|drawn| Job {
                drawn,
                due: due.instant,
            });
        let taken = match job.map(|job| output.offer(job)) {
            Some(Ok(())) => true,
            None | Some(Err(Refused::Full(_))) => false,
            Some(Err(Refused::Ended(_))) => {
                let reason = board.status().output.error;
                return Err(reason.unwrap_or_else(|| "the output ended".into()));
            }
        };
        counts.add(&due, taken);
        times.add(woke.elapsed());

        let on = show.on(cues, due.instant, seconds);
        if is_news(&mut told, on, changed || news) {
            let song = show.song().map(|song| song.song());
            board.live(shown(cues, show.index(), &want, song, show.why(), on));
        }

        if report.due(woke) {
            let showing = show.showing(on);
            board.engine(|engine| {
                engine.pictures = counts.pictures;
                (engine.late, engine.dropped) = (counts.late, counts.dropped);
                engine.draw = times.spread();
                engine.showing = showing;
                engine.tempo = show.tempo(cues);
            });
            board.sound(|sound| outside.hearing.tell(sound));
        }
        if log.due(woke) {
            log_minute(board);
        }
    }
    log_minute(board);
    info!("engine stopped");
    Ok(())
}

/// Whether the page of the operator has to hear of a picture with these phrases: something else
/// is new, or they are not those it was `told` of last.
fn is_news(
    told: &mut Option<[Option<usize>; 2]>,
    on: [Option<usize>; 2],
    something_else: bool,
) -> bool {
    told.replace(on) != Some(on) || something_else
}

impl Outside {
    /// `arriving` says what is on, `before` what was on when wall-songs ended. The `texts` are
    /// ready before anything arrives, and the motions follow `hearing`.
    pub fn new(
        arriving: Receiver<Arrived>,
        before: Vec<Arrived>,
        texts: Texts,
        hearing: Hearing,
    ) -> Outside {
        Outside {
            arriving,
            before,
            cues: Cues::default(),
            texts,
            hearing,
        }
    }

    /// Goes on with what was on before this start, before anything new is looked at. It is no news:
    /// nobody counts or logs it again.
    fn go_on(&mut self, index: &Index) {
        let Some(last) = self.before.last().map(|last| last.at) else {
            return;
        };
        for arrived in self.before.drain(..) {
            self.cues.push(arrived);
        }
        self.cues.advance(last, index);
        info!(song = ?self.cues.want(index), "goes on with what was on before the start");
    }

    /// Takes what arrived. `true` when other presentations are to be kept ready or in another way.
    fn take(&mut self) -> bool {
        let mut other = false;
        for arrived in self.arriving.try_iter() {
            if self.texts.take(&arrived.input) {
                other = true;
            } else {
                self.cues.push(arrived);
            }
        }
        other
    }

    /// Goes on to `now`; returns the cues of notes that were due, and whether anything was.
    fn listen(&mut self, now: Instant, index: &Index, board: &Board) -> (Vec<Cue>, bool) {
        let after = |at| milliseconds(now.saturating_duration_since(at));
        let mut cues = Vec::new();
        let all = self.cues.advance(now, index);
        let news = !all.is_empty();
        for due in all {
            match due {
                Taken::Cue(heard, cue, effect) => {
                    let after_ms = after(heard.at);
                    match effect {
                        Effect::Taken => info!(%cue, after_ms, "from this picture on"),
                        Effect::SameSong => info!(%cue, "this song is on already"),
                        Effect::NoSong => warn!(%cue, "a phrase, but its song is not known"),
                    }
                    board.cue(heard, cue);
                    cues.push(cue);
                }
                Taken::Slide(at, slide) => {
                    let after_ms = after(at);
                    info!(slide = slide.id, after_ms, "a slide, from this picture on");
                }
                Taken::Tap(at, tap) => {
                    let after_ms = after(at);
                    info!(?tap, after_ms, "a tap, from this picture on");
                }
            }
        }
        (cues, news)
    }
}

fn tell_song(show: &Show, board: &Board) {
    board.engine(|engine| {
        engine.lead = show.lead();
        engine.song = show.song().map(|song| song.title());
        engine.notes = show.notes();
    });
}

fn log_minute(board: &Board) {
    let status = board.status();
    let (engine, output, sound) = (status.engine, status.output, status.sound);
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
        sound = ?sound.state,
        level = sound.level,
        "running"
    );
}

/// What became of the pictures.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    /// Drawn and taken by the output.
    pictures: u64,
    /// Not drawn, because their time was over.
    late: u64,
    /// Not sent, because the output was still busy with those before.
    dropped: u64,
}

impl Counts {
    fn add(&mut self, due: &Due, taken: bool) {
        self.late += due.missed;
        self.pictures += u64::from(taken);
        self.dropped += u64::from(!taken);
    }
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
        sent: Sent::default(),
        ready: Times::default(),
        send: Times::default(),
        report: Every::new(REPORT, Instant::now()),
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
    sent: Sent,
    ready: Times,
    send: Times,
    report: Every,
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
            if let Some(gap) = self.sent.add(handed) {
                warn!(
                    gap_ms = milliseconds(gap),
                    "a long gap between two pictures"
                );
            }
        }
        if self.report.due(handed) {
            let receivers = self.stream.as_ref().map_or(0, Stream::receivers);
            self.board.output(|output| {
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
    fn a_picture_with_nothing_new_is_not_told() {
        let mut told = None;
        assert!(is_news(&mut told, [None, None], false), "the first one");
        assert!(!is_news(&mut told, [None, None], false));
        assert!(is_news(&mut told, [None, None], true));
        assert!(is_news(&mut told, [Some(1), None], false));
        assert!(!is_news(&mut told, [Some(1), None], false));
        assert!(is_news(&mut told, [None, None], false), "it is over");
    }

    #[test]
    fn a_note_that_was_due_is_news_once() {
        let (tell, arriving) = std::sync::mpsc::channel();
        let hearing = Hearing::new(crate::hearing::Source::Nothing);
        let mut outside = Outside::new(arriving, vec![], Texts::default(), hearing);
        let (index, board) = (Index::default(), Board::default());
        let now = Instant::now();
        let input = crate::input::Input::Note(Cue::Deck(6).note().unwrap());
        tell.send(Arrived { at: now, input }).unwrap();
        outside.take();
        let heard = (vec![Cue::Deck(6)], true);
        assert_eq!(outside.listen(now, &index, &board), heard);
        assert_eq!(outside.listen(now, &index, &board), (vec![], false));
    }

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

    #[test]
    fn every_picture_is_counted_once_by_what_became_of_it() {
        let due = |missed| Due {
            instant: Instant::now(),
            at: Duration::ZERO,
            missed,
        };
        let mut counts = Counts::default();
        counts.add(&due(0), true);
        counts.add(&due(3), true);
        counts.add(&due(2), false);
        let expected = Counts {
            pictures: 2,
            late: 5,
            dropped: 1,
        };
        assert_eq!(counts, expected);
    }
}
