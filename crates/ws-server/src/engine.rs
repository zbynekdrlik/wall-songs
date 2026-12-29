//! The engine thread: draws a picture when it is due and hands it to the output thread. Neither
//! ever waits for the other: when the output is slow, pictures are left out and counted.

use crate::behind::{Asked, Asker, Heard, UNKNOWN_TEMPO};
use crate::board::Board;
use crate::config::Config;
use crate::cues::{Cue, Cues, Due as Taken, Effect};
use crate::hearing::Hearing;
use crate::input::Arrived;
use crate::library::{Index, Library};
use crate::lights::{Follower, beat};
use crate::live::shown;
use crate::output::{self, Job};
use crate::pace::{Due, Every, Pace};
use crate::show::{self, Show};
use crate::stand::Stand;
use crate::tempo;
use crate::texts::Texts;
use crate::times::{Times, milliseconds};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{debug, error, info, warn};
use ws_api::EngineState;
use ws_ndi::Refused;

/// How often the counters go to the board.
const REPORT: Duration = Duration::from_secs(1);
/// How often they go to the log.
const LOG: Duration = Duration::from_secs(60);
/// The pause before a failed engine is started again.
const PAUSE: Duration = Duration::from_secs(5);

/// The running engine. It stops when this is dropped.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Running {
    /// Works on a thread of its own until it is dropped. After a failure, which `failed` hears of,
    /// the work begins again.
    pub fn start(
        name: &str,
        mut work: impl FnMut(&AtomicBool) -> Result<(), String> + Send + 'static,
        failed: impl Fn(String) + Send + 'static,
    ) -> std::io::Result<Running> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::Builder::new().name(name.into());
        let thread = thread.spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                if let Err(e) = work(&stopped) {
                    error!(error = e, "the drawing failed, it starts again in a moment");
                    failed(e);
                    std::thread::park_timeout(PAUSE);
                }
            }
        })?;
        Ok(Running {
            stop,
            thread: Some(thread),
        })
    }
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
/// graphics card again. Only the stream has the same `name` as before, because the switch of the
/// wall knows it by that. What `outside` said stays known over a failure. What is to be behind the
/// texts goes to `behind`.
pub fn start(
    root: PathBuf,
    name: String,
    board: Arc<Board>,
    mut outside: Outside,
    behind: Option<Asker>,
) -> std::io::Result<Running> {
    let desk = board.clone();
    let work = move |stop: &AtomicBool| {
        board.starting();
        run(&root, &name, &board, stop, &mut outside, behind.as_ref())
    };
    Running::start("engine", work, move |e| desk.failed(e))
}

/// What comes from outside, and what came so far.
pub struct Outside {
    arriving: Receiver<Arrived>,
    /// From before this start.
    before: Vec<Arrived>,
    cues: Cues,
    texts: Texts,
    hearing: Hearing,
    lights: Follower,
    beat: beat::Follower,
}

fn run(
    root: &Path,
    name: &str,
    board: &Arc<Board>,
    stop: &AtomicBool,
    outside: &mut Outside,
    behind: Option<&Asker>,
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
    let output = output::open(name, &config, &board.texts)?;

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
        let cues = &outside.cues;
        let want = cues.want(show.index());
        let changed = show.follow(want.clone());
        if changed {
            tell_song(&show, board);
        }
        let seconds = due.at.as_secs_f64();
        let sounds = outside.hearing.at(due.instant);
        let tempo = show.tempo(cues);
        let bpm = tempo.and_then(|tempo| tempo::of_song(tempo.file, tempo.tapped));
        let tapped = bpm.filter(|_| cues.tempo().is_some());
        let beat = cues.beat(due.instant, show.index(), tapped);
        if let Some(beat) = outside.beat.step(beat, due.instant) {
            board.lights.go_by(beat);
        }
        if let Some(behind) = behind {
            let bpm = bpm.unwrap_or(UNKNOWN_TEMPO);
            let asked = Asked::new(cues.behind(), show.index(), bpm);
            let asked = asked.black(cues.black()).lacks(cues.lacks());
            let asked = match (cues.is_calm(due.instant), cues.comes_at_once()) {
                (true, _) => asked.calm(show.index().calm),
                (false, true) => asked.at_once(),
                (false, false) => asked,
            };
            let begins = cues.comes_at_once();
            if let Some(begin) = outside.lights.step(&asked, begins, due.instant) {
                board.lights.begin(begin);
            }
            let heard = Heard {
                at: due.instant,
                sound: sounds.map_or_else(|| show::pulse(seconds, bpm), |[now, _]| now),
                bpm,
            };
            behind.ask(asked, heard);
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
        let job = show
            .draw(cues, due.instant, seconds, sounds)
            .map_err(|e| e.to_string())?
            .map(|drawn| Job {
                drawn,
                due: due.instant,
            });
        let taken = match job.map(|job| output.offer(job)) {
            Some(Ok(())) => true,
            None | Some(Err(Refused::Full(_))) => false,
            Some(Err(Refused::Ended(_))) => {
                let reason = board.texts.told().error;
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
            lights: Follower::default(),
            beat: beat::Follower::default(),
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
                        Effect::SameBackground => info!(%cue, "this background is on already"),
                        Effect::NoSong => warn!(%cue, "a phrase, but its song is not known"),
                        Effect::NoBackground => {
                            warn!(%cue, "the song has no such background, what is on stays")
                        }
                        Effect::InCourse => debug!(%cue, "the course of the song leads"),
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
                Taken::Step(at, cue) => {
                    let after_ms = after(at);
                    info!(%cue, after_ms, "in the course of the song, from this picture on");
                    cues.push(cue);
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
pub struct Counts {
    /// Drawn and taken by the output.
    pub pictures: u64,
    /// Not drawn, because their time was over.
    pub late: u64,
    /// Not sent, because the output was still busy with those before.
    pub dropped: u64,
}

impl Counts {
    pub fn add(&mut self, due: &Due, taken: bool) {
        self.late += due.missed;
        self.pictures += u64::from(taken);
        self.dropped += u64::from(!taken);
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
