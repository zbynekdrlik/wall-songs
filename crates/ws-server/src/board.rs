//! What the engine and the output say about themselves. They write about once a second, readers
//! copy; nobody holds the lock while working.

use crate::VERSION;
use crate::cues::Cue;
use crate::event::Desk;
use crate::glimpse::{Copies, Glimpse};
use crate::guard::Guard;
use crate::hall::Hall;
use crate::lights::Lights;
use crate::live::Shown;
use crate::own::At;
use crate::rate::Rate;
use crate::sung::Singing;
use crate::wall::Wall;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use ws_api::{
    Asks, Backgrounds, Engine, EngineState, Https, LastNote, Midi, Output, OutputState, PowerState,
    Presenter, Songs, Sound, Spout, Status,
};
use ws_midi::Heard;
use ws_model::Track;

pub struct Board {
    started: Instant,
    /// Watches everything that draws and sends.
    pub guard: Guard,
    state: Mutex<PowerState>,
    engine: Mutex<Engine>,
    /// The stream with the texts.
    pub texts: Arc<Outgoing>,
    /// The stream with what is behind them, and what draws it; `None` when nothing does.
    pub behind: Arc<Outgoing>,
    /// Both together, for a page that somebody looks at.
    pub glimpse: Glimpse,
    backgrounds: Mutex<Option<Backgrounds>>,
    midi: Mutex<Midi>,
    /// The last note that meant something, and what.
    cue: Mutex<Option<(Heard, Cue)>>,
    sound: Mutex<Sound>,
    place: Mutex<At>,
    /// The real sound of the songs, for a page that listens.
    pub hall: Hall,
    presenter: Mutex<Presenter>,
    songs: Mutex<Songs>,
    event: Mutex<Desk>,
    https: Mutex<Option<Https>>,
    /// What the wall shows. It stays when wall-songs is turned off.
    pub wall: Wall,
    /// The colours of the lights in the hall.
    pub lights: Lights,
    /// What listens to a recording for the words of a song.
    pub singing: Singing,
    /// For the page of the operator, who cannot wait a second for it.
    live: watch::Sender<Shown>,
}

impl Default for Board {
    fn default() -> Board {
        let guard = Guard::default();
        let outgoing = || {
            Arc::new(Outgoing {
                guard: guard.clone(),
                ..Outgoing::default()
            })
        };
        Board {
            started: Instant::now(),
            state: Mutex::default(),
            engine: Mutex::default(),
            texts: outgoing(),
            behind: outgoing(),
            guard,
            glimpse: Glimpse::default(),
            backgrounds: Mutex::default(),
            midi: Mutex::default(),
            cue: Mutex::default(),
            sound: Mutex::default(),
            place: Mutex::default(),
            hall: Hall::default(),
            presenter: Mutex::default(),
            songs: Mutex::default(),
            event: Mutex::default(),
            https: Mutex::default(),
            wall: Wall::default(),
            lights: Lights::default(),
            singing: Singing::default(),
            live: watch::Sender::default(),
        }
    }
}

/// A thread that panicked while writing has at worst left an older value.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A stream whose last picture is older than this has a break.
const BREAK: Duration = Duration::from_millis(500);

/// What a stream says about itself.
#[derive(Default)]
pub struct Outgoing {
    output: Mutex<Output>,
    rate: Mutex<Rate>,
    /// The same for Spout, and whether anybody is in there.
    spout_rate: Mutex<Rate>,
    door: Mutex<Door>,
    pub copies: Copies,
    /// That of the board.
    pub guard: Guard,
}

/// The way into Spout. In one piece, so that nobody slips in while somebody closes it.
#[derive(Default)]
struct Door {
    closed_until: Option<Instant>,
    is_inside: bool,
}

impl Outgoing {
    pub fn told(&self) -> Output {
        // It is written at every picture, so it is not held while the rest is read.
        let now = Instant::now();
        let rate = lock(&self.rate).rate(now);
        let over_spout = lock(&self.spout_rate).rate(now);
        let output = lock(&self.output).clone();
        let spout = output.spout.map(|spout| Spout {
            rate: over_spout,
            ..spout
        });
        Output {
            rate,
            spout,
            ..output
        }
    }

    pub fn write(&self, write: impl FnOnce(&mut Output)) {
        write(&mut lock(&self.output));
    }

    /// It is open; the pictures are counted from then on.
    pub fn sending(&self, runtime: &str, since: Instant) {
        self.write(|output| {
            output.state = OutputState::Sending;
            output.runtime = Some(runtime.into());
        });
        lock(&self.rate).begin(Some(since));
    }

    /// Nothing is sent any more, or never was.
    pub fn unavailable(&self, error: String) {
        self.write(|output| {
            output.state = OutputState::Unavailable;
            output.error = Some(error);
        });
        lock(&self.rate).begin(None);
    }

    /// A picture went out.
    pub fn sent(&self, at: Instant) {
        lock(&self.rate).sent(at);
    }

    /// Only for who sends over Spout.
    pub fn spout(&self, write: impl FnOnce(&mut Spout)) {
        self.write(|output| write(output.spout.get_or_insert_default()));
    }

    /// How the sending over Spout goes from now on; returns how it went before.
    pub fn over_spout(&self, state: OutputState, error: Option<String>) -> OutputState {
        let mut before = state;
        self.spout(|spout| {
            before = std::mem::replace(&mut spout.state, state);
            spout.error = error;
        });
        if state != OutputState::Sending {
            lock(&self.spout_rate).begin(None);
        }
        before
    }

    /// The pictures over Spout are counted from now on.
    pub fn spout_begins(&self, now: Instant) {
        lock(&self.spout_rate).begin(Some(now));
    }

    pub fn spout_sent(&self, at: Instant) {
        lock(&self.spout_rate).sent(at);
    }

    /// Nobody gets into Spout until then. Who is inside already goes at the next picture.
    pub fn close_spout(&self, until: Instant) {
        lock(&self.door).closed_until = Some(until);
    }

    /// Before anything is asked of Spout. `false`: it is closed.
    pub fn enter_spout(&self, now: Instant) -> bool {
        let mut door = lock(&self.door);
        let is_open = door.closed_until.is_none_or(|until| now >= until);
        door.is_inside |= is_open;
        is_open
    }

    /// There is no sender any more.
    pub fn left_spout(&self) {
        lock(&self.door).is_inside = false;
    }

    /// Whether there is a sender, or one is being made.
    pub fn is_in_spout(&self) -> bool {
        lock(&self.door).is_inside
    }

    /// Whether pictures go out now, one after another.
    fn goes_out(&self, now: Instant) -> bool {
        let last = lock(&self.rate).last();
        let late = |at| now.saturating_duration_since(at) > BREAK;
        lock(&self.output).state == OutputState::Sending && last.is_some_and(|at| !late(at))
    }

    /// Whoever draws for it starts from the beginning.
    pub fn starting(&self) {
        self.write(|output| *output = Output::default());
        lock(&self.rate).begin(None);
        lock(&self.spout_rate).begin(None);
    }

    /// Whoever draws for it has failed.
    pub fn stopped(&self) {
        self.write(|output| {
            output.state = OutputState::default();
            if let Some(spout) = &mut output.spout {
                spout.state = OutputState::default();
            }
        });
        lock(&self.rate).begin(None);
        lock(&self.spout_rate).begin(None);
    }
}

impl Board {
    /// Nobody works now. Whoever starts next writes on an empty board; off, it stays empty. The
    /// page goes on, so what is said about its address stays.
    pub fn clear(&self, state: PowerState) {
        *lock(&self.state) = state;
        *lock(&self.engine) = Engine::default();
        self.texts.starting();
        self.behind.starting();
        *lock(&self.backgrounds) = None;
        *lock(&self.midi) = Midi::default();
        *lock(&self.cue) = None;
        *lock(&self.sound) = Sound::default();
        *lock(&self.presenter) = Presenter::default();
        *lock(&self.songs) = Songs::default();
        *lock(&self.event) = Desk::default();
        self.lights.clear();
        self.live(Shown::default());
    }

    pub fn state(&self) -> PowerState {
        *lock(&self.state)
    }

    pub fn status(&self) -> Status {
        // It is written at every note, so it is not held while the rest is read.
        let last = lock(&self.cue).map(last_note);
        Status {
            version: VERSION.into(),
            uptime_s: self.started.elapsed().as_secs(),
            state: self.state(),
            engine: lock(&self.engine).clone(),
            output: self.texts.told(),
            backgrounds: lock(&self.backgrounds).clone().map(|told| Backgrounds {
                output: self.behind.told(),
                ..told
            }),
            midi: Midi {
                last,
                ..lock(&self.midi).clone()
            },
            sound: lock(&self.sound).clone(),
            presenter: lock(&self.presenter).clone(),
            songs: lock(&self.songs).clone(),
            event: lock(&self.event).told().clone(),
            https: lock(&self.https).clone(),
            wall: self.wall.page().borrow().clone(),
            lights: self.lights.page().borrow().clone(),
        }
    }

    /// Whether every stream that should go out does, so that the wall can have them.
    pub fn goes_out(&self, now: Instant) -> bool {
        let behind = lock(&self.backgrounds).is_some();
        self.texts.goes_out(now) && (!behind || self.behind.goes_out(now))
    }

    pub fn engine(&self, write: impl FnOnce(&mut Engine)) {
        write(&mut lock(&self.engine));
    }

    pub fn midi(&self, write: impl FnOnce(&mut Midi)) {
        write(&mut lock(&self.midi));
    }

    pub fn sound(&self, write: impl FnOnce(&mut Sound)) {
        write(&mut lock(&self.sound));
    }

    /// Which song AbleSet plays.
    pub fn place<T>(&self, work: impl FnOnce(&mut At) -> T) -> T {
        work(&mut lock(&self.place))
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
        self.texts.starting();
    }

    pub fn failed(&self, error: String) {
        self.engine(|engine| {
            engine.state = EngineState::Failed;
            engine.error = Some(error);
        });
        self.texts.stopped();
    }

    /// The drawing of the backgrounds starts from the beginning, with the reason of its last
    /// failure as above.
    pub fn backgrounds_starting(&self) {
        let mut told = lock(&self.backgrounds);
        let error = told.take().and_then(|told| told.error);
        *told = Some(Backgrounds {
            error,
            ..Backgrounds::default()
        });
        self.behind.starting();
    }

    pub fn backgrounds_failed(&self, error: String) {
        self.backgrounds(|told| {
            told.state = EngineState::Failed;
            told.error = Some(error);
        });
        self.behind.stopped();
    }

    /// Only for who draws them.
    pub fn backgrounds(&self, write: impl FnOnce(&mut Backgrounds)) {
        write(lock(&self.backgrounds).get_or_insert_default());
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
            Cue::Background(number) => Asks::Background(number),
        },
        ago_s: heard.at.elapsed().as_secs(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_can_have_the_streams_only_when_all_of_them_go_out() {
        let board = Board::default();
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        assert!(!board.goes_out(start), "nothing is there yet");
        board.texts.sent(start);
        assert!(!board.goes_out(start), "it is not open");
        board.texts.sending("6", start);
        assert!(!board.goes_out(start), "no picture has gone out");
        board.texts.sent(start);
        assert!(board.goes_out(after(500)));
        assert!(!board.goes_out(after(501)), "a break");
        // Backgrounds that should be there count as well.
        board.backgrounds_starting();
        assert!(!board.goes_out(start));
        board.behind.sending("6", start);
        board.behind.sent(start);
        assert!(board.goes_out(after(400)));
        board.texts.sent(after(600));
        assert!(!board.goes_out(after(600)), "they stand still");
        board.behind.sent(after(600));
        assert!(board.goes_out(after(600)));
        board.failed("no card".into());
        assert!(!board.goes_out(after(600)));
    }

    #[test]
    fn the_second_stream_is_told_only_where_there_is_one() {
        let board = Board::default();
        assert_eq!(board.status().backgrounds, None);
        board.backgrounds_starting();
        let told = || board.status().backgrounds.unwrap();
        assert_eq!((told().state, told().error), (EngineState::Starting, None));
        board.behind.write(|output| output.name = "BG".into());
        assert_eq!(told().output.name, "BG");
        board.backgrounds_failed("no card".into());
        assert_eq!(told().state, EngineState::Failed);
        assert_eq!(told().error.as_deref(), Some("no card"));
        // The reason stays until it draws.
        board.backgrounds(|told| told.pictures = 7);
        assert_eq!(told().pictures, 7);
        board.backgrounds_starting();
        assert_eq!((told().state, told().pictures), (EngineState::Starting, 0));
        assert_eq!(told().error.as_deref(), Some("no card"));
        board.clear(PowerState::Off);
        assert_eq!(board.status().backgrounds, None);
    }

    #[test]
    fn the_last_note_is_told_with_its_age_and_meaning() {
        let board = Board::default();
        assert_eq!(board.status().midi.last, None);
        for (cue, asks) in [
            (Cue::Deck(6), Asks::Deck(6)),
            (Cue::Phrase(Track::Main, 3), Asks::Main(3)),
            (Cue::Phrase(Track::Second, 4), Asks::Second(4)),
            (Cue::Background(2), Asks::Background(2)),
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
        board
            .texts
            .sending("NDI", Instant::now() - Duration::from_secs(60));
        board.texts.sent(Instant::now());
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
            board.texts.sending("NDI", ago(60));
            for _ in 0..20 {
                board.texts.sent(ago(1));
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
        board.texts.unavailable("no NDI".into());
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
    fn how_it_goes_over_spout_is_told_beside_the_network() {
        let board = Board::default();
        let ago = |seconds| Instant::now() - Duration::from_secs(seconds);
        let texts = &board.texts;
        let told = || {
            let spout = board.status().output.spout.unwrap();
            (spout.state, spout.rate, spout.error)
        };
        let open = || {
            texts.over_spout(OutputState::Sending, None);
            texts.spout_begins(ago(60));
            for _ in 0..20 {
                texts.spout_sent(ago(1));
            }
            assert_eq!(told(), (OutputState::Sending, Some(2.0), None));
        };
        assert_eq!(board.status().output.spout, None);
        open();
        assert_eq!(board.status().output.rate, None, "not that of the network");
        let error = Some("no card".to_string());
        let before = texts.over_spout(OutputState::Unavailable, error.clone());
        assert_eq!(before, OutputState::Sending);
        assert_eq!(told(), (OutputState::Unavailable, None, error));
        open();
        board.failed("no card".into());
        assert_eq!(told(), (OutputState::Starting, None, None));
        open();
        board.starting();
        assert_eq!(board.status().output.spout, None);
        texts.over_spout(OutputState::Sending, None);
        assert_eq!(told().1, None, "it counts anew");
    }

    #[test]
    fn nobody_gets_into_spout_while_it_is_closed() {
        let texts = Outgoing::default();
        let now = Instant::now();
        let until = now + Duration::from_secs(10);
        assert!(!texts.is_in_spout());
        assert!(texts.enter_spout(now) && texts.is_in_spout());
        texts.close_spout(until);
        assert!(!texts.enter_spout(now));
        assert!(texts.is_in_spout(), "it was in there before");
        texts.left_spout();
        assert!(!texts.enter_spout(until - Duration::from_millis(1)));
        assert!(!texts.is_in_spout());
        assert!(texts.enter_spout(until) && texts.is_in_spout());
    }

    #[test]
    fn a_failure_stays_visible_while_the_engine_starts_again() {
        let board = Board::default();
        board.engine(|engine| (engine.state, engine.pictures) = (EngineState::Drawing, 100));
        board
            .texts
            .write(|output| (output.state, output.sent) = (OutputState::Sending, 100));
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
