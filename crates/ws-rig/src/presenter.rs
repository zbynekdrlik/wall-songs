//! Presenter: which slide is on, and all slides of its presentation.
//!
//! Its socket `/live/ws` tells every change of the slide, and sends something every 1.5 seconds
//! even when nothing happens. A client that sends nothing there is no display of Presenter and
//! changes nothing in it. The socket repeats nothing, so what is on is asked for after every
//! connect.
//!
//! A slide is told at once with its own text; the rest of its presentation is fetched beside
//! that. So the first slide of a song does not wait for an answer, and a slide that was edited
//! a moment ago comes with its new text.
//!
//! [`Reader`] reads presentations that are not on, to prepare them ahead.

use futures_util::StreamExt;
use futures_util::future::OptionFuture;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout, timeout_at};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tracing::warn;

/// What is on in Presenter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Slide {
    /// The id of the presentation; `None` when none is chosen.
    pub presentation: Option<String>,
    /// The library it is in, and the number at the beginning of its name. The same number can be
    /// in more than one library.
    pub library: Option<String>,
    pub number: Option<u16>,
    /// The id of the slide; `None` when no slide is on.
    pub id: Option<String>,
    /// Lines without spaces around them and without empty ones. Empty when nothing is to be read.
    pub text: String,
}

/// A slide in the list of its presentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Presentation {
    pub id: String,
    pub name: String,
    pub library: Option<String>,
    pub number: Option<u16>,
    /// In their order. As long as the others are not known yet, only the one that is on and the
    /// next one.
    pub pages: Vec<Page>,
}

/// What is new.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Connected,
    /// Not connected, and why. It is tried again.
    Lost(String),
    /// The presentation of the slide that comes next, or more of it, or a new version.
    Presentation(Arc<Presentation>),
    /// Another slide, and when it arrived.
    Slide(Instant, Slide),
}

/// How long to wait for what.
#[derive(Debug, Clone, Copy)]
struct Patience {
    /// For an answer.
    answer: Duration,
    /// Without any message; then the connection is dead.
    silence: Duration,
    /// Before the first new attempt; it doubles up to `last_pause`.
    first_pause: Duration,
    last_pause: Duration,
}

const PATIENCE: Patience = Patience {
    answer: Duration::from_secs(5),
    silence: Duration::from_secs(5),
    first_pause: Duration::from_secs(1),
    last_pause: Duration::from_secs(10),
};

/// Follows Presenter at `address` (`http://name` or `http://name:port`) until it is dropped.
pub async fn follow(address: &str, told: impl FnMut(Told)) -> Infallible {
    follow_with(address, PATIENCE, told).await
}

async fn follow_with(address: &str, patience: Patience, mut told: impl FnMut(Told)) -> Infallible {
    let mut known = Known::default();
    let mut pause = patience.first_pause;
    let mut last = None;
    loop {
        let session = Session {
            address: address.trim_end_matches('/'),
            patience,
            known: &mut known,
        };
        let mut connected = false;
        let Err(why) = session
            .run(&mut |news| {
                connected |= news == Told::Connected;
                told(news);
            })
            .await;
        if connected {
            pause = patience.first_pause;
            last = None;
        }
        // The same reason at every attempt is told once.
        if last.as_ref() != Some(&why) {
            last = Some(why.clone());
            told(Told::Lost(why));
        }
        sleep(pause).await;
        pause = (pause * 2).min(patience.last_pause);
    }
}

/// Reads what is not on.
#[derive(Debug, Clone)]
pub struct Reader {
    client: reqwest::Client,
    address: String,
}

/// A presentation in the list of its library.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Listed {
    pub id: String,
    pub name: String,
}

impl Listed {
    /// The number of the song: Presenter takes three digits and a space for one.
    pub fn number(&self) -> Option<u16> {
        let (number, _) = self.name.trim_start().split_once(char::is_whitespace)?;
        let is_number = number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit());
        number.parse().ok().filter(|_| is_number)
    }
}

impl Reader {
    /// `address` is `http://name` or `http://name:port`.
    pub fn new(address: &str) -> Result<Reader, String> {
        Reader::with(address, PATIENCE.answer)
    }

    fn with(address: &str, answer: Duration) -> Result<Reader, String> {
        let client = reqwest::Client::builder().no_proxy().timeout(answer);
        Ok(Reader {
            client: client.build().map_err(|e| reason(&e))?,
            address: address.trim_end_matches('/').into(),
        })
    }

    /// The presentations of a library in their order.
    pub async fn list(&self, library: &str) -> Result<Vec<Listed>, String> {
        let libraries: Vec<Shelf> = self.get("/libraries/summary").await?;
        let found = libraries.into_iter().find(|shelf| shelf.name == library);
        found
            .map(|shelf| shelf.presentations)
            .ok_or_else(|| format!("there is no library {library:?}"))
    }

    pub async fn read(&self, id: &str) -> Result<Presentation, String> {
        let answer: Answer = self.get(&format!("/presentations/{id}")).await?;
        let Whole { id, name, slides } = answer.presentation;
        let listed = Listed { id, name };
        Ok(Presentation {
            number: listed.number(),
            id: listed.id,
            name: listed.name,
            library: answer.library_name,
            pages: slides
                .into_iter()
                .map(|slide| Page {
                    id: slide.id,
                    text: tidy(&slide.content.main.value),
                })
                .collect(),
        })
    }

    /// The song with this number in a library. When there are two, the first one counts.
    pub async fn song(&self, library: &str, number: u16) -> Result<Presentation, String> {
        let songs = self.list(library).await?;
        let mut found = songs.iter().filter(|song| song.number() == Some(number));
        let song = found
            .next()
            .ok_or_else(|| format!("there is no song {number:03} in the library {library:?}"))?;
        if let Some(other) = found.next() {
            warn!(number, song.name, other.name, "two songs have this number");
        }
        self.read(&song.id).await
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let url = format!("{}{path}", self.address);
        let answer = self.client.get(url).send().await;
        let answer = answer.and_then(reqwest::Response::error_for_status);
        let answer = answer.map_err(|e| reason(&e))?;
        answer.json().await.map_err(|e| reason(&e))
    }
}

type Fetch = Pin<Box<dyn Future<Output = (String, Result<Presentation, String>)> + Send>>;

/// One connection.
struct Session<'a> {
    address: &'a str,
    patience: Patience,
    known: &'a mut Known,
}

impl Session<'_> {
    async fn run(self, told: &mut impl FnMut(Told)) -> Result<Infallible, String> {
        let reader = Reader::with(self.address, self.patience.answer)?;
        let host = self.address.strip_prefix("http://");
        let host = host.ok_or("the address does not begin with http://")?;
        // The socket first: what changes after the question below is then in the socket.
        let socket = connect_async(format!("ws://{host}/live/ws?surface=wall-songs"));
        let (mut socket, _) = timeout(self.patience.answer, socket)
            .await
            .map_err(|_| "no answer".to_string())?
            .map_err(|e| e.to_string())?;
        let snapshot = reader.get("/stage/snapshot").await?;
        told(Told::Connected);

        // It can have been edited while there was no connection.
        self.known.whole = false;
        let ask = |id: String| -> Fetch {
            let reader = reader.clone();
            Box::pin(async move {
                let answer = reader.read(&id).await;
                (id, answer)
            })
        };
        let (news, missing) = self.known.take(snapshot, Instant::now());
        news.into_iter().for_each(&mut *told);
        let mut fetch = missing.map(ask);
        let mut heard = tokio::time::Instant::now();
        loop {
            let (news, missing) = tokio::select! {
                message = timeout_at(heard + self.patience.silence, socket.next()) => {
                    let message = message.map_err(|_| "it went silent")?;
                    let message = message.ok_or("it closed the connection")?;
                    heard = tokio::time::Instant::now();
                    let Message::Text(text) = message.map_err(|e| e.to_string())? else {
                        continue;
                    };
                    match serde_json::from_str(&text) {
                        Ok(Event::Stage { snapshot }) => self.known.take(*snapshot, Instant::now()),
                        Ok(Event::Other) => continue,
                        Err(e) => return Err(format!("a message cannot be read: {e}")),
                    }
                }
                Some((id, answer)) = OptionFuture::from(fetch.as_mut()) => {
                    fetch = None;
                    match answer {
                        Ok(all) => (Vec::from_iter(self.known.fetched(&id, all.pages)), None),
                        Err(why) => {
                            // They are asked for again with the next slide.
                            warn!(why, "Presenter does not give the other slides");
                            continue;
                        }
                    }
                }
            };
            news.into_iter().for_each(&mut *told);
            if let Some(id) = missing {
                fetch = Some(ask(id));
            }
        }
    }
}

/// With what is behind it: the first level says only that a request failed.
fn reason(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text = format!("{text}: {error}");
        source = error.source();
    }
    text
}

/// A message of the socket.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Stage {
        snapshot: Box<Snapshot>,
    },
    #[serde(other)]
    Other,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    layout: Layout,
    presentation_id: Option<String>,
    presentation_name: Option<String>,
    library_name: Option<String>,
    song_number: Option<String>,
    current_slide_id: Option<String>,
    current: Option<Content>,
    next_slide_id: Option<String>,
    next: Option<Content>,
}

#[derive(Clone, Deserialize)]
struct Layout {
    code: String,
}

#[derive(Clone, Deserialize)]
struct Content {
    main: String,
}

/// A library in the list of all.
#[derive(Deserialize)]
struct Shelf {
    name: String,
    presentations: Vec<Listed>,
}

/// The answer with a presentation.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    library_name: Option<String>,
    presentation: Whole,
}

#[derive(Deserialize)]
struct Whole {
    id: String,
    name: String,
    slides: Vec<WholeSlide>,
}

#[derive(Deserialize)]
struct WholeSlide {
    id: String,
    content: WholeContent,
}

#[derive(Deserialize)]
struct WholeContent {
    main: WholeText,
}

#[derive(Deserialize)]
struct WholeText {
    value: String,
}

impl Snapshot {
    /// These layouts show the texts of another program, not a presentation.
    fn is_foreign(&self) -> bool {
        ["api", "api-ambient"].contains(&self.layout.code.as_str())
    }

    fn slide(&self) -> Slide {
        let main = self.current.as_ref().map(|current| tidy(&current.main));
        let number = self.song_number.as_ref();
        Slide {
            presentation: self.presentation_id.clone(),
            library: self.library_name.clone(),
            number: number.and_then(|number| number.parse().ok()),
            id: self.current.as_ref().and(self.current_slide_id.clone()),
            text: main.unwrap_or_default(),
        }
    }

    /// The slides it brings itself.
    fn pages(&self) -> Vec<Page> {
        let current = self.current_slide_id.as_ref().zip(self.current.as_ref());
        let next = self.next_slide_id.as_ref().zip(self.next.as_ref());
        let pages = current.into_iter().chain(next);
        pages
            .map(|(id, content)| Page {
                id: id.clone(),
                text: tidy(&content.main),
            })
            .collect()
    }
}

/// The lines of a text without spaces around them and without empty ones.
fn tidy(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

/// What was told so far.
#[derive(Default)]
struct Known {
    presentation: Option<Presentation>,
    /// All of its slides were fetched and nothing contradicted them since.
    whole: bool,
    /// The slides the last snapshot brought: they are the newest.
    fresh: Vec<Page>,
    slide: Option<Slide>,
}

impl Known {
    /// Returns what is new and the presentation to fetch, if there is one.
    fn take(&mut self, snapshot: Snapshot, at: Instant) -> (Vec<Told>, Option<String>) {
        if snapshot.is_foreign() {
            return (Vec::new(), None);
        }
        let slide = snapshot.slide();
        let mut news = Vec::new();
        let mut missing = None;
        if let Some(id) = &slide.presentation {
            let same = self.presentation.take_if(|known| known.id == *id);
            self.whole &= same.is_some();
            let mut presentation = same.clone().unwrap_or_default();
            presentation.id.clone_from(id);
            presentation.name = snapshot.presentation_name.clone().unwrap_or_default();
            presentation.library.clone_from(&slide.library);
            presentation.number = slide.number;
            self.fresh = snapshot.pages();
            put(&mut presentation.pages, &self.fresh);
            if same.as_ref() != Some(&presentation) {
                self.whole = false;
                news.push(Told::Presentation(Arc::new(presentation.clone())));
            }
            self.presentation = Some(presentation);
            missing = (!self.whole).then(|| id.clone());
        }
        if self.slide.as_ref() != Some(&slide) {
            self.slide = Some(slide.clone());
            news.push(Told::Slide(at, slide));
        }
        (news, missing)
    }

    /// Takes over all slides of a presentation, if it is still the one that is on.
    fn fetched(&mut self, id: &str, mut pages: Vec<Page>) -> Option<Told> {
        let presentation = self.presentation.as_mut().filter(|known| known.id == id)?;
        self.whole = true;
        put(&mut pages, &self.fresh);
        if presentation.pages == pages {
            return None;
        }
        presentation.pages = pages;
        Some(Told::Presentation(Arc::new(presentation.clone())))
    }
}

/// Brings the pages up to date; one that is not among them yet goes to the end.
fn put(pages: &mut Vec<Page>, fresh: &[Page]) {
    for new in fresh {
        match pages.iter_mut().find(|page| page.id == new.id) {
            Some(page) => page.text.clone_from(&new.text),
            None => pages.push(new.clone()),
        }
    }
}

#[cfg(test)]
mod tests;
