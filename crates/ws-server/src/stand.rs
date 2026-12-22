//! Everything slow about a song happens here, beside the drawing: reading and preparing the files
//! and opening the graphics card for a song. The drawing thread says which song it wants, goes on
//! drawing, and one of its next pictures finds the finished song.
//!
//! A [`Renderer`] belongs to one song and has a graphics device of its own, which takes a few
//! hundred megabytes of graphics memory. So at most two are open: the one that draws, and either
//! the one before (going back to it is immediate) or the next one while it is being opened.

use crate::board::Board;
use crate::cues::Want;
use crate::library::{Library, Prepared};
use crate::show;
use crate::times::milliseconds;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{error, info};
use ws_engine::Renderer;

/// How often the files are looked at.
const LOOK: Duration = Duration::from_secs(2);

/// A song with a renderer that has drawn its first, slowest picture.
pub struct Open {
    pub song: Arc<Prepared>,
    pub renderer: Renderer,
}

impl Open {
    fn new(song: Arc<Prepared>, [width, height]: [u32; 2]) -> Result<Open, String> {
        let start = Instant::now();
        let mut renderer =
            Renderer::new(&song.content, width, height).map_err(|e| e.to_string())?;
        // The graphics card gets its programs with the first letters.
        renderer
            .still(&show::alone(&song, 1.0))
            .map_err(|e| e.to_string())?;
        info!(
            song = song.title(),
            open_ms = milliseconds(start.elapsed()),
            "song open"
        );
        Ok(Open { song, renderer })
    }
}

/// What the stand says to a wanted song.
pub enum Answer {
    Open(Box<Open>),
    /// The renderer that draws already is the right one.
    Keep,
    /// There is nothing to show, and the reason when something is wrong. If that changes, another
    /// answer comes.
    Without(Option<String>),
}

enum Request {
    Want(Want),
    Back(Box<Open>),
}

/// The drawing thread's side. Nothing here waits, except the end.
pub struct Stand {
    requests: Option<Sender<Request>>,
    answers: Receiver<(Want, Answer)>,
    thread: Option<JoinHandle<()>>,
}

impl Stand {
    /// Opens what is wanted first and waits for it, because there is nothing to draw with before.
    /// The other songs are prepared after that.
    pub fn start(
        mut library: Library,
        want: Want,
        size: [u32; 2],
        board: Arc<Board>,
    ) -> Result<(Stand, Open, Answer), String> {
        let (song, first) = match library.song(want) {
            Ok(Some(song)) => (song, Answer::Keep),
            Ok(None) => (library.nothing()?, Answer::Without(None)),
            Err(why) => (library.nothing()?, Answer::Without(Some(why))),
        };
        let open = Open::new(song, size)?;
        board.songs(library.state());
        let (requests, asked) = channel();
        let (answer, answers) = channel();
        let work = Work {
            library,
            size,
            board,
            answers: answer,
            wanted: want,
            answered: match &first {
                Answer::Without(why) => Answered::Without(why.clone()),
                _ => Answered::With(open.song.clone()),
            },
            held: open.song.clone(),
            spare: None,
        };
        let thread = std::thread::Builder::new()
            .name("stand".into())
            .spawn(move || work.run(&asked))
            .map_err(|e| e.to_string())?;
        let stand = Stand {
            requests: Some(requests),
            answers,
            thread: Some(thread),
        };
        Ok((stand, open, first))
    }

    pub fn want(&self, want: Want) {
        self.request(Request::Want(want));
    }

    /// Returns a renderer that does not draw any more. It is closed over there, not here.
    pub fn give_back(&self, open: Box<Open>) {
        self.request(Request::Back(open));
    }

    fn request(&self, request: Request) {
        let sent = self.requests.as_ref().map(|r| r.send(request));
        if !matches!(sent, Some(Ok(()))) {
            error!("the thread that opens the songs is gone");
        }
    }

    /// The next answer, if there is one already.
    pub fn answer(&self) -> Option<(Want, Answer)> {
        self.answers.try_recv().ok()
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        drop(self.requests.take());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            error!("the thread that opens the songs panicked");
        }
    }
}

/// The last answer to the wanted song.
enum Answered {
    Not,
    With(Arc<Prepared>),
    Without(Option<String>),
}

struct Work {
    library: Library,
    size: [u32; 2],
    board: Arc<Board>,
    answers: Sender<(Want, Answer)>,
    wanted: Want,
    answered: Answered,
    /// The song whose renderer the drawing thread has, or gets with the last answer.
    held: Arc<Prepared>,
    spare: Option<Box<Open>>,
}

impl Work {
    fn run(mut self, requests: &Receiver<Request>) {
        let mut looked = Instant::now();
        loop {
            // Only the last wish counts.
            loop {
                match requests.try_recv() {
                    Ok(request) => self.note(request),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if looked.elapsed() >= LOOK {
                looked = Instant::now();
                if self.library.look() {
                    self.board.songs(self.library.state());
                }
            }
            // The wanted song goes before all the others. When it cannot be opened, it is tried
            // again at the next look.
            if self.serve() && self.library.prepare_next() {
                self.board.songs(self.library.state());
                continue;
            }
            match requests.recv_timeout(LOOK.saturating_sub(looked.elapsed())) {
                Ok(request) => self.note(request),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn note(&mut self, request: Request) {
        match request {
            Request::Want(want) => (self.wanted, self.answered) = (want, Answered::Not),
            Request::Back(open) => self.spare = Some(open),
        }
    }

    /// Answers the wish if there is something new to say; `false` when a song cannot be opened.
    fn serve(&mut self) -> bool {
        let answer = match self.library.song(self.wanted) {
            Ok(Some(song)) => {
                if matches!(&self.answered, Answered::With(known) if Arc::ptr_eq(known, &song)) {
                    return true;
                }
                match self.open(song.clone()) {
                    Ok(answer) => {
                        self.answered = Answered::With(song);
                        answer
                    }
                    Err(e) => {
                        error!(song = song.title(), error = e, "a song cannot be opened");
                        self.say(Answer::Without(Some(format!("{}: {e}", song.title()))));
                        return false;
                    }
                }
            }
            // A song that is on stays on when its file goes away.
            _ if matches!(self.answered, Answered::With(_)) => return true,
            nothing => {
                let why = nothing.err();
                if matches!(&self.answered, Answered::Without(known) if *known == why) {
                    return true;
                }
                self.answered = Answered::Without(why.clone());
                Answer::Without(why)
            }
        };
        self.say(answer);
        self.board.songs(self.library.state());
        true
    }

    fn open(&mut self, song: Arc<Prepared>) -> Result<Answer, String> {
        if Arc::ptr_eq(&self.held, &song) {
            return Ok(Answer::Keep);
        }
        // The other one is closed before the next one is opened.
        let spare = self.spare.take();
        let open = match spare.filter(|spare| Arc::ptr_eq(&spare.song, &song)) {
            Some(spare) => spare,
            None => Box::new(Open::new(song.clone(), self.size)?),
        };
        self.held = song;
        Ok(Answer::Open(open))
    }

    fn say(&self, answer: Answer) {
        // The drawing may have ended just now; the next request tells it.
        let _ = self.answers.send((self.wanted, answer));
    }
}
