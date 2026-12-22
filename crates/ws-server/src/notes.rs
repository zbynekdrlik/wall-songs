//! The way of a note: from the port or a file to the drawing, and beside it to the log and the
//! recording. The two ways are apart, so a slow disk cannot delay a phrase.

use crate::board::Board;
use crate::cues::Cue;
use crate::recording::{Clock, Recording, line};
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Instant, SystemTime};
use tracing::{debug, error, info, warn};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use ws_api::{EngineState, MidiState};
use ws_midi::{Heard, Played, Port, Sink, System, Worker};

const KEPT_DAYS: usize = 30;

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// The MIDI port whose name starts like this.
    Port(String),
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
    desk: Option<JoinHandle<()>>,
}

impl Drop for Notes {
    fn drop(&mut self) {
        // The desk ends when nobody can send it a note any more.
        drop(self.source.take());
        if let Some(desk) = self.desk.take()
            && desk.join().is_err()
        {
            error!("the thread that writes the notes down panicked");
        }
    }
}

/// Starts to listen. The returned receiver gets every note, for the drawing.
pub fn start(
    source: Source,
    root: &Path,
    board: &Arc<Board>,
) -> Result<(Notes, Receiver<Heard>), String> {
    let told = board.clone();
    match source {
        Source::Port(wanted) => {
            board.midi(|midi| midi.port = Some(wanted.clone()));
            let recorder = recorder(root)?;
            connect(Some(recorder), board, |sink| {
                ws_midi::listen(System, wanted, sink, move |port| tell_port(&told, port))
            })
        }
        Source::File {
            name,
            notes: Recording(notes),
            start,
        } => {
            board.midi(|midi| midi.port = Some(name.clone()));
            let asked = board.clone();
            let ready = move || {
                let status = asked.status();
                status.engine.state == EngineState::Drawing && !status.songs.preparing
            };
            // What is played is recorded already.
            connect(None::<RollingFileAppender>, board, |sink| {
                ws_midi::play(notes, ready, sink, move |played| {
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
    recorder: Option<impl Write + Send + 'static>,
    board: &Arc<Board>,
    source: impl FnOnce(Sink) -> std::io::Result<Worker>,
) -> Result<(Notes, Receiver<Heard>), String> {
    let (to_drawing, drawing) = channel();
    let (to_desk, desk) = channel();
    let board = board.clone();
    // Set before the first note can arrive: a note before it would have no time.
    let clock = Clock::start(Instant::now(), SystemTime::now());
    let desk = std::thread::Builder::new()
        .name("notes".into())
        .spawn(move || write_down(&desk, clock, recorder, &board))
        .map_err(|e| e.to_string())?;
    let sink: Sink = Arc::new(move |heard| {
        // Either may be gone while the service ends.
        let _ = to_drawing.send(heard);
        let _ = to_desk.send(heard);
    });
    let source = source(sink).map_err(|e| e.to_string())?;
    let notes = Notes {
        source: Some(source),
        desk: Some(desk),
    };
    Ok((notes, drawing))
}

/// Logs, counts and records the notes until the source is gone.
fn write_down(
    notes: &Receiver<Heard>,
    mut clock: Clock,
    mut recorder: Option<impl Write>,
    board: &Board,
) {
    let mut trouble = Trouble::default();
    for Heard { at, note } in notes {
        let arrived = clock.date(at, || SystemTime::now() - at.elapsed());
        match Cue::of(&note) {
            Some(cue) => info!(arrived, ?note, %cue, "note"),
            None => debug!(arrived, ?note, "a note that is not for the texts"),
        }
        board.midi(|midi| midi.notes += u64::from(note.velocity > 0));
        if let Some(file) = &mut recorder {
            let written = file.write_all(line(&arrived, &note).as_bytes());
            if let Some(e) = trouble.news(written.err()) {
                error!(error = %e, "the notes cannot be recorded");
            }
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

    /// A disk that can be full.
    #[derive(Clone, Default)]
    struct Disk(Arc<Mutex<(String, bool)>>);

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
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
    fn send(notes: &[Note], disk: &Disk) -> (Vec<Heard>, Arc<Board>) {
        let board = Arc::new(Board::default());
        let list = (0..).map(Duration::from_millis).zip(notes.iter().copied());
        let list = list.collect();
        let (told, ended) = channel();
        let source = |sink| {
            ws_midi::play(
                list,
                || true,
                sink,
                move |played| {
                    told.send(played).unwrap();
                },
            )
        };
        let (running, drawing) = connect(Some(disk.clone()), &board, source).unwrap();
        while ended.recv().unwrap() != Played::Ended {}
        drop(running);
        (drawing.iter().collect(), board)
    }

    #[test]
    fn a_note_goes_to_the_drawing_and_into_the_recording_with_the_same_times() {
        let disk = Disk::default();
        let (drawn, board) = send(&[PRESSED, RELEASED, PRESSED], &disk);
        assert_eq!(
            drawn.iter().map(|h| h.note).collect::<Vec<_>>(),
            [PRESSED, RELEASED, PRESSED]
        );
        assert_eq!(
            board.status().midi.notes,
            2,
            "a released key is not another note"
        );
        let written = disk.0.lock().unwrap().0.clone();
        let Recording(read) = Recording::parse(&written).unwrap();
        let expected: Vec<_> = drawn.iter().map(|h| (h.at - drawn[0].at, h.note)).collect();
        assert_eq!(read, expected, "{written}");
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
            send.send(Heard { at, note: PRESSED }).unwrap();
        }
        drop(send);
        let disk = Disk::default();
        // Both come after a long pause, so the date is asked for each of them.
        let clock = Clock::start(now - 3 * hour, SystemTime::UNIX_EPOCH);
        write_down(&notes, clock, Some(disk.clone()), &Board::default());
        let written = disk.0.lock().unwrap().0.clone();
        let Recording(read) = Recording::parse(&written).unwrap();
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
