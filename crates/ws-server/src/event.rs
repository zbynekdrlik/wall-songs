//! The nearest event: which songs the band plays, and whether each of them would have a text on
//! the wall. AbleSet says which songs, the song files and Presenter say what there is for them.
//!
//! A song without an animated text is shown from its slides in Presenter. Those are read here
//! ahead, so that its letters are ready before the song starts.

use crate::board::Board;
use crate::config::{Config, PresenterConfig};
use crate::decks::Decks;
use crate::input::Input;
use crate::own::At;
use crate::words;
use futures_util::future::join_all;
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::sleep;
use tracing::{info, warn};
use ws_api::{Event, EventSong, EventState, Readiness};
use ws_rig::ableset::{self, Passage, Told, Words};
use ws_rig::presenter::{Presentation, Reader};

/// How often the slides are looked at: one of them may have been corrected. Each time Presenter
/// gives its list and every song of the event, also while the band plays.
const LOOK: Duration = Duration::from_secs(15);

/// What a song file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum File {
    /// It cannot be used, and why.
    Broken(String),
    /// The texts of its phrases; none when it has only a style.
    Phrases(Vec<String>),
    /// The texts of phrases that the slides of Presenter start.
    Slides(Vec<String>),
}

/// The song files by the number of the song.
pub type Files = BTreeMap<u16, File>;

/// The presentations by the number of the song; `None` when Presenter has none for it. A song
/// that is not here was not asked for yet.
pub type Slides = BTreeMap<u16, Option<Arc<Presentation>>>;

/// What Presenter said when it was asked for the slides of the songs.
#[derive(Debug, Default)]
pub struct Answer {
    /// A song whose slides could not be read is not here.
    pub slides: Slides,
    /// Why some are not here, or all.
    pub trouble: Option<String>,
}

/// What would be on the wall if the band played this song now.
pub fn readiness(number: u16, files: &Files, decks: &Decks, slides: &Slides) -> Readiness {
    let (texts, by_notes) = match files.get(&number) {
        Some(File::Broken(why)) => return Readiness::Broken { why: why.clone() },
        Some(File::Phrases(texts)) => (&texts[..], true),
        Some(File::Slides(texts)) => (&texts[..], false),
        None => (&[][..], true),
    };
    let presentation = slides.get(&number);
    let pages = presentation.into_iter().flatten().flat_map(|p| &p.pages);
    let pages: Vec<&str> = pages.map(|page| page.text.as_str()).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let theirs = different(pages.iter().copied());
    // Without a slide nothing starts what the slides start.
    let started = by_notes || !theirs.is_empty();
    let ours = different(texts.iter().copied().filter(|_| started));
    match (ours.is_empty(), theirs.is_empty()) {
        (true, true) if presentation.is_none() => Readiness::Unknown,
        (true, true) => Readiness::Textless,
        (true, false) => Readiness::Slides,
        // The slides do not need a note, but whoever made the animated text expects to see it. One
        // that the slides start needs the note too: it takes the last slide of the song before away.
        (false, _) if !decks.has(number) => Readiness::Deckless,
        (false, true) => Readiness::Ready { compared: false },
        (false, false) => {
            let (added, missing) = match by_notes {
                true => (without(&ours, &theirs), without(&theirs, &ours)),
                // Here a slide needs a phrase with all of its words.
                false => (alone(&texts, &pages), alone(&pages, &texts)),
            };
            if added.is_empty() && missing.is_empty() {
                Readiness::Ready { compared: true }
            } else {
                Readiness::Differs { added, missing }
            }
        }
    }
}

/// Every different word once, without its case and its punctuation. The phrases are cut in other
/// places than the slides and repeat other parts, so only the words can be compared.
fn different<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut different = Vec::new();
    for word in texts.flat_map(words::of) {
        if !different.contains(&word) {
            different.push(word);
        }
    }
    different
}

/// Those of the first words that are not among the others.
fn without(words: &[String], others: &[String]) -> Vec<String> {
    let missing = words.iter().filter(|word| !others.contains(word));
    missing.cloned().collect()
}

/// The different words of those texts that none of the others has just so.
fn alone(texts: &[&str], others: &[&str]) -> Vec<String> {
    let others: Vec<_> = others.iter().map(|text| words::of(text)).collect();
    let alone = texts
        .iter()
        .filter(|text| !others.contains(&words::of(text)));
    different(alone.copied())
}

/// Everything known about the event. The readiness follows from the rest at every change.
#[derive(Default)]
pub struct Desk {
    told: Event,
    /// `None` until they are read. With the songs that a note can ask for.
    files: Option<(Files, Decks)>,
    slides: Slides,
    /// By the number of the song.
    passages: BTreeMap<u16, Vec<Passage>>,
}

impl Desk {
    /// For the status.
    pub fn told(&self) -> &Event {
        &self.told
    }

    /// There is an AbleSet to ask.
    pub fn asking(&mut self) {
        self.told.state = EventState::Asking;
    }

    pub fn setlist(&mut self, news: Told) {
        match news {
            Told::Event(event) => {
                (self.told.state, self.told.error) = (EventState::Known, None);
                self.told.unknown = event.unknown;
                let passages = event
                    .songs
                    .iter()
                    .map(|song| (song.number, song.passages.clone()));
                self.passages = passages.collect();
                let songs = event.songs.into_iter();
                self.told.songs = songs
                    .map(|song| EventSong {
                        number: song.number,
                        title: song.title,
                        bpm: song.bpm,
                        readiness: Readiness::Unknown,
                    })
                    .collect();
                self.judge();
            }
            Told::Lost(why) => {
                (self.told.state, self.told.error) = (EventState::Lost, Some(why));
            }
            Told::Untrue(why) => self.told.words_error = Some(why.into()),
            Told::Words(_) => self.told.words_error = None,
            // It is for the drawing.
            Told::Place(_) | Told::Away => {}
        }
    }

    pub fn files(&mut self, files: Files, decks: Decks) {
        self.files = Some((files, decks));
        self.judge();
    }

    /// What Presenter does not say now is as it was known last. `true` when there is another
    /// trouble than before, or none any more.
    pub fn slides(&mut self, answer: Answer) -> bool {
        self.slides.extend(answer.slides);
        self.judge();
        let is_new = self.told.slides_error != answer.trouble;
        self.told.slides_error = answer.trouble;
        is_new
    }

    fn judge(&mut self) {
        let Some((files, decks)) = &self.files else {
            return;
        };
        for song in &mut self.told.songs {
            song.readiness = readiness(song.number, files, decks, &self.slides);
        }
    }

    /// The same for a song that need not be in the event.
    pub fn readiness(&self, number: u16) -> Readiness {
        let files = self.files.as_ref();
        files.map_or(Readiness::Unknown, |(files, decks)| {
            readiness(number, files, decks, &self.slides)
        })
    }

    /// The slides of a song of the event, as far as Presenter told them.
    pub fn presentation(&self, number: u16) -> Option<&Presentation> {
        self.slides.get(&number)?.as_deref()
    }

    /// The passages of a song of the event.
    pub fn passages(&self, number: u16) -> Option<&[Passage]> {
        self.passages.get(&number).map(Vec::as_slice)
    }

    /// The numbers of the songs, each once.
    pub fn numbers(&self) -> BTreeSet<u16> {
        self.told.songs.iter().map(|song| song.number).collect()
    }

    /// The presentations that will be shown at the event: those of the songs without an animated
    /// text.
    pub fn ahead(&self) -> Vec<Arc<Presentation>> {
        let Some((files, _)) = &self.files else {
            return Vec::new();
        };
        let numbers = self.numbers().into_iter();
        let shown = numbers.filter(|number| match files.get(number) {
            Some(File::Phrases(texts)) => texts.is_empty(),
            Some(File::Broken(_) | File::Slides(_)) | None => true,
        });
        shown
            .filter_map(|number| self.slides.get(&number)?.clone())
            .collect()
    }
}

/// Follows the event and the slides of its songs until it is dropped. `ahead` gets the
/// presentations to keep ready each time they change, `place` where AbleSet is, and `sung` the words
/// that the band's set has.
pub async fn follow(
    config: &Config,
    board: &Board,
    ahead: impl FnMut(Vec<Arc<Presentation>>),
    place: impl FnMut(Input),
    sung: impl FnMut(&Words),
) -> Infallible {
    if let Some(ableset) = &config.ableset.url {
        follow_both(ableset, &config.presenter, LOOK, board, ahead, place, sung).await
    } else {
        info!("config.toml has no address of AbleSet, nobody looks at the next event");
        std::future::pending().await
    }
}

async fn follow_both(
    ableset: &str,
    presenter: &PresenterConfig,
    every: Duration,
    board: &Board,
    ahead: impl FnMut(Vec<Arc<Presentation>>),
    mut place: impl FnMut(Input),
    mut sung: impl FnMut(&Words),
) -> Infallible {
    board.event(Desk::asking);
    let (changed, event) = watch::channel(());
    let setlist = ableset::follow(ableset, |news| {
        match &news {
            Told::Event(event) => {
                let songs: Vec<u16> = event.songs.iter().map(|song| song.number).collect();
                info!(?songs, unknown = ?event.unknown, "the songs of the next event");
            }
            Told::Lost(why) => warn!(why, "the next event is not known now"),
            Told::Place(now) => {
                board.singing.plays(now.is_some());
                board.place(|at| {
                    at.plays = now.is_some();
                    at.song = now.map(|now| now.song).or(at.song);
                });
                return place(Input::Place(*now));
            }
            Told::Away => {
                board.singing.plays(false);
                board.place(|at| *at = At::default());
                return place(Input::Away);
            }
            Told::Words(words) => {
                sung(words);
                return board.event(|event| event.setlist(news));
            }
            Told::Untrue(why) => {
                warn!(why, "AbleSet has to be started again for the sung words");
                return board.event(|event| event.setlist(news));
            }
        }
        board.event(|event| event.setlist(news));
        changed.send_replace(());
    });
    let slides = follow_slides(presenter, every, board, event, ahead);
    tokio::join!(setlist, slides).0
}

async fn follow_slides(
    presenter: &PresenterConfig,
    every: Duration,
    board: &Board,
    mut event: watch::Receiver<()>,
    mut ahead: impl FnMut(Vec<Arc<Presentation>>),
) -> Infallible {
    let reader = presenter.url.as_ref().map(|url| Reader::new(url));
    let mut before = Vec::new();
    loop {
        event.borrow_and_update();
        let numbers = board.event(|event| event.numbers());
        let answer = match &reader {
            Some(Ok(reader)) => read(reader, &presenter.library, &numbers).await,
            Some(Err(why)) => Answer {
                slides: Slides::new(),
                trouble: Some(why.clone()),
            },
            // Nothing can be shown from a Presenter that nobody follows.
            None => Answer {
                slides: numbers.iter().map(|number| (*number, None)).collect(),
                trouble: Some(
                    "config.toml has no address of Presenter, it is read at the start".into(),
                ),
            },
        };
        let (trouble, now) = board.event(|event| {
            let is_new = event.slides(answer);
            let trouble = is_new.then(|| event.told().slides_error.clone());
            (trouble, event.ahead())
        });
        match trouble {
            Some(Some(why)) => warn!(why, "slides of the next event are not known now"),
            Some(None) => info!("the slides of the next event are known again"),
            None => {}
        }
        if now != before {
            let names: Vec<&str> = now.iter().map(|text| text.name.as_str()).collect();
            info!(?names, "texts of Presenter to prepare for the next event");
            before.clone_from(&now);
            ahead(now);
        }
        tokio::select! {
            () = sleep(every) => {}
            // Another event is looked at at once.
            Ok(()) = event.changed() => {}
        }
    }
}

/// The presentations of these songs in the library of the band. One that cannot be read does not
/// stop the others. An event has a few songs, so they are asked for together: a Presenter that
/// hangs costs the patience for one answer, not for each song.
async fn read(reader: &Reader, library: &str, numbers: &BTreeSet<u16>) -> Answer {
    let mut answer = Answer::default();
    if numbers.is_empty() {
        return answer;
    }
    let list = match reader.list(library).await {
        Ok(list) => list,
        Err(why) => {
            answer.trouble = Some(why);
            return answer;
        }
    };
    let list = &list;
    let asked = numbers.iter().map(|&number| async move {
        // When two have the same number, the first one counts, as when the song is on.
        let listed = list.iter().find(|listed| listed.number() == Some(number));
        let slides = match listed {
            Some(listed) => reader.read(&listed.id).await.map(|p| Some(Arc::new(p))),
            None => Ok(None),
        };
        (number, slides)
    });
    let (mut unread, mut first) = (Vec::new(), None);
    for (number, slides) in join_all(asked).await {
        match slides {
            Ok(slides) => {
                answer.slides.insert(number, slides);
            }
            Err(why) => {
                unread.push(number.to_string());
                first.get_or_insert(why);
            }
        }
    }
    answer.trouble = first.map(|why| format!("song {}: {why}", unread.join(", ")));
    answer
}

#[cfg(test)]
mod tests;
