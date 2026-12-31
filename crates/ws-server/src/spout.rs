//! The same pictures over Spout, for a Resolume on this computer (zbynekdrlik/wall-songs#112). NDI
//! goes on beside it and never waits for it: a picture that comes while the one before it is still
//! on its way is left out here.

use crate::board::Outgoing;
use crate::pace::Every;
use crate::times::Times;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};
use tracing::{info, warn};
use ws_api::{OutputState, Spout};
use ws_engine::Picture;
use ws_ndi::Outbox;

use spout_out::{Sender, Sent, SpoutError};

/// After a failure another sender is opened so much later.
const AGAIN: Duration = Duration::from_secs(5);
/// How often the counters go to the board.
const REPORT: Duration = Duration::from_secs(1);
/// So long the sources stay away for whoever is about to end this program.
const AWAY: Duration = Duration::from_secs(10);
/// Whoever that is waits at most so long until they are gone.
const LEAVE: Duration = Duration::from_millis(500);

/// Takes a picture when the one before it is gone.
pub type Way = Outbox<Arc<Picture>>;

/// The source `name`, with a thread of its own. What is wrong with it is on the board, and it is
/// tried again.
pub fn open(name: &str, board: &Arc<Outgoing>) -> std::io::Result<Way> {
    let (name, board) = (name.to_string(), board.clone());
    // A sender stays on the thread that made it.
    let begin = move || {
        let mut source = Source::new(name, board, Sender::open);
        move |picture: Arc<Picture>| {
            source.pass(Instant::now(), |sender| {
                sender.send(spout_out::Picture {
                    width: picture.width,
                    height: picture.height,
                    stride: picture.stride(),
                    rgba: picture.rgba(),
                })
            });
            ControlFlow::Continue(())
        }
    };
    Outbox::begin("spout", 0, begin)
}

/// `S` is a sender of Spout.
struct Source<S> {
    name: String,
    board: Arc<Outgoing>,
    open: fn(&str) -> Result<S, SpoutError>,
    sender: Option<S>,
    /// After a failure: when the next one is opened.
    next: Option<Instant>,
    /// What was said about it last.
    said: Option<SpoutError>,
    sent: u64,
    send: Times,
    report: Every,
}

impl<S> Source<S> {
    fn new(
        name: String,
        board: Arc<Outgoing>,
        open: fn(&str) -> Result<S, SpoutError>,
    ) -> Source<S> {
        let spout = Spout {
            name: name.clone(),
            ..Spout::default()
        };
        board.write(|output| output.spout = Some(spout));
        Source {
            name,
            board,
            open,
            sender: None,
            next: None,
            said: None,
            sent: 0,
            send: Times::default(),
            report: Every::new(REPORT, Instant::now()),
        }
    }

    /// Sends a picture with the sender, when there is one or one can be opened.
    fn pass(&mut self, now: Instant, send: impl FnOnce(&mut S) -> Result<Sent, SpoutError>) {
        if self.board.is_away(now) {
            if self.sender.take().is_some() {
                info!(name = self.name, "the source of Spout is gone");
            }
            self.board.over_spout(OutputState::Starting, None);
            return;
        }
        if self.sender.is_none() && self.next.is_none_or(|next| now >= next) {
            match (self.open)(&self.name) {
                Ok(sender) => self.sender = Some(sender),
                Err(e) => self.failed(now, e),
            }
        }
        let Some(sender) = &mut self.sender else {
            return;
        };
        match send(sender) {
            Ok(sent) => self.passed(now, sent),
            Err(e) if e.is_one_picture() => self.say(e),
            Err(e) => {
                self.sender = None;
                self.failed(now, e);
            }
        }
    }

    fn passed(&mut self, now: Instant, sent: Sent) {
        if sent.left_out {
            return;
        }
        if self.board.over_spout(OutputState::Sending, None) != OutputState::Sending {
            info!(name = self.name, "the pictures go out over Spout");
            self.board.spout_begins(now);
            self.said = None;
        }
        self.sent += 1;
        self.send.add(sent.took);
        self.board.spout_sent(now);
        if self.report.due(now) {
            let (sent, send) = (self.sent, self.send.spread());
            self.board
                .spout(|spout| (spout.sent, spout.send) = (sent, send));
        }
    }

    /// There is no sender. The reason stays on the board until pictures go out again.
    fn failed(&mut self, now: Instant, e: SpoutError) {
        self.next = Some(now + AGAIN);
        let why = Some(e.to_string());
        self.board.over_spout(OutputState::Unavailable, why);
        self.say(e);
    }

    /// Once, however often it comes until the pictures go out again.
    fn say(&mut self, e: SpoutError) {
        if self.said.as_ref() != Some(&e) {
            warn!(name = self.name, error = %e, "Spout");
            self.said = Some(e);
        }
    }
}

/// For whoever is about to end this program without asking it. A program that ends in the middle of
/// a picture leaves its lock behind, and the receivers may keep that (`spout_out`). So the sources go
/// away first; they come again after [`AWAY`].
pub async fn leave(streams: [&Outgoing; 2]) {
    let until = Instant::now() + AWAY;
    for stream in streams {
        stream.stay_away(until);
    }
    let gone = async {
        while streams.iter().any(|stream| stream.is_over_spout()) {
            sleep(Duration::from_millis(5)).await;
        }
    };
    if timeout(LEAVE, gone).await.is_err() {
        warn!("a source of Spout does not go");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// What the next openings give; after them there is always a sender.
        static OPENINGS: RefCell<Vec<SpoutError>> = const { RefCell::new(Vec::new()) };
    }

    /// A sender of the test: how many pictures it got.
    fn sender(_name: &str) -> Result<u32, SpoutError> {
        OPENINGS.with_borrow_mut(|list| list.pop().map_or(Ok(0), Err))
    }

    const FINE: Sent = Sent {
        took: Duration::from_millis(1),
        left_out: false,
        listed_again: false,
    };

    /// A source, its board, and a clock of seconds.
    fn source() -> (Source<u32>, Arc<Outgoing>, impl Fn(f32) -> Instant) {
        let (board, start) = (Arc::<Outgoing>::default(), Instant::now());
        let source = Source::new("TXT".into(), board.clone(), sender);
        let at = move |seconds| start + Duration::from_secs_f32(seconds);
        (source, board, at)
    }

    fn told(board: &Outgoing) -> Spout {
        board.told().spout.unwrap()
    }

    fn state(board: &Outgoing) -> (OutputState, Option<String>) {
        let told = told(board);
        (told.state, told.error)
    }

    /// Takes the picture, and how many this sender has had with it.
    fn take(count: &mut u32) -> Result<Sent, SpoutError> {
        *count += 1;
        Ok(FINE)
    }

    #[test]
    fn the_pictures_go_out_and_are_counted() {
        let (mut source, board, at) = source();
        assert_eq!(told(&board).name, "TXT");
        assert_eq!(state(&board), (OutputState::Starting, None));
        for i in 0..=660_u16 {
            source.pass(at(f32::from(i) / 60.0), take);
        }
        assert_eq!(state(&board), (OutputState::Sending, None));
        let told = told(&board);
        assert_eq!(source.sender, Some(661), "always the same sender");
        assert_eq!(told.send.max, 1.0);
        assert!((600..=661).contains(&told.sent), "{}", told.sent);
    }

    #[test]
    fn one_lost_picture_does_not_end_the_sender() {
        let (mut source, board, at) = source();
        source.pass(at(0.0), take);
        let lost = SpoutError::NotCopied(2000);
        source.pass(at(0.1), |_| Err(lost.clone()));
        assert_eq!(source.said, Some(lost));
        let left_out = Sent {
            left_out: true,
            ..FINE
        };
        source.pass(at(0.2), |_| Ok(left_out));
        assert_eq!(source.sent, 1, "neither went out");
        source.pass(at(0.3), take);
        assert_eq!((source.sender, source.sent), (Some(2), 2));
        assert_eq!(state(&board), (OutputState::Sending, None));
    }

    #[test]
    fn a_failure_is_told_and_another_sender_opened_after_a_while() {
        let (mut source, board, at) = source();
        source.pass(at(0.0), take);
        source.pass(at(0.1), take);
        let taken = SpoutError::Taken { name: "TXT".into() };
        source.pass(at(1.0), |_| Err(taken.clone()));
        let why = Some("another program sends over Spout as \"TXT\"".to_string());
        assert_eq!(state(&board), (OutputState::Unavailable, why));
        source.pass(at(5.9), |_| panic!("it is too early"));
        assert_eq!(source.sender, None);

        // The next one does not open either, for another reason.
        OPENINGS.set(vec![SpoutError::NoCard]);
        source.pass(at(6.0), |_| panic!("there is none"));
        assert_eq!(state(&board).0, OutputState::Unavailable);
        assert_eq!(source.said, Some(SpoutError::NoCard));
        source.pass(at(10.9), |_| panic!("it is too early"));

        source.pass(at(11.0), take);
        assert_eq!(source.sender, Some(1), "a new one");
        assert_eq!(state(&board), (OutputState::Sending, None));
        assert_eq!(source.said, None, "the same trouble is news again");
    }

    #[tokio::test(start_paused = true)]
    async fn the_sources_go_away_for_who_ends_the_program_and_come_again() {
        let (mut source, board, _) = source();
        let other = Outgoing::default();
        let now = Instant::now();
        source.pass(now, take);
        assert!(board.is_over_spout());
        leave([&board, &other]).await;
        assert!(board.is_over_spout(), "without a picture it cannot go");

        let picture = Instant::now();
        source.pass(picture, |_| panic!("it goes away"));
        assert_eq!(source.sender, None);
        assert_eq!(state(&board), (OutputState::Starting, None));
        leave([&board, &other]).await;
        source.pass(Instant::now(), |_| panic!("it is away"));
        source.pass(Instant::now() + AWAY, take);
        assert_eq!(source.sender, Some(1));
        assert!(board.is_over_spout());
    }
}
