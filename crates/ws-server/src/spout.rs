//! The same pictures over Spout, for a Resolume on this computer (zbynekdrlik/wall-songs#112). NDI
//! goes on beside it and never waits for it: a picture that comes while the one before it is still
//! on its way is left out here.

use crate::board::Outgoing;
use crate::pace::Every;
use crate::times::Times;
use ndi_stream::Outbox;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};
use tracing::{info, warn};
use ws_api::{OutputState, Spout};
use ws_engine::Picture;

use spout_out::{Sender, Sent, SpoutError};

/// After a failure another sender is opened so much later.
const AGAIN: Duration = Duration::from_secs(5);
/// The same trouble is written into the log again after so long.
const STILL: Duration = Duration::from_secs(600);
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
        let heart = board
            .guard
            .heart(format!("the sending of {name} over Spout"));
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
            heart.beat();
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
    /// What was said about it last, and when.
    said: Option<(SpoutError, Instant)>,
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

    /// Sends a picture, unless somebody has closed the way.
    fn pass(&mut self, now: Instant, send: impl FnOnce(&mut S) -> Result<Sent, SpoutError>) {
        if self.board.enter_spout(now) {
            self.send(now, send);
        } else {
            if self.sender.take().is_some() {
                info!(name = self.name, "the source of Spout is gone");
            }
            self.board.over_spout(OutputState::Starting, None);
        }
        if self.sender.is_none() {
            self.board.left_spout();
        }
    }

    /// With the sender, when there is one or one can be opened.
    fn send(&mut self, now: Instant, send: impl FnOnce(&mut S) -> Result<Sent, SpoutError>) {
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
            Err(e) if e.is_one_picture() => self.say(now, e),
            Err(e) => {
                self.sender = None;
                self.failed(now, e);
            }
        }
    }

    fn passed(&mut self, now: Instant, sent: Sent) {
        // Nobody can take a picture whose source is not in the list.
        if sent.left_out || !sent.listed {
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
        self.say(now, e);
    }

    /// Once, however often it comes, and again when it still does after a while.
    fn say(&mut self, now: Instant, e: SpoutError) {
        let is_said = |(said, at): &(SpoutError, Instant)| *said == e && now - *at < STILL;
        if !self.said.as_ref().is_some_and(is_said) {
            warn!(name = self.name, error = %e, "Spout");
            self.said = Some((e, now));
        }
    }
}

impl<S> Drop for Source<S> {
    fn drop(&mut self) {
        self.sender = None;
        self.board.left_spout();
    }
}

/// For whoever is about to end this program without asking it. A program that ends in the middle of
/// a picture leaves its lock behind, and the receivers may keep that (`spout_out`). So the sources go
/// away first; they come again after [`AWAY`].
pub async fn leave(streams: [&Outgoing; 2]) {
    let until = Instant::now() + AWAY;
    for stream in streams {
        stream.close_spout(until);
    }
    let gone = async {
        while streams.iter().any(|stream| stream.is_in_spout()) {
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
        listed: true,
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
        source.pass(at(0.5), |_| Err(lost.clone()));
        let left_out = Sent {
            left_out: true,
            ..FINE
        };
        source.pass(at(0.6), |_| Ok(left_out));
        assert_eq!(source.sent, 1, "neither went out");
        source.pass(at(0.7), take);
        assert_eq!((source.sender, source.sent), (Some(2), 2));
        assert_eq!(state(&board), (OutputState::Sending, None));

        // The log has it once, and again when it comes back after ten minutes.
        let said = |source: &Source<u32>| source.said.clone().unwrap();
        assert_eq!(said(&source), (lost.clone(), at(0.5)));
        source.pass(at(600.0), |_| Err(lost.clone()));
        assert_eq!(said(&source).1, at(0.5));
        source.pass(at(600.5), |_| Err(lost.clone()));
        assert_eq!(said(&source), (lost.clone(), at(600.5)));
        let other = SpoutError::NotCopied(1);
        source.pass(at(600.75), |_| Err(other.clone()));
        assert_eq!(said(&source), (other, at(600.75)));
    }

    #[test]
    fn a_source_that_nobody_can_find_does_not_send() {
        let (mut source, board, at) = source();
        let unsure = Sent {
            listed: false,
            ..FINE
        };
        source.pass(at(0.0), |_| Ok(unsure));
        assert_eq!(state(&board), (OutputState::Starting, None));
        let why = SpoutError::Refused {
            name: "TXT".into(),
            why: "its list cannot be read",
            holder: None,
        };
        let told = (OutputState::Unavailable, Some(why.to_string()));
        source.pass(at(0.5), |_| Err(why.clone()));
        assert_eq!(state(&board), told);
        // The next sender does not know it either, so the reason stays.
        source.pass(at(5.5), |_| Ok(unsure));
        assert_eq!((state(&board), source.sent), (told, 0));
        source.pass(at(5.6), take);
        assert_eq!(state(&board), (OutputState::Sending, None));
    }

    #[test]
    fn a_failure_is_told_and_another_sender_opened_after_a_while() {
        let (mut source, board, at) = source();
        source.pass(at(0.0), take);
        source.pass(at(0.1), take);
        assert!(board.is_in_spout());
        let taken = SpoutError::Taken { name: "TXT".into() };
        source.pass(at(1.0), |_| Err(taken.clone()));
        let why = Some("another program sends over Spout as \"TXT\"".to_string());
        assert_eq!(state(&board), (OutputState::Unavailable, why));
        source.pass(at(5.9), |_| panic!("it is too early"));
        assert_eq!(source.sender, None);
        assert!(!board.is_in_spout());

        // The next one does not open either, for another reason.
        OPENINGS.set(vec![SpoutError::NoCard]);
        source.pass(at(6.0), |_| panic!("there is none"));
        assert_eq!(state(&board).0, OutputState::Unavailable);
        assert_eq!(source.said, Some((SpoutError::NoCard, at(6.0))));
        source.pass(at(10.9), |_| panic!("it is too early"));

        source.pass(at(11.0), take);
        assert_eq!(source.sender, Some(1), "a new one");
        assert_eq!(state(&board), (OutputState::Sending, None));
        assert_eq!(source.said, None, "the same trouble is news again");
        drop(source);
        assert!(!board.is_in_spout(), "it is gone with the engine");
    }

    /// The first picture is the worst moment: nothing says yet that it sends.
    #[tokio::test]
    async fn who_ends_the_program_waits_for_a_source_that_is_in_the_library() {
        let (mut source, board, _) = source();
        let other = Outgoing::default();
        let (tell, inside) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            source.pass(Instant::now(), |_| {
                tell.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                Ok(FINE)
            });
            source.pass(Instant::now(), |_| panic!("it goes away"));
            assert_eq!(source.sender, None);
            source
        });
        inside.recv().unwrap();
        assert!(board.is_in_spout());
        leave([&board, &other]).await;
        assert!(!board.is_in_spout(), "it did not wait");
        let mut source = thread.join().unwrap();
        assert_eq!(state(&board), (OutputState::Starting, None));

        source.pass(Instant::now() + AWAY, take);
        assert_eq!(source.sender, Some(1), "it comes again");
        // Without a picture it does not go, and nobody waits for it forever.
        let start = Instant::now();
        leave([&other, &board]).await;
        assert!(board.is_in_spout() && start.elapsed() >= LEAVE);
    }
}
