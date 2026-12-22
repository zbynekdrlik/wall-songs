//! Everything slow about the songs happens here, beside the drawing: reading and preparing the
//! files and putting their letters on the graphics card. Every song goes to the drawing thread as
//! soon as it is ready and stays there, so a change of the song waits for nobody.

use crate::board::Board;
use crate::cues::Want;
use crate::library::{Index, Key, Library, Prepared};
use crate::show;
use crate::texts::Texts;
use crate::times::milliseconds;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tracing::{error, info};
use ws_engine::{Letters, Loader, Renderer};

/// How often the files are looked at.
const LOOK: Duration = Duration::from_secs(2);

/// A song whose letters are on the graphics card.
pub struct Loaded {
    pub song: Arc<Prepared>,
    pub letters: Letters,
}

/// What the drawing thread gets to know.
pub enum News {
    /// Which file is which song now.
    Index(Index),
    /// The song of a file, new or in a newer version.
    Song(Key, Loaded),
    /// Why the wanted song cannot be shown; `None` when nothing is wrong.
    Why(Want, Option<String>),
}

/// What the drawing thread asks for.
pub enum Request {
    /// This song goes before the others, if it is not loaded yet.
    Want(Want),
    /// The presentations to keep ready.
    Keep(Texts),
    /// Letters nobody draws any more. They are let go of here, not on the drawing thread.
    Drop(Loaded),
}

/// What the drawing starts with.
pub struct First {
    pub renderer: Renderer,
    pub song: Arc<Prepared>,
    /// The file of the song; `None` when there was none to show and the song is an empty one.
    pub file: Option<Key>,
    pub index: Index,
}

/// The drawing thread's side. Nothing here waits, except the end.
pub struct Stand {
    requests: Option<Sender<Request>>,
    news: Receiver<News>,
    thread: Option<JoinHandle<()>>,
}

impl Stand {
    /// Prepares the song that is wanted first and opens the graphics card with it; there is
    /// nothing to draw with before that. The other songs follow beside the drawing.
    pub fn start(
        mut library: Library,
        want: Want,
        [width, height]: [u32; 2],
        board: Arc<Board>,
    ) -> Result<(Stand, First), String> {
        let start = Instant::now();
        let index = library.index();
        let file = index.key(&want).cloned();
        let ready = file.and_then(|file| Some((library.prepared(&file)?, Some(file))));
        let (song, file) = match ready {
            Some(ready) => ready,
            None => (library.nothing()?, None),
        };
        let mut renderer =
            Renderer::new(&song.content, width, height).map_err(|e| e.to_string())?;
        // The graphics card gets its programs with the first letters, which takes a while.
        renderer
            .still(&show::alone(&song, 1.0, None))
            .map_err(|e| e.to_string())?;
        info!(
            song = song.title(),
            after_ms = milliseconds(start.elapsed()),
            "graphics card open"
        );
        if let Some(file) = &file {
            library.loaded(file, &song, None);
        }
        tell(&board, &library);

        let (requests, asked) = channel();
        let (tell, news) = channel();
        let work = Work {
            library,
            loader: renderer.loader(),
            board,
            news: tell,
            wanted: want,
            index: Some(index.clone()),
            why: None,
        };
        let thread = std::thread::Builder::new()
            .name("stand".into())
            .spawn(move || work.run(&asked))
            .map_err(|e| e.to_string())?;
        let stand = Stand {
            requests: Some(requests),
            news,
            thread: Some(thread),
        };
        let first = First {
            renderer,
            song,
            file,
            index,
        };
        Ok((stand, first))
    }

    pub fn request(&self, request: Request) {
        let requests = self.requests.as_ref();
        if requests.is_none_or(|requests| requests.send(request).is_err()) {
            error!("the thread that loads the songs is gone");
        }
    }

    /// The next news, if there are some already.
    pub fn news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }
}

/// Writes on the board what became of the files.
fn tell(board: &Board, library: &Library) {
    board.songs(library.state());
    board.event(|event| event.files(library.files(), library.decks().clone()));
}

impl Drop for Stand {
    fn drop(&mut self) {
        drop(self.requests.take());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            error!("the thread that loads the songs panicked");
        }
    }
}

struct Work {
    library: Library,
    loader: Loader,
    board: Arc<Board>,
    news: Sender<News>,
    wanted: Want,
    /// What was told last.
    index: Option<Index>,
    why: Option<(Want, Option<String>)>,
}

impl Work {
    fn run(mut self, requests: &Receiver<Request>) {
        let mut looked = Instant::now();
        loop {
            self.tell();
            // One song at a time, so that a wish is heard between two of them.
            let wait = if self.load_one() {
                Duration::ZERO
            } else {
                LOOK.saturating_sub(looked.elapsed())
            };
            match requests.recv_timeout(wait) {
                Ok(request) => {
                    // Only the last wish counts.
                    for request in std::iter::once(request).chain(requests.try_iter()) {
                        match request {
                            Request::Want(want) => {
                                self.wanted = want;
                                // The drawing knows no reason for a new wish, also when it is
                                // the same as the last one seen here.
                                self.why = None;
                            }
                            Request::Keep(texts) => {
                                if self.library.set_texts(&texts) {
                                    tell(&self.board, &self.library);
                                }
                            }
                            Request::Drop(loaded) => drop(loaded),
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if looked.elapsed() >= LOOK {
                looked = Instant::now();
                if self.library.look() {
                    tell(&self.board, &self.library);
                }
            }
        }
    }

    /// Tells which file is which song and why the wanted one is not there, when that is new.
    fn tell(&mut self) {
        let index = self.library.index();
        if self.index.as_ref() != Some(&index) {
            self.index = Some(index.clone());
            self.say(News::Index(index));
        }
        let why = (self.wanted.clone(), self.library.why(&self.wanted));
        if self.why.as_ref() != Some(&why) {
            self.why = Some(why.clone());
            self.say(News::Why(why.0, why.1));
        }
    }

    /// Prepares and loads the wanted song or, when it is there, the next one. `false` when there
    /// is nothing left to do.
    fn load_one(&mut self) -> bool {
        let wanted = self.library.key(&self.wanted);
        let wanted = wanted.filter(|file| self.library.is_waiting(file));
        let Some(file) = wanted.or_else(|| self.library.next()) else {
            return false;
        };
        if let Some(song) = self.library.prepared(&file) {
            let start = Instant::now();
            match self.loader.load(&song.content) {
                Ok(letters) => {
                    info!(
                        song = song.title(),
                        load_ms = milliseconds(start.elapsed()),
                        "song loaded"
                    );
                    self.library.loaded(&file, &song, None);
                    self.say(News::Song(file, Loaded { song, letters }));
                }
                Err(e) => {
                    let e = e.to_string();
                    error!(song = song.title(), error = e, "a song cannot be loaded");
                    self.library.loaded(&file, &song, Some(e));
                }
            }
        }
        tell(&self.board, &self.library);
        true
    }

    fn say(&self, news: News) {
        // The drawing may have ended just now; the next request tells it.
        let _ = self.news.send(news);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::library::tests::Root;

    /// The next reason that is told.
    fn why(stand: &Stand) -> (Want, Option<String>) {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            match stand.news() {
                Some(News::Why(want, why)) => return (want, why),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
            assert!(Instant::now() < end, "nothing is told");
        }
    }

    #[test]
    fn its_thread_has_ended_when_it_is_gone() {
        let root = Root::with_songs("stand");
        let library = root.open(&Config::default());
        let board = Arc::new(Board::default());
        let size = [64, 36];
        let (stand, _first) = Stand::start(library, Want::Alone, size, board.clone()).unwrap();
        // It still has two songs to load.
        assert_eq!(Arc::strong_count(&board), 2);
        drop(stand);
        assert_eq!(Arc::strong_count(&board), 1);
    }

    #[test]
    fn the_reason_is_told_again_when_the_same_song_is_wanted_again() {
        let library = Library::open("/nowhere".as_ref(), &Config::default()).unwrap();
        let board = Arc::new(Board::default());
        let want = Want::Deck(8);
        let (stand, first) = Stand::start(library, want.clone(), [64, 36], board).unwrap();
        assert_eq!(first.file, None);
        let told = why(&stand);
        assert_eq!(told.0, want);
        assert!(told.1.is_some());
        // The drawing forgets the reason with every wish. When the stand is busy it sees only the
        // last one, which is the same as before.
        stand.request(Request::Want(want));
        assert_eq!(why(&stand), told);
    }
}
