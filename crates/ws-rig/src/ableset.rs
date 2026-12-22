//! AbleSet: which songs the nearest event has, in their order.
//!
//! Its setlist has no date and no list of an event. The event is what the operator left in the
//! block at the top: from [`BEGIN`] to [`END`], without the entries he switched off. Those stay
//! in the list, and AbleSet's own page does not show them, so only their flag tells.
//!
//! The setlist is one answer of more than a megabyte. It is asked for with the mark of the last
//! one, so it comes only when something changed.

use crate::http::{client, reason};
use reqwest::header::{ETAG, HeaderValue, IF_NONE_MATCH};
use reqwest::{Client, Response, StatusCode};
use serde::Deserialize;
use std::convert::Infallible;
use std::time::Duration;
use tokio::time::sleep;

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
}

/// What is new.
#[derive(Debug, Clone, PartialEq)]
pub enum Told {
    Event(Event),
    /// Nobody knows what the event is now, and why. It is asked for again.
    Lost(String),
}

#[derive(Debug, Clone, Copy)]
struct Patience {
    /// For a whole answer: on a bad network the setlist takes 2.5 seconds.
    answer: Duration,
    /// Between two questions.
    pause: Duration,
}

const PATIENCE: Patience = Patience {
    answer: Duration::from_secs(15),
    pause: Duration::from_secs(5),
};

/// Follows AbleSet at `address` (`http://name` or `http://name:port`) until it is dropped.
pub async fn follow(address: &str, told: impl FnMut(Told)) -> Infallible {
    follow_with(address, PATIENCE, told).await
}

async fn follow_with(address: &str, patience: Patience, mut told: impl FnMut(Told)) -> Infallible {
    let mut setlist = Source {
        url: format!("{}/api/setlist", address.trim_end_matches('/')),
        client: client(patience.answer),
        last: None,
    };
    let mut before = None;
    loop {
        let news = match setlist.event().await {
            Ok(event) => Told::Event(event),
            Err(why) => Told::Lost(why),
        };
        if before.as_ref() != Some(&news) {
            told(news.clone());
            before = Some(news);
        }
        sleep(patience.pause).await;
    }
}

struct Source {
    url: String,
    client: Result<Client, String>,
    /// The mark of the last setlist, and what it said.
    last: Option<(HeaderValue, Result<Event, String>)>,
}

impl Source {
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
        let event = setlist.event();
        self.last = mark.map(|mark| (mark, event.clone()));
        event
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

impl Setlist {
    fn event(&self) -> Result<Event, String> {
        let is = |name: &'static str| move |entry: &Entry| entry.meta.name.trim() == name;
        let begin = self.songs.iter().position(is(BEGIN));
        let begin = begin.ok_or_else(|| format!("the setlist has no entry {BEGIN:?}"))?;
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
    use std::sync::{Arc, Mutex};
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
        let title = title.into();
        Song { number, title, bpm }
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
        /// It gives no mark with its answers.
        markless: bool,
        /// The answers so far: how many whole ones, how many "nothing new".
        whole: u32,
        same: u32,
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

    fn follow_quickly(address: &str) -> UnboundedReceiver<Told> {
        let (tell, told) = unbounded_channel();
        let address = format!("http://{address}/");
        let patience = Patience {
            answer: Duration::from_millis(400),
            pause: Duration::from_millis(10),
        };
        tokio::spawn(async move {
            follow_with(&address, patience, move |news| tell.send(news).unwrap()).await
        });
        told
    }

    async fn next(told: &mut UnboundedReceiver<Told>) -> Told {
        let news = tokio::time::timeout(Duration::from_secs(10), told.recv()).await;
        news.expect("nothing is told").unwrap()
    }

    async fn numbers(told: &mut UnboundedReceiver<Told>) -> Vec<u16> {
        match next(told).await {
            Told::Event(event) => event.songs.iter().map(|song| song.number).collect(),
            Told::Lost(why) => panic!("{why}"),
        }
    }

    async fn lost(told: &mut UnboundedReceiver<Told>) -> String {
        match next(told).await {
            Told::Lost(why) => why,
            Told::Event(event) => panic!("{event:?}"),
        }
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
        assert!(told.try_recv().is_err(), "the event did not change");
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
            assert!(told.try_recv().is_err(), "the event is known all the time");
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
        assert!(told.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_reason_is_told_once_and_the_event_again_when_it_is_back() {
        let ableset = AbleSet::with(&[("900 a", ON)]);
        let (address, running) = ableset.start("127.0.0.1:0").await;
        let mut told = follow_quickly(&address);
        // The reason stays the same when nothing new comes.
        assert!(lost(&mut told).await.contains("MODE GO LIVE 1"));
        ableset.until(|desk| desk.same >= 2).await;
        assert!(told.try_recv().is_err());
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
