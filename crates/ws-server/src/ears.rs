//! The way from the program that listens to the band ([`ws_wire`]) to the drawing and the page.

use crate::board::Board;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use ws_api::SoundState;
use ws_model::Sound;
use ws_wire::{EVERY, Message, State, clock};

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
/// drawing. `wanted` says that the configuration names a device. Without a sound the wall still
/// has its texts, so a port that cannot be used is only told on the board.
pub fn start(
    port: u16,
    wanted: bool,
    board: &Arc<Board>,
) -> (Option<Ears>, Receiver<(Instant, Sound)>) {
    let (tell, news) = sync_channel(ROOM);
    let ears = listen(port, wanted, tell, board).inspect_err(|e| {
        error!(port, error = %e, "the ears cannot be heard");
        board.sound(|sound| {
            sound.state = SoundState::Failed;
            sound.error = Some(format!("the port {port} for the sound: {e}"));
        });
    });
    (ears.ok(), news)
}

fn listen(
    port: u16,
    wanted: bool,
    tell: SyncSender<(Instant, Sound)>,
    board: &Arc<Board>,
) -> std::io::Result<Ears> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, port))?;
    socket.set_read_timeout(Some(EVERY))?;
    let stop = Arc::new(AtomicBool::new(false));
    let (stopped, board) = (stop.clone(), board.clone());
    let thread = std::thread::Builder::new()
        .name("ears".into())
        .spawn(move || take(&socket, wanted, &tell, &board, &stopped))?;
    Ok(Ears {
        stop,
        thread: Some(thread),
    })
}

fn take(
    socket: &UdpSocket,
    wanted: bool,
    tell: &SyncSender<(Instant, Sound)>,
    board: &Board,
    stop: &AtomicBool,
) {
    let mut bytes = [0; LONGEST];
    let mut news = News::new(wanted, Instant::now());
    while !stop.load(Ordering::Relaxed) {
        let read = match socket.recv(&mut bytes) {
            Ok(length) => Some(Message::read(&bytes[..length])),
            Err(e) => {
                // Windows and Linux have different words for "nothing came in time".
                if !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) {
                    warn!(error = %e, "a message of the ears is lost");
                    std::thread::sleep(EVERY);
                }
                None
            }
        };
        if let Some(Ok(message)) = &read
            && let Some((at, sound)) = message.sound
        {
            let _ = tell.try_send((clock::instant(at), sound));
        }
        if let Some(told) = news.hear(read, Instant::now()) {
            info!(state = ?told.state, source = told.source, error = told.error, "the sound");
            board.sound(|sound| {
                (sound.state, sound.source, sound.error) = (told.state, told.source, told.error);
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
}

/// Keeps what was said last, so that only what changes is said again.
struct News {
    wanted: bool,
    /// The last message.
    last: Instant,
    told: Told,
}

impl News {
    fn new(wanted: bool, now: Instant) -> News {
        News {
            wanted,
            last: now,
            told: Told {
                state: SoundState::Starting,
                source: None,
                error: None,
            },
        }
    }

    /// `read` is a message or what is wrong with it, `None` when there was none.
    fn hear(&mut self, read: Option<Result<Message, Option<u32>>>, now: Instant) -> Option<Told> {
        let told = match read {
            None if now.saturating_duration_since(self.last) < GONE => return None,
            None => Told {
                state: if self.wanted {
                    SoundState::Missing
                } else {
                    SoundState::Unset
                },
                source: None,
                error: None,
            },
            Some(read) => {
                self.last = now;
                Told::of(read)
            }
        };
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(state: State) -> Message {
        Message {
            state,
            device: Some("wall".into()),
            sound: None,
        }
    }

    #[test]
    fn every_state_is_told_once_with_its_reason() {
        let now = Instant::now();
        let mut news = News::new(true, now);
        for (state, expected, error) in [
            (State::Unset, SoundState::Unset, None),
            (State::Waiting, SoundState::Waiting, None),
            (State::Refused, SoundState::Refused, None),
            (State::Failed("x".into()), SoundState::Failed, Some("x")),
            (State::Unconnected, SoundState::Unconnected, None),
            (State::Hearing, SoundState::Hearing, None),
        ] {
            let told = news.hear(Some(Ok(message(state.clone()))), now).unwrap();
            assert_eq!(told.state, expected);
            assert_eq!(told.source.as_deref(), Some("wall"));
            assert_eq!(told.error.as_deref(), error);
            let again = news.hear(Some(Ok(message(state))), now);
            assert_eq!(again, None, "{expected:?} is known already");
        }
        let foreign = news.hear(Some(Err(Some(7))), now).unwrap();
        assert_eq!(foreign.state, SoundState::Foreign);
        assert!(foreign.error.unwrap().contains("speak version 7"));
        let nonsense = news.hear(Some(Err(None)), now).unwrap();
        assert!(nonsense.error.unwrap().contains("no version"));
    }

    #[test]
    fn without_messages_the_other_program_is_missing_when_there_should_be_one() {
        for (wanted, expected) in [(true, SoundState::Missing), (false, SoundState::Unset)] {
            let start = Instant::now();
            let mut news = News::new(wanted, start);
            let at = |ms| start + Duration::from_millis(ms);
            assert_eq!(news.hear(None, at(1_999)), None, "it may still come");
            let told = news.hear(None, at(2_000)).unwrap();
            assert_eq!((told.state, told.source), (expected, None));
            assert_eq!(news.hear(None, at(9_000)), None);

            news.hear(Some(Ok(message(State::Hearing))), at(10_000));
            assert_eq!(news.hear(None, at(11_999)), None);
            assert_eq!(news.hear(None, at(12_000)).unwrap().state, expected);
        }
    }

    #[test]
    fn the_values_go_to_the_drawing_with_their_moments() {
        let board = Arc::new(Board::default());
        // The system knows a port nobody uses.
        let somebody = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = somebody.local_addr().unwrap().port();
        let (none, silent) = start(port, true, &board);
        assert!(none.is_none() && silent.recv().is_err());
        let told = board.status().sound;
        assert_eq!(told.state, SoundState::Failed);
        assert!(told.error.unwrap().contains(&port.to_string()));

        drop(somebody);
        let (ears, news) = start(port, true, &board);
        assert!(ears.is_some());
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        let sound = Sound {
            level: 0.5,
            ..Sound::SILENCE
        };
        let before = Instant::now();
        let message = Message {
            sound: Some((clock::now(), sound)),
            ..message(State::Hearing)
        };
        other
            .send_to(&message.write(), ("127.0.0.1", port))
            .unwrap();
        let (at, heard) = news.recv_timeout(Duration::from_secs(30)).unwrap();
        assert_eq!(heard, sound);
        let near = Duration::from_millis(5);
        assert!(at + near >= before && at <= Instant::now());
        let end = Instant::now() + Duration::from_secs(30);
        while board.status().sound.state != SoundState::Hearing {
            assert!(Instant::now() < end, "{:?}", board.status().sound);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(board.status().sound.source.as_deref(), Some("wall"));
        drop(ears);
        assert!(news.recv().is_err(), "it has stopped");
    }
}
