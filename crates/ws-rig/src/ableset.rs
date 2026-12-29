//! AbleSet: which songs the nearest event has, in their order, and where in a song it is while it
//! plays.
//!
//! Its setlist has no date and no list of an event. The event is what the operator left in the
//! block at the top: from [`BEGIN`] to [`END`], without the entries he switched off. Those stay
//! in the list, and AbleSet's own page does not show them, so only their flag tells.
//!
//! The setlist is one answer of more than a megabyte. It is asked for with the mark of the last
//! one, so it comes only when something changed. The words that are sung are asked for in the same
//! way, right after it: their places count from where the songs begin.

mod place;
mod words;

pub use place::Place;
pub use words::{Word, Words};

use crate::http::{client, reason};
use place::{Starts, Transport, is_news};
use reqwest::header::{ETAG, HeaderValue, IF_NONE_MATCH};
use reqwest::{Client, Response, StatusCode};
use serde::Deserialize;
use std::convert::Infallible;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::time::sleep;
use tracing::warn;
use words::{Clips, TRACK, Track};

/// The entry before the first song of the event.
const BEGIN: &str = "MODE GO LIVE 1 !!!";
/// The entry after the last one.
const END: &str = "MODE REC STOP";

/// The songs of the nearest event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    /// In the order of the setlist; a song that is played twice is there twice.
    pub songs: Vec<Song>,
    /// Names in the block that have no number, so nobody can say which song they are.
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// The number the song has everywhere (Presenter, Ableton, its file here).
    pub number: u16,
    pub title: String,
    /// The tempo, as it stands in the name.
    pub bpm: Option<f64>,
    /// In their order.
    pub passages: Vec<Passage>,
}

/// A part of a song: a verse, a chorus. It goes up to the next one.
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub name: String,
    /// Where it begins, in beats since the start of the song.
    pub beat: f64,
    /// Where it ends: at the next one, the last one with the song. `None` when AbleSet does not
    /// say it.
    pub to: Option<f64>,
}

/// What is new.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Event(Event),
    /// Nobody knows what the event is now, and why. It is asked for again.
    Lost(String),
    /// It is here now and goes on with this tempo until the next news. `None` when nothing plays.
    Place(Option<Place>),
    /// It has not answered for a while, so nobody knows whether it plays.
    Away,
    /// The sung words that the band's set has now.
    Words(Words),
    /// The words that AbleSet gives cannot be true, for longer than a change of the set takes it.
    /// Those told before still count. It ends with the next [`Told::Words`].
    Untrue(&'static str),
}

#[derive(Debug, Clone, Copy)]
struct Patience {
    /// For a whole answer: on a bad network the setlist takes 2.5 seconds.
    answer: Duration,
    /// Between two questions for the setlist.
    pause: Duration,
    /// For the place, which is a short answer and is worth nothing later.
    place: Duration,
    /// Between two questions for the place.
    look: Duration,
    /// So long without an answer the place goes on as it was: Ableton keeps its tempo. Then nobody
    /// knows it any more. AbleSet was silent for 8 seconds in the middle of a song.
    silence: Duration,
    /// So long AbleSet may take until its words are true again after a change of the set.
    change: Duration,
}

const PATIENCE: Patience = Patience {
    answer: Duration::from_secs(15),
    pause: Duration::from_secs(5),
    place: Duration::from_secs(1),
    look: Duration::from_millis(250),
    silence: Duration::from_secs(20),
    change: Duration::from_secs(120),
};

/// Follows AbleSet at `address` (`http://name` or `http://name:port`) until it is dropped.
pub async fn follow(address: &str, told: impl FnMut(Told)) -> Infallible {
    follow_with(address, PATIENCE, told).await
}

async fn follow_with(address: &str, patience: Patience, told: impl FnMut(Told)) -> Infallible {
    let address = address.trim_end_matches('/');
    let (told, starts) = (Mutex::new(told), Mutex::new(None));
    let tell = |news| told.lock().unwrap_or_else(PoisonError::into_inner)(news);
    let mut setlist = Source {
        url: format!("{address}/api/setlist"),
        client: client(patience.answer),
        last: None,
        starts: &starts,
    };
    let mut sung = Singing {
        url: format!("{address}/api/lyrics"),
        client: client(patience.answer),
        patience: patience.change,
        last: None,
        told: None,
        trouble: None,
        untrue: None,
        starts: &starts,
    };
    let mut playing = Playing {
        url: format!("{address}/api/global/status"),
        client: client(patience.place),
        patience: patience.silence,
        answered: Instant::now(),
        told: None,
        starts: &starts,
    };
    let event = async {
        let mut before = None;
        loop {
            let news = match setlist.event().await {
                Ok(event) => Told::Event(event),
                Err(why) => Told::Lost(why),
            };
            if before.as_ref() != Some(&news) {
                tell(news.clone());
                before = Some(news);
            }
            if let Some(news) = sung.news().await {
                tell(news);
            }
            sleep(patience.pause).await;
        }
    };
    // On its own: the setlist can take seconds, and a song jumps whenever the band wants.
    let place = async {
        loop {
            if let Some(news) = playing.news().await {
                tell(news);
            }
            sleep(patience.look).await;
        }
    };
    tokio::join!(event, place).0
}

/// Where the songs begin, once the setlist was read.
type Known = Mutex<Option<Starts>>;

/// The place, as it was told last.
struct Playing<'a> {
    url: String,
    client: Result<Client, String>,
    patience: Duration,
    /// The last answer from which one can tell.
    answered: Instant,
    told: Option<(Told, Instant)>,
    starts: &'a Known,
}

impl Playing<'_> {
    /// The place when it is not where it has to be by now.
    async fn news(&mut self) -> Option<Told> {
        let asked = Instant::now();
        let answer = self.place().await;
        let now = Instant::now();
        let (news, trouble) = match answer {
            // It was there in the middle between the question and the answer.
            Ok(place) => {
                self.answered = now;
                let since = (now - asked).as_secs_f64() / 2.0;
                (Told::Place(place.map(|place| place.after(since))), None)
            }
            Err(_) if (..self.patience).contains(&(now - self.answered)) => return None,
            Err(why) => (Told::Away, Some(why)),
        };
        let is_known = match (&self.told, &news) {
            (Some((Told::Place(told), at)), Told::Place(place)) => {
                let told = told.map(|told| (told, (now - *at).as_secs_f64()));
                !is_news(told, *place)
            }
            (Some((Told::Away, _)), Told::Away) => true,
            _ => false,
        };
        if is_known {
            return None;
        }
        if let Some(why) = trouble {
            warn!(why, "nobody knows where in the song AbleSet is");
        }
        self.told = Some((news.clone(), now));
        Some(news)
    }

    async fn place(&self) -> Result<Option<Place>, String> {
        let transport = self.transport().await?;
        let starts = self.starts.lock().unwrap_or_else(PoisonError::into_inner);
        let starts = starts.as_ref().ok_or("the setlist was not read yet")?;
        Ok(starts.place(&transport))
    }

    async fn transport(&self) -> Result<Transport, String> {
        let answer = self.client.clone()?.get(&self.url).send().await;
        let answer = answer.and_then(Response::error_for_status);
        let answer = answer.map_err(|e| reason(&e))?;
        answer.json().await.map_err(|e| reason(&e))
    }
}

struct Source<'a> {
    url: String,
    client: Result<Client, String>,
    /// The mark of the last setlist, and what it said.
    last: Option<(HeaderValue, Result<Event, String>)>,
    starts: &'a Known,
}

impl Source<'_> {
    async fn event(&mut self) -> Result<Event, String> {
        let mut request = self.client.clone()?.get(&self.url);
        if let Some((mark, _)) = &self.last {
            request = request.header(IF_NONE_MATCH, mark);
        }
        let answer = request.send().await.and_then(Response::error_for_status);
        let answer = answer.map_err(|e| reason(&e))?;
        if answer.status() == StatusCode::NOT_MODIFIED
            && let Some((_, event)) = &self.last
        {
            return event.clone();
        }
        let mark = answer.headers().get(ETAG).cloned();
        let setlist: Setlist = answer.json().await.map_err(|e| reason(&e))?;
        *self.starts.lock().unwrap_or_else(PoisonError::into_inner) = Some(setlist.starts());
        let event = setlist.event();
        self.last = mark.map(|mark| (mark, event.clone()));
        event
    }
}

/// The words that are sung.
struct Singing<'a> {
    url: String,
    client: Result<Client, String>,
    /// The mark of the last clips, and the clips.
    last: Option<(HeaderValue, Clips)>,
    told: Option<Words>,
    /// Why the last answer did not count.
    trouble: Option<String>,
    patience: Duration,
    /// Since when no answer can be true, and whether that was told.
    untrue: Option<(Instant, bool)>,
    starts: &'a Known,
}

impl Singing<'_> {
    /// The words, when they are others than before. What cannot be true or does not come changes
    /// nothing, but what stays untrue is told.
    async fn news(&mut self) -> Option<Told> {
        let words = match self.words().await {
            Ok(Ok(words)) => words,
            Ok(Err(why)) => {
                self.warn(why);
                let (since, told) = self.untrue.get_or_insert((Instant::now(), false));
                let is_news = !*told && since.elapsed() >= self.patience;
                if is_news {
                    *told = true;
                    return Some(Told::Untrue(why));
                }
                return None;
            }
            Err(why) => {
                self.warn(&why);
                return None;
            }
        };
        self.trouble = None;
        let was_untrue = self.untrue.take().is_some_and(|(_, told)| told);
        let is_news = was_untrue || self.told.as_ref() != Some(&words);
        is_news.then(|| Told::Words(self.told.insert(words).clone()))
    }

    fn warn(&mut self, why: &str) {
        if self.trouble.as_deref() != Some(why) {
            warn!(why, "the words of the set are not taken now");
            self.trouble = Some(why.into());
        }
    }

    /// Or why there is no answer; the inner reason is that of an answer that cannot be true.
    async fn words(&mut self) -> Result<Result<Words, &'static str>, String> {
        let clips = self.clips().await?;
        let starts = self.starts.lock().unwrap_or_else(PoisonError::into_inner);
        let starts = starts.as_ref().ok_or("the setlist was not read yet")?;
        Ok(clips.words(starts))
    }

    async fn clips(&mut self) -> Result<Clips, String> {
        let client = self.client.clone()?;
        let tracks = client.get(&self.url).send().await;
        let tracks = tracks.and_then(Response::error_for_status);
        let tracks = tracks.map_err(|e| reason(&e))?.json().await;
        let tracks: Vec<Track> = tracks.map_err(|e| reason(&e))?;
        // The band has no such track.
        let Some(track) = tracks.into_iter().find(|track| track.name.trim() == TRACK) else {
            return Ok(Clips::default());
        };
        let mut request = client.get(format!("{}/{}", self.url, track.slug));
        if let Some((mark, _)) = &self.last {
            request = request.header(IF_NONE_MATCH, mark);
        }
        let answer = request.send().await.and_then(Response::error_for_status);
        let answer = answer.map_err(|e| reason(&e))?;
        if answer.status() == StatusCode::NOT_MODIFIED
            && let Some((_, clips)) = &self.last
        {
            return Ok(clips.clone());
        }
        let mark = answer.headers().get(ETAG).cloned();
        let clips: Clips = answer.json().await.map_err(|e| reason(&e))?;
        self.last = mark.map(|mark| (mark, clips.clone()));
        Ok(clips)
    }
}

/// The answer. What is not written here is not needed; what is written has to be there: without
/// the flag every song of the band would be in the event.
#[derive(Deserialize)]
struct Setlist {
    songs: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    meta: Name,
    internal_meta: Flags,
    /// Where it begins, in beats from the start of everything. The event is known without it.
    time: Option<f64>,
    end_time: Option<f64>,
    #[serde(default)]
    children: Vec<Child>,
}

#[derive(Deserialize)]
struct Child {
    meta: ChildName,
    time: f64,
}

#[derive(Deserialize)]
struct ChildName {
    name: String,
}

#[derive(Deserialize)]
struct Name {
    /// `143 Title {A 127 4/4}`
    raw: String,
    /// `143 Title`; empty for a mark that only stops the playback.
    name: String,
}

#[derive(Deserialize)]
struct Flags {
    skipped: bool,
}

impl Entry {
    fn passages(&self) -> Vec<Passage> {
        let start = self.time.into_iter();
        let ends = self.children.iter().skip(1).map(|next| Some(next.time));
        let its = self.children.iter().zip(ends.chain([self.end_time]));
        let passages = start.flat_map(|start| {
            its.clone().map(move |(child, end)| Passage {
                name: child.meta.name.trim().into(),
                beat: child.time - start,
                to: end.map(|end| end - start),
            })
        });
        passages.collect()
    }
}

impl Setlist {
    fn starts(&self) -> Starts {
        let entries = self.songs.iter();
        Starts::new(entries.filter_map(|entry| Some((entry.meta.name.trim(), entry.time?))))
    }

    fn event(&self) -> Result<Event, String> {
        let is = |name: &'static str| move |entry: &Entry| entry.meta.name.trim() == name;
        let begin = self.songs.iter().position(is(BEGIN));
        let begin = begin.ok_or_else(|| match self.songs[..] {
            [] => "the setlist has no songs".into(),
            _ => format!("the setlist has no entry {BEGIN:?}"),
        })?;
        let rest = &self.songs[begin..];
        // Without the entry at the end the event goes to the end of the list: what does not
        // belong to it is switched off there.
        let end = rest.iter().position(is(END)).unwrap_or(rest.len());
        let mut event = Event::default();
        for entry in rest[..end]
            .iter()
            .filter(|entry| !entry.internal_meta.skipped)
        {
            let name = entry.meta.name.trim();
            // These lead the playback and the recording, they are no songs.
            if name.is_empty() || name.split_whitespace().next() == Some("MODE") {
                continue;
            }
            match numbered(name) {
                Some((number, title)) => event.songs.push(Song {
                    number,
                    title: title.into(),
                    bpm: tempo(&entry.meta.raw),
                    passages: entry.passages(),
                }),
                None => event.unknown.push(name.into()),
            }
        }
        Ok(event)
    }
}

/// `143 Title` is song 143 with its title.
fn numbered(name: &str) -> Option<(u16, &str)> {
    let (number, title) = name.split_once(char::is_whitespace).unwrap_or((name, ""));
    let digits = number.len() == 3 && number.bytes().all(|byte| byte.is_ascii_digit());
    digits.then_some((number.parse().ok()?, title.trim()))
}

/// `… {A 127 4/4}`: the first plain number in the braces.
fn tempo(name: &str) -> Option<f64> {
    let (_, braces) = name.split_once('{')?;
    let mut words = braces.split('}').next()?.split_whitespace();
    let tempo = words.find_map(|word| word.parse::<f64>().ok());
    tempo.filter(|bpm| bpm.is_finite() && *bpm > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, Bytes};
    use axum::extract::State;
    use axum::http::{HeaderMap, header};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use serde_json::json;
    use std::sync::Arc;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    /// An entry as AbleSet writes it, with more in it than is read here.
    fn entry(raw: &str, skipped: bool) -> serde_json::Value {
        let name = raw.split('{').next().unwrap().trim();
        json!({
            "type": "cue",
            "cue": { "name": raw },
            "meta": { "raw": raw, "name": name, "isStop": false },
            "children": [],
            "internalMeta": { "lastKnownName": raw, "tempo": 0, "skipped": skipped },
            "isSkipped": false,
        })
    }

    fn setlist(entries: &[(&str, bool)]) -> String {
        let songs: Vec<_> = entries.iter().map(|(raw, off)| entry(raw, *off)).collect();
        json!({ "songs": songs, "setlistName": "Test", "isWorking": false }).to_string()
    }

    fn event(entries: &[(&str, bool)]) -> Result<Event, String> {
        let setlist: Setlist = serde_json::from_str(&setlist(entries)).unwrap();
        setlist.event()
    }

    fn song(number: u16, title: &str, bpm: Option<f64>) -> Song {
        Song {
            number,
            title: title.into(),
            bpm,
            passages: vec![],
        }
    }

    const ON: bool = false;
    const OFF: bool = true;

    #[test]
    fn the_event_is_what_is_left_in_the_block_in_its_order() {
        let event = event(&[
            ("MODE Nacvik", ON),
            ("900 Pred blokom {C 60 4/4}", ON),
            ("MODE GO LIVE 1 !!!", ON),
            ("902 Radujme sa {A 127 4/4 PD+SB}", ON),
            ("901 Vynechaná {D 90 4/4}", OFF),
            ("MODE modlitba", ON),
            ("007 Veseľme sa {Ab 82.50 6/8 5/8}", ON),
            ("902 Radujme sa {A 127 4/4 PD+SB}", ON),
            ("MODE REC STOP", ON),
            ("903 Po bloku {E 100 4/4}", ON),
            ("MODE REC STOP", ON),
        ]);
        let twice = song(902, "Radujme sa", Some(127.0));
        let expected = Event {
            songs: vec![twice.clone(), song(7, "Veseľme sa", Some(82.5)), twice],
            unknown: vec![],
        };
        assert_eq!(event, Ok(expected));
    }

    #[test]
    fn the_passages_of_a_song_count_from_its_start() {
        let mut list: serde_json::Value =
            serde_json::from_str(&setlist(&[("MODE GO LIVE 1 !!!", ON), ("900 a", ON)])).unwrap();
        let child = |name: &str, time: f64| json!({ "type": "cue", "meta": { "name": name, "isChild": true }, "time": time });
        list["songs"][1]["time"] = json!(80864.5);
        list["songs"][1]["children"] = json!([child("Verse 1", 80866.5), child("Chorus", 80882.5)]);
        let passage = |name: &str, beat, to| Passage {
            name: name.into(),
            beat,
            to,
        };
        let expected = |end| {
            [
                passage("Verse 1", 2.0, Some(18.0)),
                passage("Chorus", 18.0, end),
            ]
        };
        for end in [None, Some(34.0)] {
            if let Some(end) = end {
                list["songs"][1]["endTime"] = json!(80864.5 + end);
            }
            let list: Setlist = serde_json::from_value(list.clone()).unwrap();
            assert_eq!(list.event().unwrap().songs[0].passages, expected(end));
        }
    }

    #[test]
    fn a_name_without_a_number_is_told_and_a_plain_stop_is_not() {
        let event = event(&[
            ("MODE GO LIVE 1 !!!", ON),
            ("Nová pieseň {C 60 4/4}", ON),
            ("", ON),
            ("Iná", OFF),
            ("MODERATO", ON),
            ("MODE REC STOP", ON),
        ])
        .unwrap();
        assert_eq!(event.songs, []);
        assert_eq!(event.unknown, ["Nová pieseň", "MODERATO"]);
    }

    #[test]
    fn the_block_needs_its_beginning_but_not_its_end() {
        let songs = [("900 a", ON), ("901 b", OFF)];
        let error = event(&songs).unwrap_err();
        assert!(error.contains("MODE GO LIVE 1 !!!"), "{error}");
        // So it was after a start of AbleSet, although the set had its songs (29.12.2026).
        assert_eq!(event(&[]).unwrap_err(), "the setlist has no songs");
        // An end before the beginning belongs to something else, and both count also when they
        // are switched off themselves.
        let open = [
            &[("MODE REC STOP", ON), ("MODE GO LIVE 1 !!!", OFF)],
            &songs[..],
        ]
        .concat();
        assert_eq!(event(&open).unwrap().songs, [song(900, "a", None)]);
        let closed = [&open[..], &[("MODE REC STOP", OFF), ("902 c", ON)]].concat();
        assert_eq!(event(&closed).unwrap().songs, [song(900, "a", None)]);
    }

    #[test]
    fn a_setlist_without_the_flag_is_refused() {
        let text = setlist(&[("MODE GO LIVE 1 !!!", ON)]).replace("skipped", "left");
        let error = serde_json::from_str::<Setlist>(&text).err().unwrap();
        assert!(error.to_string().contains("skipped"), "{error}");
    }

    #[test]
    fn a_number_has_three_digits_at_the_start() {
        assert_eq!(numbered("054 Pán je môj"), Some((54, "Pán je môj")));
        assert_eq!(numbered("054  Dve medzery"), Some((54, "Dve medzery")));
        assert_eq!(numbered("999"), Some((999, "")));
        for name in ["54 a", "0541 a", "a 054", "+54 a", "05a b", "ôô b"] {
            assert_eq!(numbered(name), None, "{name}");
        }
    }

    #[test]
    fn the_tempo_is_the_first_plain_number_in_the_braces() {
        assert_eq!(tempo("900 a {A 127 4/4 PD+SB} "), Some(127.0));
        assert_eq!(tempo("900 a {F#m 82.50 6/8 5/8}"), Some(82.5));
        assert_eq!(tempo("900 a {61}"), Some(61.0));
        for name in [
            "900 a",
            "900 a {A 4/4}",
            "900 a {A} 120",
            "900 a {0}",
            "900 {inf}",
        ] {
            assert_eq!(tempo(name), None, "{name}");
        }
    }

    /// A small AbleSet. What it answers can be changed while it runs.
    #[derive(Clone, Default)]
    struct AbleSet(Arc<Mutex<Desk>>);

    #[derive(Default)]
    struct Desk {
        setlist: String,
        /// The body stops in the middle.
        hangs: bool,
        /// How many times it was asked where it is, and how long it takes to answer that.
        asked: u32,
        slow: Duration,
        /// When it last said where it is.
        answered: Option<Instant>,
        /// It gives no mark with its answers.
        markless: bool,
        /// The answers so far: how many whole ones, how many "nothing new".
        whole: u32,
        same: u32,
        /// `songTime`, `tempo` and `isPlaying`; without it there is no such answer.
        transport: Option<(f64, f64, bool)>,
        /// The names of the tracks with words; without them there is no such answer.
        tracks: Option<Vec<&'static str>>,
        /// The clips of the track with single words.
        clips: Vec<(&'static str, f64, f64)>,
        /// How many times the clips were given, and how many times there was "nothing new".
        sung: (u32, u32),
    }

    impl AbleSet {
        fn with(entries: &[(&str, bool)]) -> AbleSet {
            let ableset = AbleSet::default();
            ableset.0.lock().unwrap().setlist = setlist(entries);
            ableset
        }

        fn set(&self, change: impl FnOnce(&mut Desk)) {
            change(&mut self.0.lock().unwrap());
        }

        /// Starts to answer at an address of its own, or again at this one.
        async fn start(&self, address: &str) -> (String, tokio::task::JoinHandle<()>) {
            let listener = TcpListener::bind(address).await.unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let router = axum::Router::new()
                .route("/api/setlist", get(answer))
                .route("/api/global/status", get(transport))
                .route("/api/lyrics", get(tracks))
                .route("/api/lyrics/slova", get(clips))
                .with_state(self.clone());
            let running = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            (address, running)
        }

        async fn until(&self, reached: impl Fn(&Desk) -> bool) {
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while !reached(&self.0.lock().unwrap()) {
                assert!(std::time::Instant::now() < end, "nothing happens");
                sleep(Duration::from_millis(5)).await;
            }
        }
    }

    async fn answer(State(ableset): State<AbleSet>, headers: HeaderMap) -> impl IntoResponse {
        let mut desk = ableset.0.lock().unwrap();
        // Long enough for these lists: a changed one has another length.
        let mark = format!("W/\"{}\"", desk.setlist.len());
        if headers
            .get(header::IF_NONE_MATCH)
            .is_some_and(|m| *m == *mark)
        {
            desk.same += 1;
            return StatusCode::NOT_MODIFIED.into_response();
        }
        desk.whole += 1;
        let body = if desk.hangs {
            let half = Bytes::from(desk.setlist[..20].to_string());
            let half = futures_util::stream::iter([Ok::<_, Infallible>(half)]);
            let never = futures_util::stream::pending();
            Body::from_stream(futures_util::StreamExt::chain(half, never))
        } else {
            Body::from(desk.setlist.clone())
        };
        let mut answer = body.into_response();
        if !desk.markless {
            answer
                .headers_mut()
                .insert(header::ETAG, mark.parse().unwrap());
        }
        answer
    }

    async fn tracks(State(ableset): State<AbleSet>) -> impl IntoResponse {
        let tracks = ableset.0.lock().unwrap().tracks.clone();
        let tracks = tracks.ok_or(StatusCode::NOT_FOUND)?;
        let track = |name: &&str| json!({ "name": name, "slug": name.to_lowercase(), "font": "" });
        Ok::<_, StatusCode>(axum::Json(tracks.iter().map(track).collect::<Vec<_>>()))
    }

    async fn clips(State(ableset): State<AbleSet>, headers: HeaderMap) -> impl IntoResponse {
        let mut desk = ableset.0.lock().unwrap();
        let clip = |(text, start, end): &(&str, f64, f64)| json!({ "id": "live_1", "text": text, "start": start, "end": end });
        let lines: Vec<_> = desk.clips.iter().map(clip).collect();
        let body = json!({ "name": "Slova", "lines": lines }).to_string();
        let mark = format!("W/\"{}\"", body.replace('"', ""));
        let known = headers.get(header::IF_NONE_MATCH);
        if known.is_some_and(|known| known.as_bytes() == mark.as_bytes()) {
            desk.sung.1 += 1;
            return StatusCode::NOT_MODIFIED.into_response();
        }
        desk.sung.0 += 1;
        let mark = HeaderValue::from_bytes(mark.as_bytes()).unwrap();
        ([(header::ETAG, mark)], body).into_response()
    }

    async fn transport(State(ableset): State<AbleSet>) -> impl IntoResponse {
        let (transport, slow) = {
            let mut desk = ableset.0.lock().unwrap();
            desk.asked += 1;
            (desk.transport, desk.slow)
        };
        sleep(slow).await;
        let Some((time, tempo, playing)) = transport else {
            return StatusCode::NOT_FOUND.into_response();
        };
        ableset.set(|desk| desk.answered = Some(Instant::now()));
        let more = json!({ "sessionLength": 94202.6, "globalQuantization": "q_no_q" });
        let mut answer = json!({ "songTime": time, "tempo": tempo, "isPlaying": playing });
        answer
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        axum::Json(answer).into_response()
    }

    const QUICK: Patience = Patience {
        answer: Duration::from_millis(400),
        pause: Duration::from_millis(10),
        place: Duration::from_millis(400),
        look: Duration::from_millis(2),
        silence: Duration::from_millis(150),
        change: Duration::from_secs(60),
    };

    fn follow_quickly(address: &str) -> UnboundedReceiver<Told> {
        follow_patiently(address, QUICK)
    }

    fn follow_patiently(address: &str, patience: Patience) -> UnboundedReceiver<Told> {
        let (tell, told) = unbounded_channel();
        let address = format!("http://{address}/");
        tokio::spawn(async move {
            follow_with(&address, patience, move |news| tell.send(news).unwrap()).await
        });
        told
    }

    async fn next(told: &mut UnboundedReceiver<Told>) -> Told {
        let news = tokio::time::timeout(Duration::from_secs(10), told.recv()).await;
        news.expect("nothing is told").unwrap()
    }

    /// News of the setlist. Where these small ones have no answer about the place, nobody knows it.
    async fn of_setlist(told: &mut UnboundedReceiver<Told>) -> Told {
        loop {
            match next(told).await {
                Told::Away => {}
                news => return news,
            }
        }
    }

    /// Nothing is told about the setlist.
    fn is_quiet(told: &mut UnboundedReceiver<Told>) -> bool {
        let mut news = std::iter::from_fn(|| told.try_recv().ok());
        news.all(|news| news == Told::Away)
    }

    async fn numbers(told: &mut UnboundedReceiver<Told>) -> Vec<u16> {
        match of_setlist(told).await {
            Told::Event(event) => event.songs.iter().map(|song| song.number).collect(),
            other => panic!("{other:?}"),
        }
    }

    async fn lost(told: &mut UnboundedReceiver<Told>) -> String {
        match of_setlist(told).await {
            Told::Lost(why) => why,
            other => panic!("{other:?}"),
        }
    }

    async fn place(told: &mut UnboundedReceiver<Told>) -> Option<Place> {
        match next(told).await {
            Told::Place(place) => place,
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn the_words_of_the_set_are_told_when_they_change() {
        let at = |time: f64| {
            let list = setlist(&[("MODE GO LIVE 1 !!!", ON), ("900 a {C 60 4/4}", ON)]);
            let mut list: serde_json::Value = serde_json::from_str(&list).unwrap();
            list["songs"][1]["time"] = json!(time);
            list.to_string()
        };
        let words = |list: &[(&str, f64, f64)]| {
            let word = |&(text, beat, to): &(&str, f64, f64)| Word {
                text: text.into(),
                beat,
                to,
            };
            Told::Words([(900, list.iter().map(word).collect())].into())
        };
        let ableset = AbleSet::default();
        ableset.set(|desk| desk.setlist = at(100.0));
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        assert_eq!(numbers(&mut told).await, [900]);
        let mut news = async || of_setlist(&mut told).await;

        ableset.set(|desk| desk.tracks = Some(vec!["Texty"]));
        assert_eq!(news().await, Told::Words(Words::new()), "no single words");
        ableset.set(|desk| {
            desk.tracks = Some(vec!["Texty", "Slova"]);
            desk.clips = vec![("jeden", 104.0, 105.0), ("dva", 105.0, 106.5)];
        });
        let both = words(&[("jeden", 4.0, 5.0), ("dva", 5.0, 6.5)]);
        assert_eq!(news().await, both);
        ableset.until(|desk| desk.sung.1 >= 2).await;
        assert_eq!(ableset.0.lock().unwrap().sung.0, 1, "it comes once");

        // A clip that was just made has no text yet.
        ableset.set(|desk| desk.clips.push(("", 107.0, 108.0)));
        ableset
            .until(|desk| desk.sung.0 == 2 && desk.sung.1 >= 4)
            .await;
        ableset.set(|desk| desk.clips[2].0 = "tri");
        let three = |start: f64| {
            let at = |beat: f64| beat - start;
            words(&[
                ("jeden", at(104.0), at(105.0)),
                ("dva", at(105.0), at(106.5)),
                ("tri", at(107.0), at(108.0)),
            ])
        };
        assert_eq!(news().await, three(100.0));

        // The song begins somewhere else now, under the same words.
        ableset.set(|desk| desk.setlist = at(98.0));
        assert_eq!(news().await, three(98.0));
        // Without an answer they stay as they were.
        ableset.set(|desk| desk.tracks = None);
        let whole = ableset.0.lock().unwrap().whole;
        ableset.set(|desk| desk.setlist = setlist(&[("MODE GO LIVE 1 !!!", ON)]));
        assert_eq!(news().await, Told::Event(Event::default()));
        ableset
            .until(|desk| desk.whole > whole && desk.same > 5)
            .await;
        assert!(is_quiet(&mut told));
    }

    #[tokio::test]
    async fn words_that_stay_untrue_are_told_until_they_are_true_again() {
        let ableset = AbleSet::with(&[("MODE GO LIVE 1 !!!", ON), ("900 a {C 60 4/4}", ON)]);
        let whole = vec![("jeden", 4.0, 5.0), ("dva", 5.0, 6.5)];
        ableset.set(|desk| {
            let mut list: serde_json::Value = serde_json::from_str(&desk.setlist).unwrap();
            list["songs"][1]["time"] = json!(0.0);
            desk.setlist = list.to_string();
            desk.tracks = Some(vec!["Slova"]);
            desk.clips = whole.clone();
        });
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let change = Duration::from_millis(300);
        let mut told = follow_patiently(&address, Patience { change, ..QUICK });
        assert_eq!(numbers(&mut told).await, [900]);
        let mut news = async || of_setlist(&mut told).await;
        let words = news().await;
        assert!(matches!(&words, Told::Words(words) if words[&900].len() == 2));

        // Time was put in, and only the ends are at their new places.
        let begun = Instant::now();
        ableset.set(|desk| desk.clips = vec![("jeden", 4.0, 21.0), ("dva", 5.0, 22.5)]);
        let untrue = Told::Untrue("the words lie over each other");
        assert_eq!(news().await, untrue);
        assert!(begun.elapsed() >= change, "it was told too soon");
        // Once is enough, and the same words as before end it.
        ableset.set(|desk| desk.sung = (0, 0));
        ableset.until(|desk| desk.sung.0 + desk.sung.1 >= 3).await;
        ableset.set(|desk| desk.clips = whole.clone());
        assert_eq!(news().await, words);
    }

    #[test]
    fn a_song_goes_on_over_a_silence_as_long_as_the_longest_one_so_far() {
        // While song 016 played on 28.12.2026.
        let longest = Duration::from_secs(8);
        assert!(PATIENCE.silence >= longest * 2);
    }

    #[tokio::test]
    async fn a_place_is_told_when_it_is_another_one_than_expected() {
        let ableset = AbleSet::with(&[("MODE GO LIVE 1 !!!", ON), ("900 a {C 60 4/4}", ON)]);
        let list = ableset.0.lock().unwrap().setlist.clone();
        let mut list: serde_json::Value = serde_json::from_str(&list).unwrap();
        list["songs"][0]["time"] = json!(1272);
        list["songs"][1]["time"] = json!(80864.5);
        // So slow that it stands still for this test.
        let slow = 0.001;
        ableset.set(|desk| {
            desk.setlist = list.to_string();
            desk.transport = Some((80900.5, slow, false));
        });
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        assert_eq!(numbers(&mut told).await, [900]);
        // What was on before the start may say otherwise, so this is told as well.
        assert_eq!(place(&mut told).await, None, "nothing plays");
        ableset.until(|desk| desk.asked >= 4).await;
        assert!(told.try_recv().is_err(), "it is told once");

        ableset.set(|desk| desk.transport = Some((80900.5, slow, true)));
        let begun = place(&mut told).await.unwrap();
        assert_eq!((begun.song, begun.bpm), (900, slow));
        assert!((begun.beat - 36.0).abs() < 0.01, "{begun:?}");
        let asked = ableset.0.lock().unwrap().asked;
        ableset.until(|desk| desk.asked >= asked + 3).await;
        assert!(told.try_recv().is_err(), "it goes on as expected");

        ableset.set(|desk| desk.transport = Some((80964.5, slow, true)));
        let jumped = place(&mut told).await.unwrap();
        assert!((jumped.beat - 100.0).abs() < 0.01, "{jumped:?}");
        // One answer that is lost changes nothing.
        let asked = ableset.0.lock().unwrap().asked;
        ableset.set(|desk| desk.transport = None);
        ableset.until(|desk| desk.asked >= asked + 2).await;
        ableset.set(|desk| desk.transport = Some((80964.5, slow, true)));
        ableset.until(|desk| desk.asked >= asked + 5).await;
        assert!(told.try_recv().is_err(), "it goes on over a gap");
        // No answer for longer: nobody knows. The last one counts, not when this test gets its turn.
        ableset.set(|desk| desk.transport = None);
        assert_eq!(next(&mut told).await, Told::Away);
        let answered = ableset.0.lock().unwrap().answered.unwrap();
        assert!(answered.elapsed() >= Duration::from_millis(150));
        let asked = ableset.0.lock().unwrap().asked;
        ableset.until(|desk| desk.asked >= asked + 3).await;
        assert!(told.try_recv().is_err(), "it is told once");
        ableset.set(|desk| desk.transport = Some((80964.5, slow, true)));
        assert!(place(&mut told).await.is_some());
        ableset.set(|desk| desk.transport = Some((1300.0, slow, true)));
        assert_eq!(place(&mut told).await, None, "no song");
        // It does not answer and has stopped meanwhile: that is told as well.
        ableset.set(|desk| desk.transport = None);
        assert_eq!(next(&mut told).await, Told::Away);
        ableset.set(|desk| desk.transport = Some((1300.0, slow, false)));
        assert_eq!(place(&mut told).await, None);
    }

    /// The answer is as old as its way back.
    #[tokio::test]
    async fn the_place_is_that_of_the_middle_between_question_and_answer() {
        let ableset = AbleSet::with(&[("MODE GO LIVE 1 !!!", ON), ("900 a {C 60 4/4}", ON)]);
        let mut list: serde_json::Value =
            serde_json::from_str(&ableset.0.lock().unwrap().setlist).unwrap();
        list["songs"][1]["time"] = json!(100);
        ableset.set(|desk| {
            desk.setlist = list.to_string();
            // A hundred beats a second.
            desk.transport = Some((100.0, 6000.0, true));
            desk.slow = Duration::from_millis(200);
        });
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        let begun = loop {
            if let Told::Place(Some(place)) = next(&mut told).await {
                break place;
            }
        };
        assert!((10.0..19.0).contains(&begun.beat), "{begun:?}");
    }

    /// The setlist is large and can take seconds. A song may jump meanwhile.
    #[tokio::test]
    async fn the_place_does_not_wait_for_the_setlist() {
        let ableset = AbleSet::with(&[("MODE GO LIVE 1 !!!", ON), ("900 a {C 60 4/4}", ON)]);
        let mut list: serde_json::Value =
            serde_json::from_str(&ableset.0.lock().unwrap().setlist).unwrap();
        list["songs"][1]["time"] = json!(100);
        ableset.set(|desk| {
            desk.setlist = list.to_string();
            desk.transport = Some((110.0, 0.001, true));
        });
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        assert_eq!(numbers(&mut told).await, [900]);
        assert_eq!(place(&mut told).await.map(|place| place.song), Some(900));
        ableset.set(|desk| {
            desk.hangs = true;
            desk.setlist.push(' ');
        });
        let whole = ableset.0.lock().unwrap().whole;
        ableset.until(|desk| desk.whole > whole).await;
        ableset.set(|desk| desk.transport = Some((150.0, 0.001, true)));
        let jumped = place(&mut told).await.unwrap();
        assert!(
            (jumped.beat - 50.0).abs() < 0.01,
            "before the setlist is given up"
        );
    }

    #[tokio::test]
    async fn only_a_changed_setlist_is_sent_and_only_a_changed_event_is_told() {
        let ableset = AbleSet::with(&[("MODE GO LIVE 1 !!!", ON), ("900 a", ON)]);
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        assert_eq!(numbers(&mut told).await, [900]);
        ableset.until(|desk| desk.same >= 3).await;
        ableset.set(|desk| assert_eq!(desk.whole, 1));

        // Another setlist with the same event, then with another one.
        let same = [("MODE GO LIVE 1 !!!", ON), ("900 a", ON), ("901 b", OFF)];
        ableset.set(|desk| desk.setlist = setlist(&same));
        ableset
            .until(|desk| desk.whole == 2 && desk.same >= 5)
            .await;
        assert!(is_quiet(&mut told), "the event did not change");
        ableset.set(|desk| desk.setlist = setlist(&[&same[..], &[("902 c", ON)]].concat()));
        assert_eq!(numbers(&mut told).await, [900, 902]);
    }

    /// AbleSet closes a connection that was silent for five seconds, just as long as the pause
    /// between two questions. The next one must not run into that.
    #[tokio::test]
    async fn a_connection_that_is_closed_meanwhile_is_no_trouble() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let setlist = setlist(&[("MODE GO LIVE 1 !!!", ON), ("900 a", ON)]);
        let answered = Arc::new(Mutex::new(0));
        let count = answered.clone();
        tokio::spawn(async move {
            let length = setlist.len();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n");
            loop {
                let (mut connection, _) = listener.accept().await.unwrap();
                let mut question = [0; 4096];
                assert!(connection.read(&mut question).await.unwrap() > 0);
                let answer = format!("{head}{setlist}");
                connection.write_all(answer.as_bytes()).await.unwrap();
                *count.lock().unwrap() += 1;
                // It keeps the connection, and ends it when the next question comes.
                tokio::spawn(async move { connection.read(&mut question).await });
            }
        });
        let mut told = follow_quickly(&address);
        assert_eq!(numbers(&mut told).await, [900]);
        while *answered.lock().unwrap() < 5 {
            assert!(is_quiet(&mut told), "the event is known all the time");
            sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn without_a_mark_the_whole_setlist_is_read_every_time() {
        let ableset = AbleSet::with(&[("MODE GO LIVE 1 !!!", ON), ("900 a", ON)]);
        ableset.set(|desk| desk.markless = true);
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        assert_eq!(numbers(&mut told).await, [900]);
        ableset.until(|desk| desk.whole >= 3).await;
        ableset.set(|desk| assert_eq!(desk.same, 0));
        assert!(is_quiet(&mut told));
    }

    #[tokio::test]
    async fn a_reason_is_told_once_and_the_event_again_when_it_is_back() {
        let ableset = AbleSet::with(&[("900 a", ON)]);
        let (address, running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        // The reason stays the same when nothing new comes.
        assert!(lost(&mut told).await.contains("MODE GO LIVE 1"));
        ableset.until(|desk| desk.same >= 2).await;
        assert!(is_quiet(&mut told));
        ableset.set(|desk| desk.setlist = setlist(&[("MODE GO LIVE 1 !!!", ON), ("900 a", ON)]));
        assert_eq!(numbers(&mut told).await, [900]);

        // It hangs in the middle of an answer.
        ableset.set(|desk| {
            desk.hangs = true;
            desk.setlist.push(' ');
        });
        let why = lost(&mut told).await;
        assert!(why.contains("timed out"), "{why}");
        ableset.set(|desk| desk.hangs = false);
        assert_eq!(numbers(&mut told).await, [900]);

        // Its computer is switched off, and comes back with the same setlist.
        running.abort();
        assert!(running.await.unwrap_err().is_cancelled());
        let why = lost(&mut told).await;
        assert!(why.contains("/api/setlist"), "{why}");
        let _running = ableset.start(&address).await;
        assert_eq!(numbers(&mut told).await, [900]);
    }

    #[tokio::test]
    async fn an_answer_that_is_no_setlist_is_told_with_its_reason() {
        let ableset = AbleSet::default();
        ableset.set(|desk| desk.setlist = "{\"songs\": 7}".into());
        let (address, _running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        let why = lost(&mut told).await;
        assert!(why.contains("integer `7`"), "{why}");
        let mut told = follow_quickly(&format!("{address}/elsewhere"));
        let why = lost(&mut told).await;
        assert!(why.contains("404"), "{why}");
    }
}
