//! What the engine and the output say about themselves. They write about once a second, readers
//! copy; nobody holds the lock while working.

use crate::VERSION;
use crate::cues::Cue;
use crate::event::Desk;
use crate::live::Shown;
use crate::rate::Rate;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use tokio::sync::watch;
use ws_api::{
    Asks, Engine, EngineState, Https, LastNote, Midi, Output, OutputState, PowerState, Presenter,
    Songs, Sound, Status,
};
use ws_midi::Heard;
use ws_model::Track;

pub struct Board {
    started: Instant,
    state: Mutex<PowerState>,
    engine: Mutex<Engine>,
    output: Mutex<Output>,
    rate: Mutex<Rate>,
    midi: Mutex<Midi>,
    /// The last note that meant something, and what.
    cue: Mutex<Option<(Heard, Cue)>>,
    sound: Mutex<Sound>,
    presenter: Mutex<Presenter>,
    songs: Mutex<Songs>,
    event: Mutex<Desk>,
    https: Mutex<Option<Https>>,
    /// For the page of the operator, who cannot wait a second for it.
    live: watch::Sender<Shown>,
}

impl Default for Board {
    fn default() -> Board {
        Board {
            started: Instant::now(),
            state: Mutex::default(),
            engine: Mutex::default(),
            output: Mutex::default(),
            rate: Mutex::default(),
            midi: Mutex::default(),
            cue: Mutex::default(),
            sound: Mutex::default(),
            presenter: Mutex::default(),
            songs: Mutex::default(),
            event: Mutex::default(),
            https: Mutex::default(),
            live: watch::Sender::default(),
        }
    }
}

/// A thread that panicked while writing has at worst left an older value.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Board {
    /// Nobody works now. Whoever starts next writes on an empty board; off, it stays empty. The
    /// page goes on, so what is said about its address stays.
    pub fn clear(&self, state: PowerState) {
        *lock(&self.state) = state;
        *lock(&self.engine) = Engine::default();
        *lock(&self.output) = Output::default();
        *lock(&self.rate) = Rate::default();
        *lock(&self.midi) = Midi::default();
        *lock(&self.cue) = None;
        *lock(&self.sound) = Sound::default();
        *lock(&self.presenter) = Presenter::default();
        *lock(&self.songs) = Songs::default();
        *lock(&self.event) = Desk::default();
        self.live(Shown::default());
    }

    pub fn state(&self) -> PowerState {
        *lock(&self.state)
    }

    pub fn status(&self) -> Status {
        // Both are written at every picture and note, so they are not held while the rest is read.
        let rate = lock(&self.rate).rate(Instant::now());
        let last = lock(&self.cue).map(last_note);
        Status {
            version: VERSION.into(),
            uptime_s: self.started.elapsed().as_secs(),
            state: self.state(),
            engine: lock(&self.engine).clone(),
            output: Output {
                rate,
                ..lock(&self.output).clone()
            },
            midi: Midi {
                last,
                ..lock(&self.midi).clone()
            },
            sound: lock(&self.sound).clone(),
            presenter: lock(&self.presenter).clone(),
            songs: lock(&self.songs).clone(),
            event: lock(&self.event).told().clone(),
            https: lock(&self.https).clone(),
        }
    }

    pub fn engine(&self, write: impl FnOnce(&mut Engine)) {
        write(&mut lock(&self.engine));
    }

    pub fn output(&self, write: impl FnOnce(&mut Output)) {
        write(&mut lock(&self.output));
    }

    /// The stream is open; the pictures are counted from then on.
    pub fn sending(&self, runtime: &str, since: Instant) {
        self.output(|output| {
            output.state = OutputState::Sending;
            output.runtime = Some(runtime.into());
        });
        lock(&self.rate).begin(Some(since));
    }

    /// Nothing is sent any more, or never was.
    pub fn unavailable(&self, error: String) {
        self.output(|output| {
            output.state = OutputState::Unavailable;
            output.error = Some(error);
        });
        lock(&self.rate).begin(None);
    }

    /// A picture went out.
    pub fn sent(&self, at: Instant) {
        lock(&self.rate).sent(at);
    }

    pub fn midi(&self, write: impl FnOnce(&mut Midi)) {
        write(&mut lock(&self.midi));
    }

    pub fn sound(&self, write: impl FnOnce(&mut Sound)) {
        write(&mut lock(&self.sound));
    }

    pub fn presenter(&self, write: impl FnOnce(&mut Presenter)) {
        write(&mut lock(&self.presenter));
    }

    /// A note asked for a song or a phrase.
    pub fn cue(&self, heard: Heard, cue: Cue) {
        *lock(&self.cue) = Some((heard, cue));
    }

    pub fn songs(&self, songs: Songs) {
        *lock(&self.songs) = songs;
    }

    /// What is known about the nearest event.
    pub fn event<T>(&self, work: impl FnOnce(&mut Desk) -> T) -> T {
        work(&mut lock(&self.event))
    }

    /// How the page is served under its public name.
    pub fn https(&self, https: Https) {
        *lock(&self.https) = Some(https);
    }

    /// Whoever watches hears about it at once, if anything is new.
    pub fn live(&self, shown: Shown) {
        self.live.send_if_modified(|before| {
            let changed = *before != shown;
            *before = shown;
            changed
        });
    }

    pub fn watch(&self) -> watch::Receiver<Shown> {
        self.live.subscribe()
    }

    /// The engine starts from the beginning. The reason of the last failure stays until it draws,
    /// so that an engine that fails again and again does not hide it half of the time.
    pub fn starting(&self) {
        self.engine(|engine| {
            *engine = Engine {
                error: engine.error.take(),
                ..Engine::default()
            }
        });
        self.output(|output| *output = Output::default());
        lock(&self.rate).begin(None);
    }

    pub fn failed(&self, error: String) {
        self.engine(|engine| {
            engine.state = EngineState::Failed;
            engine.error = Some(error);
        });
        self.output(|output| output.state = Default::default());
        lock(&self.rate).begin(None);
    }
}

fn last_note((heard, cue): (Heard, Cue)) -> LastNote {
    LastNote {
        channel: heard.note.channel,
        note: heard.note.number,
        asks: match cue {
            Cue::Deck(deck) => Asks::Deck(deck),
            Cue::Phrase(Track::Main, number) => Asks::Main(number),
            Cue::Phrase(Track::Second, number) => Asks::Second(number),
        },
        ago_s: heard.at.elapsed().as_secs(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_last_note_is_told_with_its_age_and_meaning() {
        let board = Board::default();
        assert_eq!(board.status().midi.last, None);
        for (cue, asks) in [
            (Cue::Deck(6), Asks::Deck(6)),
            (Cue::Phrase(Track::Main, 3), Asks::Main(3)),
            (Cue::Phrase(Track::Second, 4), Asks::Second(4)),
        ] {
            let note = cue.note().unwrap();
            let at = Instant::now() - Duration::from_secs(5);
            board.cue(Heard { at, note }, cue);
            let last = board.status().midi.last.unwrap();
            assert_eq!((last.channel, last.note), (note.channel, note.number));
            assert_eq!(last.asks, asks);
            assert!((5..60).contains(&last.ago_s), "{last:?}");
        }
    }

    #[test]
    fn a_cleared_board_says_only_whether_it_is_on_and_how_its_page_is_served() {
        let board = Board::default();
        assert_eq!(board.status().https, None);
        board.https(Https {
            until: Some(7),
            ..Https::default()
        });
        assert_eq!(board.state(), PowerState::On);
        let empty = board.status();
        board.engine(|engine| engine.state = EngineState::Drawing);
        board.sending("NDI", Instant::now() - Duration::from_secs(60));
        board.sent(Instant::now());
        board.midi(|midi| midi.port = Some("port".into()));
        let cue = Cue::Deck(6);
        let (at, note) = (Instant::now(), cue.note().unwrap());
        board.cue(Heard { at, note }, cue);
        board.sound(|sound| sound.error = Some("x".into()));
        board.presenter(|presenter| presenter.error = Some("x".into()));
        board.songs(Songs {
            preparing: true,
            ..Songs::default()
        });
        board.event(Desk::asking);
        let mut shown = Shown::default();
        shown.live.black = true;
        board.live(shown);
        let mut page = board.watch();
        let full = board.status();

        board.clear(PowerState::Off);
        assert_eq!(board.status().https.unwrap().until, Some(7));
        let off = Status {
            state: PowerState::Off,
            ..empty.clone()
        };
        assert_eq!(board.status(), off);
        assert_ne!(full.output.rate, None);
        assert!(page.has_changed().unwrap());
        assert_eq!(*page.borrow_and_update(), Shown::default());
        board.clear(PowerState::On);
        assert_eq!(board.status(), empty);
    }

    #[test]
    fn a_page_is_woken_only_by_something_new() {
        let board = Board::default();
        let mut page = board.watch();
        let black = || {
            let mut shown = Shown::default();
            shown.live.black = true;
            shown
        };
        board.live(Shown::default());
        assert!(!page.has_changed().unwrap());
        board.live(black());
        assert!(page.has_changed().unwrap());
        assert!(page.borrow_and_update().live.black);
        board.live(black());
        assert!(!page.has_changed().unwrap());
    }

    #[test]
    fn how_fast_the_pictures_go_out_is_known_only_while_there_is_a_stream() {
        let board = Board::default();
        let ago = |seconds| Instant::now() - Duration::from_secs(seconds);
        let open = || {
            board.sending("NDI", ago(60));
            for _ in 0..20 {
                board.sent(ago(1));
            }
            let output = board.status().output;
            assert_eq!(
                (output.state, output.rate),
                (OutputState::Sending, Some(2.0))
            );
            assert_eq!(output.runtime.as_deref(), Some("NDI"));
        };
        assert_eq!(board.status().output.rate, None);
        open();
        board.unavailable("no NDI".into());
        let output = board.status().output;
        assert_eq!(
            (output.state, output.rate),
            (OutputState::Unavailable, None)
        );
        assert_eq!(output.error.as_deref(), Some("no NDI"));
        open();
        board.failed("no card".into());
        assert_eq!(board.status().output.rate, None);
        open();
        board.starting();
        assert_eq!(board.status().output.rate, None);
    }

    #[test]
    fn a_failure_stays_visible_while_the_engine_starts_again() {
        let board = Board::default();
        board.engine(|engine| (engine.state, engine.pictures) = (EngineState::Drawing, 100));
        board.output(|output| (output.state, output.sent) = (OutputState::Sending, 100));
        board.failed("no card".into());
        let status = board.status();
        assert_eq!(status.engine.state, EngineState::Failed);
        assert_eq!(
            status.output.state,
            OutputState::Starting,
            "it does not send"
        );
        assert_eq!(
            status.engine.pictures, 100,
            "how far it came is still known"
        );
        board.starting();
        let status = board.status();
        assert_eq!(status.engine.state, EngineState::Starting);
        assert_eq!(status.engine.error.as_deref(), Some("no card"));
        assert_eq!((status.engine.pictures, status.output.sent), (0, 0));
    }
}
