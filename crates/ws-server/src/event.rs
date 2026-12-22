//! The nearest event: which songs the band plays, and whether each of them would have a text on
//! the wall. AbleSet says which songs, the song files and Presenter say what there is for them.
//!
//! A song without an animated text is shown from its slides in Presenter. Those are read here
//! ahead, so that its letters are ready before the song starts.

use crate::board::Board;
use crate::config::{Config, PresenterConfig};
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::sleep;
use tracing::{info, warn};
use unicode_normalization::UnicodeNormalization;
use ws_api::{Event, EventSong, EventState, Readiness};
use ws_rig::ableset::{self, Told};
use ws_rig::presenter::{Presentation, Reader};

/// How often the slides are looked at: one of them may have been corrected.
const LOOK: Duration = Duration::from_secs(5);

/// What a song file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum File {
    /// It cannot be used, and why.
    Broken(String),
    /// The texts of its phrases; none when it has only a style.
    Phrases(Vec<String>),
}

/// The song files by the number of the song.
pub type Files = BTreeMap<u16, File>;

/// The presentations by the number of the song; `None` when Presenter has none for it. A song
/// that is not here was not asked for yet.
pub type Slides = BTreeMap<u16, Option<Arc<Presentation>>>;

/// What would be on the wall if the band played this song now.
pub fn readiness(number: u16, files: &Files, slides: &Slides) -> Readiness {
    let ours = match files.get(&number) {
        Some(File::Broken(why)) => return Readiness::Broken { why: why.clone() },
        Some(File::Phrases(texts)) => words(texts.iter().map(String::as_str)),
        None => Vec::new(),
    };
    let presentation = slides.get(&number);
    let pages = presentation.into_iter().flatten().flat_map(|p| &p.pages);
    let theirs = words(pages.map(|page| page.text.as_str()));
    match (ours.is_empty(), theirs.is_empty()) {
        (true, true) if presentation.is_none() => Readiness::Unknown,
        (true, true) => Readiness::Textless,
        (true, false) => Readiness::Slides,
        (false, true) => Readiness::Ready { compared: false },
        (false, false) => {
            let (added, missing) = (without(&ours, &theirs), without(&theirs, &ours));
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
fn words<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut words = Vec::new();
    for text in texts {
        // An accent can be a letter of its own.
        let text = text.nfc().collect::<String>().to_lowercase();
        // "don't" is one word, however its apostrophe is written.
        let text = text.replace(['\'', '’', '‘', '`', '´'], "");
        for word in text.split(|letter: char| !letter.is_alphanumeric()) {
            if !word.is_empty() && words.iter().all(|known| known != word) {
                words.push(word.to_string());
            }
        }
    }
    words
}

/// Those of the first words that are not among the others.
fn without(words: &[String], others: &[String]) -> Vec<String> {
    let missing = words.iter().filter(|word| !others.contains(word));
    missing.cloned().collect()
}

/// Everything known about the event. The readiness follows from the rest at every change.
#[derive(Default)]
pub struct Desk {
    told: Event,
    /// `None` until they are read.
    files: Option<Files>,
    slides: Slides,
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
        }
    }

    pub fn files(&mut self, files: Files) {
        self.files = Some(files);
        self.judge();
    }

    /// The slides of the songs of the event, or why Presenter does not give them now.
    pub fn slides(&mut self, slides: Result<Slides, String>) {
        match slides {
            Ok(slides) => (self.slides, self.told.slides_error) = (slides, None),
            Err(why) => self.told.slides_error = Some(why),
        }
        self.judge();
    }

    fn judge(&mut self) {
        let Some(files) = &self.files else {
            return;
        };
        for song in &mut self.told.songs {
            song.readiness = readiness(song.number, files, &self.slides);
        }
    }

    /// The numbers of the songs, each once.
    pub fn numbers(&self) -> BTreeSet<u16> {
        self.told.songs.iter().map(|song| song.number).collect()
    }

    /// The presentations that will be shown at the event: those of the songs without an animated
    /// text.
    pub fn ahead(&self) -> Vec<Arc<Presentation>> {
        let Some(files) = &self.files else {
            return Vec::new();
        };
        let numbers = self.numbers().into_iter();
        let shown = numbers.filter(|number| match files.get(number) {
            Some(File::Phrases(texts)) => texts.is_empty(),
            Some(File::Broken(_)) | None => true,
        });
        shown
            .filter_map(|number| self.slides.get(&number)?.clone())
            .collect()
    }
}

/// Follows the event and the slides of its songs until it is dropped. `ahead` gets the
/// presentations to keep ready each time they change.
pub async fn follow(
    config: &Config,
    board: &Board,
    ahead: impl FnMut(Vec<Arc<Presentation>>),
) -> Infallible {
    if let Some(ableset) = &config.ableset.url {
        follow_both(ableset, &config.presenter, LOOK, board, ahead).await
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
    let nowhere = || "config.toml has no address of Presenter".to_string();
    let address = presenter.url.as_ref().ok_or_else(nowhere);
    let reader = address.and_then(|url| Reader::new(url));
    let (mut before, mut trouble) = (Vec::new(), None);
    loop {
        event.borrow_and_update();
        let numbers = board.event(|event| event.numbers());
        let slides = match &reader {
            Ok(reader) => read(reader, &presenter.library, &numbers).await,
            Err(why) => Err(why.clone()),
        };
        let why = slides.as_ref().err().cloned();
        if trouble != why {
            match &why {
                Some(why) => warn!(why, "the slides of the next event are not known now"),
                None => info!("the slides of the next event are known again"),
            }
            trouble = why;
        }
        let now = board.event(|event| {
            event.slides(slides);
            event.ahead()
        });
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

/// The presentations of these songs in the library of the band.
async fn read(reader: &Reader, library: &str, numbers: &BTreeSet<u16>) -> Result<Slides, String> {
    if numbers.is_empty() {
        return Ok(Slides::new());
    }
    let list = reader.list(library).await?;
    let mut slides = Slides::new();
    for number in numbers {
        // When two have the same number, the first one counts, as when the song is on.
        let listed = list.iter().find(|listed| listed.number() == Some(*number));
        let presentation = match listed {
            Some(listed) => Some(Arc::new(reader.read(&listed.id).await?)),
            None => None,
        };
        slides.insert(*number, presentation);
    }
    Ok(slides)
}

#[cfg(test)]
mod tests;
