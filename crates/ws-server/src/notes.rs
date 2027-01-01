//! The way of everything that comes from outside: to the drawing, and beside it to the log, the
//! recording and the file with the choices of the operator. The two ways are apart, so a slow disk cannot delay a phrase.

use crate::board::Board;
use crate::choices::{Choices, Keeper};
use crate::cues::Cue;
use crate::input::{Arrived, Inlet, Input, Tap};
use crate::recording::{Clock, Recording, START, line};
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime};
use tracing::{debug, error, info, warn};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use ws_api::{EngineState, MidiState};
use ws_midi::{Heard, Played, Port, System, Worker};

const KEPT_DAYS: usize = 30;

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// The MIDI port whose name starts like this; without one there are no notes.
    Port(Option<String>),
    /// A file; it is played once, as soon as every song is prepared.
    File {
        name: String,
        notes: Recording,
        /// Gets the moment when it begins.
        start: Arc<OnceLock<Instant>>,
    },
}

/// The running source of the notes. It stops when this is dropped.
pub struct Notes {
    source: Option<Worker>,
    inlet: Inlet,
    /// To the desk; `None` ends it. Others can still hold the inlet then.
    to_desk: Sender<Option<Arrived>>,
    desk: Option<JoinHandle<()>>,
}

impl Notes {
    /// For everything else that comes from outside.
    pub fn inlet(&self) -> Inlet {
        self.inlet.clone()
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        drop(self.source.take());
        let _ = self.to_desk.send(None);
        if let Some(desk) = self.desk.take()
            && desk.join().is_err()
        {
            error!("the thread that writes the notes down panicked");
        }
    }
}

/// What is written on the disk.
struct Papers<W> {
    recorder: W,
    keeper: Keeper,
}

/// Starts to listen. The returned receiver gets everything, for the drawing. `choices` are those
/// of the last run.
pub fn start(
    source: Source,
    root: &Path,
    choices: Choices,
    board: &Arc<Board>,
) -> Result<(Notes, Receiver<Arrived>), String> {
    let told = board.clone();
    match source {
        Source::Port(wanted) => {
            board.midi(|midi| {
                midi.port = wanted.clone();
                if wanted.is_none() {
                    midi.state = MidiState::Off;
                }
            });
            let papers = Papers {
                recorder: recorder(root)?,
                keeper: Keeper::new(root, choices),
            };
            connect(Some(papers), board, |inlet| {
                let Some(wanted) = wanted else {
                    return Ok(None);
                };
                let hear = Arc::new(move |Heard { at, note }| {
                    let input = Input::Note(note);
                    inlet(Arrived { at, input });
                });
                let tell = move |port| tell_port(&told, port);
                ws_midi::listen(System, wanted, hear, tell).map(Some)
            })
        }
        Source::File {
            name,
            notes: Recording { list, .. },
            start,
        } => {
            board.midi(|midi| midi.port = Some(name.clone()));
            let asked = board.clone();
            let ready = move || {
                let status = asked.status();
                status.engine.state == EngineState::Drawing && !status.songs.preparing
            };
            // What is played is recorded already, and a preview does not choose for the band.
            connect(None::<Papers<RollingFileAppender>>, board, |inlet| {
                let hear = move |at, input| inlet(Arrived { at, input });
                ws_midi::play(list, ready, hear, move |played| {
                    info!(name, ?played, "notes from a file");
                    if let Played::Begun(at) = played {
                        // It begins once, so nothing can be there yet.
                        start.get_or_init(|| at);
                    }
                    told.midi(|midi| {
                        midi.state = match played {
                            Played::Begun(_) => MidiState::Replay,
                            Played::Ended => MidiState::Ended,
                        }
                    });
                })
                .map(Some)
            })
        }
    }
}

fn tell_port(board: &Board, port: Port) {
    match port {
        Port::Open(name) => {
            info!(name, "MIDI port open");
            board.midi(|midi| {
                (midi.state, midi.error) = (MidiState::Open, None);
                midi.port = Some(name);
            });
        }
        Port::Closed(why) => {
            warn!(why, "no notes can come");
            board.midi(|midi| (midi.state, midi.error) = (MidiState::Missing, Some(why)));
        }
    }
}

fn recorder(root: &Path) -> Result<RollingFileAppender, String> {
    let directory = root.join("logs");
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("notes")
        .filename_suffix("txt")
        .max_log_files(KEPT_DAYS)
        .build(&directory)
        .map_err(|e| format!("{}: {e}", directory.display()))
}

/// Puts the two ways together and gives their beginning to `source`.
fn connect(
    papers: Option<Papers<impl Write + Send + 'static>>,
    board: &Arc<Board>,
    source: impl FnOnce(Inlet) -> std::io::Result<Option<Worker>>,
) -> Result<(Notes, Receiver<Arrived>), String> {
    let (to_drawing, drawing) = channel();
    let (to_desk, desk) = channel::<Option<Arrived>>();
    let board = board.clone();
    // Set before the first note can arrive: a note before it would have no time.
    let clock = Clock::start(Instant::now(), SystemTime::now());
    let desk = std::thread::Builder::new()
        .name("notes".into())
        .spawn(move || write_down(desk.iter().map_while(|next| next), clock, papers, &board))
        .map_err(|e| e.to_string())?;
    let beside = to_desk.clone();
    let inlet: Inlet = Arc::new(move |arrived: Arrived| {
        // Either may be gone while the service ends.
        let _ = to_drawing.send(arrived.clone());
        let _ = beside.send(Some(arrived));
    });
    let mut notes = Notes {
        source: None,
        inlet: inlet.clone(),
        to_desk,
        desk: Some(desk),
    };
    notes.source = source(inlet).map_err(|e| e.to_string())?;
    Ok((notes, drawing))
}

/// Logs, counts, records and keeps what arrives until the end.
fn write_down(
    all: impl Iterator<Item = Arrived>,
    mut clock: Clock,
    mut papers: Option<Papers<impl Write>>,
    board: &Board,
) {
    let mut trouble = Trouble::default();
    let mut record = |recorder: &mut dyn Write, line: &str| {
        if let Some(e) = trouble.news(recorder.write_all(line.as_bytes()).err()) {
            error!(error = %e, "the notes cannot be recorded");
        }
    };
    if let Some(papers) = &mut papers {
        // The end of the last run may have cut its last line.
        record(&mut papers.recorder, &format!("\n{START}\n"));
    }
    for Arrived { at, input } in all {
        let arrived = clock.date(at, || SystemTime::now() - at.elapsed());
        match &input {
            Input::Note(note) => {
                match Cue::of(note) {
                    Some(cue) => info!(arrived, ?note, %cue, "note"),
                    None => debug!(arrived, ?note, "a note that is not for the texts"),
                }
                board.midi(|midi| midi.notes += u64::from(note.velocity > 0));
            }
            Input::Slide(slide) => {
                info!(arrived, number = slide.number, text = slide.text, "slide");
            }
            Input::Place(place) => info!(arrived, ?place, "where AbleSet is"),
            Input::Away => info!(arrived, "nobody knows where AbleSet is"),
            Input::Tap(tap) => info!(arrived, ?tap, "a tap on the page"),
            Input::Live(_) | Input::Ahead(_) => {}
        }
        let Some(papers) = &mut papers else {
            continue;
        };
        if let Input::Tap(Tap::Type(choose)) = &input
            && let Err(e) = papers.keeper.keep(choose)
        {
            error!(error = e, "after a restart the type will not be as chosen");
        }
        if let Some(line) = line(&arrived, &input) {
            record(&mut papers.recorder, &line);
        }
    }
}

/// Tells a trouble that goes on only once: a full disk not at every note.
#[derive(Default)]
struct Trouble(bool);

impl Trouble {
    fn news<E>(&mut self, error: Option<E>) -> Option<E> {
        let before = std::mem::replace(&mut self.0, error.is_some());
        error.filter(|_| !before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;
    use ws_midi::Note;

    /// A disk that is slow, so that the end has to wait for it, and that can be full.
    #[derive(Clone, Default)]
    struct Disk(Arc<Mutex<(String, bool)>>);

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_millis(50));
            let mut disk = self.0.lock().unwrap();
            if disk.1 {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            disk.0 += std::str::from_utf8(bytes).unwrap();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    const PRESSED: Note = Note {
        channel: 14,
        number: 2,
        velocity: 100,
    };
    const RELEASED: Note = Note {
        velocity: 0,
        ..PRESSED
    };

    /// Sends the notes one millisecond apart through both ways and waits for the end.
    fn send(notes: &[Note], disk: &Disk) -> (Vec<Arrived>, Arc<Board>) {
        let board = Arc::new(Board::default());
        let list = notes.iter().map(|note| Input::Note(*note));
        let list = (0..).map(Duration::from_millis).zip(list).collect();
        let (told, ended) = channel();
        let source = |inlet: Inlet| {
            ws_midi::play(
                list,
                || true,
                move |at, input| inlet(Arrived { at, input }),
                move |played| told.send(played).unwrap(),
            )
            .map(Some)
        };
        let papers = Papers {
            recorder: disk.clone(),
            keeper: Keeper::new(Path::new("/nowhere"), Choices::default()),
        };
        let (running, drawing) = connect(Some(papers), &board, source).unwrap();
        while ended.recv().unwrap() != Played::Ended {}
        // Somebody else can still hold the inlet; it ends all the same.
        let inlet = running.inlet();
        drop(running);
        drop(inlet);
        (drawing.iter().collect(), board)
    }

    #[test]
    fn a_note_goes_to_the_drawing_and_into_the_recording_with_the_same_times() {
        let disk = Disk::default();
        let (drawn, board) = send(&[PRESSED, RELEASED, PRESSED], &disk);
        assert_eq!(
            drawn.iter().map(|h| h.input.clone()).collect::<Vec<_>>(),
            [PRESSED, RELEASED, PRESSED].map(Input::Note)
        );
        assert_eq!(
            board.status().midi.notes,
            2,
            "a released key is not another note"
        );
        let written = disk.0.lock().unwrap().0.clone();
        let read = Recording::parse(&written).unwrap().list;
        let expected = drawn.iter().map(|h| (h.at - drawn[0].at, h.input.clone()));
        let expected: Vec<_> = expected.collect();
        assert_eq!(read, expected, "{written}");
    }

    /// The last line can be a part of one, after a power failure.
    #[test]
    fn the_start_has_a_line_of_its_own() {
        let disk = Disk::default();
        disk.0.lock().unwrap().0 = "2026-12-22T19:00:1".into();
        send(&[PRESSED], &disk);
        let written = disk.0.lock().unwrap().0.clone();
        assert!(written.lines().any(|line| line == START), "{written}");
        assert_eq!(
            written
                .lines()
                .filter(|l| l.ends_with("14 2 100  # main 3"))
                .count(),
            1
        );
    }

    #[test]
    fn a_full_disk_does_not_stop_the_notes() {
        let disk = Disk::default();
        disk.0.lock().unwrap().1 = true;
        let (drawn, board) = send(&[PRESSED, PRESSED], &disk);
        assert_eq!(drawn.len(), 2);
        assert_eq!(board.status().midi.notes, 2);
    }

    #[test]
    fn a_trouble_is_told_when_it_begins_and_when_it_begins_again() {
        let mut trouble = Trouble::default();
        let told = [None, Some(1), Some(2), None, Some(3)].map(|e| trouble.news(e));
        assert_eq!(told, [None, Some(1), None, None, Some(3)]);
    }

    #[test]
    fn a_note_that_waited_is_written_with_the_time_it_arrived() {
        let hour = Duration::from_secs(3600);
        let now = Instant::now();
        let (send, notes) = channel();
        for at in [now - hour, now] {
            let input = Input::Note(PRESSED);
            send.send(Arrived { at, input }).unwrap();
        }
        drop(send);
        let disk = Disk::default();
        // Both come after a long pause, so the date is asked for each of them.
        let clock = Clock::start(now - 3 * hour, SystemTime::UNIX_EPOCH);
        let papers = Papers {
            recorder: disk.clone(),
            keeper: Keeper::new(Path::new("/nowhere"), Choices::default()),
        };
        write_down(notes.into_iter(), clock, Some(papers), &Board::default());
        let written = disk.0.lock().unwrap().0.clone();
        let read = Recording::parse(&written).unwrap().list;
        let apart = read[1].0.as_secs_f64();
        assert!((apart - 3600.0).abs() < 1.0, "{written}");
    }

    #[test]
    fn the_state_of_the_port_is_on_the_board() {
        let board = Board::default();
        tell_port(&board, Port::Closed("no such port".into()));
        let midi = board.status().midi;
        assert_eq!(midi.state, MidiState::Missing);
        assert_eq!(midi.error.as_deref(), Some("no such port"));
        tell_port(&board, Port::Open("Ableton-FOH 1".into()));
        let midi = board.status().midi;
        assert_eq!((midi.state, midi.error), (MidiState::Open, None));
        assert_eq!(midi.port.as_deref(), Some("Ableton-FOH 1"));
    }
}
