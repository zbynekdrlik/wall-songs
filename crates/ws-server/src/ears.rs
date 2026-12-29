//! The way from the program that listens to the band ([`ws_wire`]) to the drawing and the page.

use crate::board::Board;
use crate::config::Config;
use crate::own::Songs;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use ws_api::{Own, Recording, SoundState};
use ws_model::Sound;
use ws_wire::{EVERY, Message, State, clock, hall};

/// After so long without a message the other program does not run.
const GONE: Duration = Duration::from_secs(2);
/// Values that wait to be drawn, for more than two seconds. While the engine is started again
/// nobody takes them; then the rest is left out.
const ROOM: usize = 1_000;
/// More than any message has.
const LONGEST: usize = 4_096;

/// The thread that takes the messages. It stops when this is dropped.
pub struct Ears {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Ears {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            error!("the thread that takes the sound panicked");
        }
    }
}

/// Starts to take messages at this port of the loopback. The receiver gets every value, for the
/// drawing. The configuration in `root` says whether there should be a sound.
pub fn start(
    port: u16,
    root: &Path,
    board: &Arc<Board>,
) -> std::io::Result<(Ears, Receiver<(Instant, Sound)>)> {
    let (tell, news) = sync_channel(ROOM);
    let stop = Arc::new(AtomicBool::new(false));
    let (stopped, board, root) = (stop.clone(), board.clone(), PathBuf::from(root));
    let run = move || {
        if let Some(socket) = open(port, &board, &stopped) {
            take(&socket, &root, &tell, &board, &stopped);
        }
    };
    let thread = std::thread::Builder::new().name("ears".into()).spawn(run)?;
    let ears = Ears {
        stop,
        thread: Some(thread),
    };
    Ok((ears, news))
}

/// The port, as soon as it is free. Without a sound the wall still has its texts, so meanwhile it
/// is only told on the board. `None` when it is not wanted any more.
fn open(port: u16, board: &Board, stop: &AtomicBool) -> Option<UdpSocket> {
    let mut told = None;
    while !stop.load(Ordering::Relaxed) {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, port));
        let ready = socket.and_then(|s| s.set_read_timeout(Some(EVERY)).map(|()| s));
        let error = match ready {
            Ok(socket) => return Some(socket),
            Err(e) => Some(format!("the port {port} for the sound: {e}")),
        };
        if error != told {
            error!(error, "the ears cannot be heard");
            told.clone_from(&error);
            board.sound(|sound| (sound.state, sound.error) = (SoundState::Failed, error));
        }
        std::thread::sleep(EVERY);
    }
    None
}

fn take(
    socket: &UdpSocket,
    root: &Path,
    tell: &SyncSender<(Instant, Sound)>,
    board: &Board,
    stop: &AtomicBool,
) {
    let mut bytes = [0; LONGEST];
    let mut news = News::new(Instant::now());
    // The file may have changed since the start. One that cannot be read does not say that there
    // should be no sound.
    let wanted = || !Config::load(root).is_ok_and(|config| config.sound.is_none());
    // When a page wanted to hear the hall the last time that the ears were told.
    let mut asked: Option<Instant> = None;
    let mut songs = Songs::read(root, Instant::now());
    while !stop.load(Ordering::Relaxed) {
        let read = match socket.recv_from(&mut bytes) {
            Ok((length, ears)) => {
                asked = asked.filter(|_| board.hall.is_wanted());
                if board.hall.is_wanted() && asked.is_none_or(|at| at.elapsed() >= hall::AGAIN) {
                    asked = Some(Instant::now());
                    if let Err(e) = socket.send_to(hall::WISH, ears) {
                        warn!(error = %e, "the ears cannot be asked for the sound of the hall");
                    }
                }
                match hall::read(&bytes[..length]) {
                    Some(packet) => {
                        board.hall.came(packet);
                        None
                    }
                    None => Some((Message::read(&bytes[..length]), ears)),
                }
            }
            Err(e) => {
                // Windows and Linux have different words for "nothing came in time".
                if !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) {
                    warn!(error = %e, "a message of the ears is lost");
                    std::thread::sleep(EVERY);
                }
                None
            }
        };
        if let Some((Ok(message), ears)) = &read {
            if let Some((at, sound)) = message.sound {
                let _ = tell.try_send((clock::instant(at), sound));
            }
            let place = board.place(|at| *at);
            let playing = message.own;
            let playing = playing.and_then(|own| songs.hear(own, place, Instant::now()));
            if let Some(playing) = playing
                && let Err(e) = socket.send_to(&playing.write(), ears)
            {
                warn!(error = %e, "the ears cannot be told which song it is");
            }
        }
        let read = read.map(|(read, _)| read);
        if let Some(told) = news.hear(read, Instant::now(), wanted) {
            let Told {
                state,
                source,
                error,
                own,
                ..
            } = &told;
            info!(?state, source, error, ?own, "the sound");
            board.sound(|sound| {
                (sound.state, sound.source, sound.error) = (told.state, told.source, told.error);
                (sound.recording, sound.own) = (told.recording, told.own);
            });
        }
    }
}

/// What the page has to say about the listening.
#[derive(Debug, Clone, PartialEq)]
struct Told {
    state: SoundState,
    source: Option<String>,
    error: Option<String>,
    recording: Option<Recording>,
    own: Option<Own>,
}

/// Keeps what was said last, so that only what changes is said again.
struct News {
    /// The last message, or when it was told that there is none.
    last: Instant,
    told: Told,
}

impl News {
    fn new(now: Instant) -> News {
        News {
            last: now,
            told: Told {
                state: SoundState::Starting,
                source: None,
                error: None,
                recording: None,
                own: None,
            },
        }
    }

    /// `read` is a message or what is wrong with it, `None` when there was none. `wanted` says
    /// whether there should be a sound; it is asked only after a while without a message.
    fn hear(
        &mut self,
        read: Option<Result<Message, Option<u32>>>,
        now: Instant,
        wanted: impl FnOnce() -> bool,
    ) -> Option<Told> {
        let told = match read {
            None if now.saturating_duration_since(self.last) < GONE => return None,
            None => Told {
                state: if wanted() {
                    SoundState::Missing
                } else {
                    SoundState::Unset
                },
                source: None,
                error: None,
                recording: None,
                own: None,
            },
            Some(read) => Told::of(read),
        };
        self.last = now;
        if told == self.told {
            return None;
        }
        self.told = told;
        Some(self.told.clone())
    }
}

impl Told {
    fn of(read: Result<Message, Option<u32>>) -> Told {
        let message = match read {
            Ok(message) => message,
            Err(version) => {
                let ours = ws_wire::VERSION;
                let theirs = version.map_or("no version".into(), |v| format!("version {v}"));
                return Told {
                    state: SoundState::Foreign,
                    source: None,
                    error: Some(format!(
                        "the ears speak {theirs}, the service version {ours}"
                    )),
                    recording: None,
                    own: None,
                };
            }
        };
        let (state, error) = match message.state {
            State::Unset => (SoundState::Unset, None),
            State::Waiting => (SoundState::Waiting, None),
            State::Refused => (SoundState::Refused, None),
            State::Failed(why) => (SoundState::Failed, Some(why)),
            State::Unconnected => (SoundState::Unconnected, None),
            State::Hearing => (SoundState::Hearing, None),
        };
        Told {
            state,
            source: message.device,
            error,
            recording: message.tape.map(|tape| Recording {
                connected: tape.connected,
                until: tape.until,
                file: tape.file,
                error: tape.error,
            }),
            own: message.own.map(|own| Own {
                connected: own.connected,
                drives: own.drives,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;
    use ws_wire::Tape;
    use ws_wire::own::Playing;

    fn message(state: State) -> Message {
        Message {
            state,
            device: Some("wall".into()),
            sound: None,
            tape: None,
            own: None,
        }
    }

    #[test]
    fn every_state_is_told_once_with_its_reason() {
        let now = Instant::now();
        let mut news = News::new(now);
        let never = || panic!("there are messages");
        for (state, expected, error) in [
            (State::Unset, SoundState::Unset, None),
            (State::Waiting, SoundState::Waiting, None),
            (State::Refused, SoundState::Refused, None),
            (State::Failed("x".into()), SoundState::Failed, Some("x")),
            (State::Unconnected, SoundState::Unconnected, None),
            (State::Hearing, SoundState::Hearing, None),
        ] {
            let read = Some(Ok(message(state.clone())));
            let told = news.hear(read, now, never).unwrap();
            assert_eq!(told.state, expected);
            assert_eq!(told.source.as_deref(), Some("wall"));
            assert_eq!(told.error.as_deref(), error);
            let again = news.hear(Some(Ok(message(state))), now, never);
            assert_eq!(again, None, "{expected:?} is known already");
        }
        let foreign = news.hear(Some(Err(Some(7))), now, never).unwrap();
        assert_eq!(foreign.state, SoundState::Foreign);
        assert!(foreign.error.unwrap().contains("speak version 7"));
        let nonsense = news.hear(Some(Err(None)), now, never).unwrap();
        assert!(nonsense.error.unwrap().contains("no version"));
    }

    #[test]
    fn how_the_recording_goes_is_told_too() {
        let now = Instant::now();
        let mut news = News::new(now);
        let mut message = message(State::Hearing);
        let mut hear = |tape: Option<Tape>| {
            message.tape = tape;
            news.hear(Some(Ok(message.clone())), now, || true)
        };
        assert_eq!(hear(None).unwrap().recording, None);
        let tape = Tape {
            connected: true,
            until: Some(7),
            file: Some("x.wav".into()),
            error: Some("y".into()),
        };
        let expected = Recording {
            connected: true,
            until: Some(7),
            file: Some("x.wav".into()),
            error: Some("y".into()),
        };
        let told = hear(Some(tape.clone())).unwrap();
        assert_eq!(told.recording, Some(expected));
        assert_eq!(hear(Some(tape)), None, "it is known already");
    }

    #[test]
    fn which_sound_drives_the_motions_is_told_too() {
        let now = Instant::now();
        let mut news = News::new(now);
        let mut message = message(State::Hearing);
        let mut hear = |own| {
            message.own = own;
            let told = news.hear(Some(Ok(message.clone())), now, || true);
            told.map(|told| told.own.map(|own| (own.connected, own.drives)))
        };
        let own = |connected, drives, sounded| {
            Some(ws_wire::own::Own {
                connected,
                drives,
                sounded,
            })
        };
        assert_eq!(hear(None), Some(None));
        assert_eq!(hear(own(true, false, None)), Some(Some((true, false))));
        assert_eq!(hear(own(false, true, None)), Some(Some((false, true))));
        assert_eq!(
            hear(own(false, true, Some(1))),
            None,
            "that is not for the page"
        );
    }

    #[test]
    fn without_messages_the_other_program_is_missing_when_there_should_be_one() {
        for (wanted, expected) in [(true, SoundState::Missing), (false, SoundState::Unset)] {
            let start = Instant::now();
            let mut news = News::new(start);
            let at = |ms| start + Duration::from_millis(ms);
            let mut nothing = |ms| news.hear(None, at(ms), || wanted);
            assert_eq!(nothing(1_999), None, "it may still come");
            let told = nothing(2_000).unwrap();
            assert_eq!((told.state, told.source), (expected, None));
            assert_eq!(nothing(9_000), None);

            let hearing = Some(Ok(message(State::Hearing)));
            assert!(news.hear(hearing, at(10_000), || wanted).is_some());
            let mut nothing = |ms, wanted| news.hear(None, at(ms), || wanted);
            assert_eq!(nothing(11_999, wanted), None);
            assert_eq!(nothing(12_000, wanted).unwrap().state, expected);
            // The configuration is asked again, but not at every look.
            assert_eq!(nothing(13_999, !wanted), None);
            assert_ne!(nothing(14_000, !wanted).unwrap().state, expected);
        }
    }

    #[test]
    fn the_values_go_to_the_drawing_with_their_moments() {
        let board = Arc::new(Board::default());
        // The system knows a port nobody uses.
        let somebody = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = somebody.local_addr().unwrap().port();
        let (ears, news) = start(port, Path::new("/nowhere"), &board).unwrap();
        let until = |state| {
            let end = Instant::now() + Duration::from_secs(30);
            while board.status().sound.state != state {
                assert!(Instant::now() < end, "{:?}", board.status().sound);
                std::thread::sleep(Duration::from_millis(5));
            }
            board.status().sound
        };
        let told = until(SoundState::Failed);
        assert!(told.error.unwrap().contains(&port.to_string()));

        // It is tried again until it is free.
        drop(somebody);
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        let sound = Sound {
            level: 0.5,
            ..Sound::SILENCE
        };
        let end = Instant::now() + Duration::from_secs(30);
        let (at, heard) = loop {
            // It was played three seconds ago. Nobody gets it until the port is open.
            let message = Message {
                sound: Some((clock::now() - 3_000_000_000, sound)),
                ..message(State::Hearing)
            };
            other
                .send_to(&message.write(), ("127.0.0.1", port))
                .unwrap();
            if let Ok(news) = news.recv_timeout(EVERY) {
                break news;
            }
            assert!(Instant::now() < end, "{:?}", board.status().sound);
        };
        assert_eq!(heard, sound);
        let ago = at.elapsed().as_secs_f64();
        assert!((3.0..30.0).contains(&ago), "{ago}");
        assert_eq!(until(SoundState::Hearing).source.as_deref(), Some("wall"));
        drop(ears);
        assert!(news.recv().is_err(), "it has stopped");
    }

    #[test]
    fn the_ears_are_told_which_song_it_is() {
        let folder = Folder::new("ears-song");
        let board = Arc::new(Board::default());
        board.place(|at| (at.song, at.plays) = (Some(143), true));
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        other.set_read_timeout(Some(EVERY)).unwrap();
        // The system knows a port nobody uses.
        let free = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let (_ears, _news) = start(port, &folder.0, &board).unwrap();
        let answer = |own: ws_wire::own::Own| {
            let end = Instant::now() + Duration::from_secs(30);
            loop {
                assert!(Instant::now() < end, "nobody answers");
                let message = Message {
                    own: Some(own),
                    ..message(State::Hearing)
                };
                let to = ("127.0.0.1", port);
                other.send_to(&message.write(), to).unwrap();
                let mut bytes = [0; 100];
                // Until the port is open, and when it was told a moment ago, there is no answer.
                if let Ok((length, _)) = other.recv_from(&mut bytes) {
                    return Playing::read(&bytes[..length]);
                }
            }
        };
        let playing = |own| {
            Some(Playing {
                song: Some(143),
                own,
            })
        };
        let silent = ws_wire::own::Own {
            connected: true,
            ..Default::default()
        };
        assert_eq!(answer(silent), playing(false));
        let sounded = ws_wire::own::Own {
            sounded: Some(143),
            ..silent
        };
        assert_eq!(answer(sounded), playing(true));
    }
}
