//! Against a small real server that answers like Presenter. The texts are public-domain carols.

use super::*;
use axum::Router;
use axum::extract::ws::{Message as Frame, WebSocketUpgrade};
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use serde_json::{Value, json};
use std::sync::Mutex;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;

/// Short, so that the tests are; long enough for a slow machine to answer in time.
const QUICK: Patience = Patience {
    answer: Duration::from_secs(5),
    silence: Duration::from_millis(1500),
    first_pause: Duration::from_millis(20),
    last_pause: Duration::from_millis(50),
};

const BORN: &str = "Narodil sa Kristus Pán";
const JOY: &str = "Radujme sa!\r\n Veseľme sa! \n";
const JOY_TIDY: &str = "Radujme sa!\nVeseľme sa!";

fn snapshot(presentation: Value, current: Value, next: Value) -> Value {
    let content = |slide: &Value| match slide {
        Value::Null => Value::Null,
        slide => json!({ "main": slide[1], "translation": "", "stage": "", "group": null }),
    };
    json!({
        "layout": { "code": "worship-snv", "name": "WORSHIP SNV", "description": "" },
        "generatedAt": "2026-12-22T19:15:14.836745399Z",
        "presentationId": presentation[0],
        "presentationName": presentation[1],
        "libraryName": presentation[2],
        "songNumber": presentation[3],
        "currentSlideId": current[0],
        "current": content(&current),
        "nextSlideId": next[0],
        "next": content(&next),
        "timers": {},
    })
}

fn carol() -> Value {
    json!(["p1", "020 Koleda", "NEW LEVEL", "020"])
}

fn whole(texts: &[(&str, &str)]) -> Value {
    let slide = |(id, text): &(&str, &str)| {
        let empty = json!({ "value": "" });
        json!({ "id": id, "order": 0, "content": {
            "main": { "value": text }, "translation": empty, "stage": empty } })
    };
    let slides: Vec<Value> = texts.iter().map(slide).collect();
    json!({
        "libraryId": "l1",
        "libraryName": "NEW LEVEL",
        "presentation": { "id": "p1", "name": "020 Koleda", "slides": slides, "syncId": null },
    })
}

/// What the server answers now.
struct Stand {
    snapshot: Value,
    presentation: Option<Value>,
}

#[derive(Clone)]
struct Server {
    stand: Arc<Mutex<Stand>>,
    /// To every open socket; an empty text closes it.
    events: broadcast::Sender<String>,
    /// How the sockets were asked for, everything a client sent, and what was refused.
    asked: mpsc::UnboundedSender<String>,
}

impl Server {
    fn set(&self, change: impl FnOnce(&mut Stand)) {
        change(&mut self.stand.lock().unwrap());
    }

    fn send(&self, event: Value) {
        self.events.send(event.to_string()).unwrap();
    }

    fn stage(&self, snapshot: Value) {
        self.send(json!({ "type": "stage", "snapshot": snapshot }));
    }
}

async fn live(
    State(server): State<Server>,
    RawQuery(query): RawQuery,
    socket: WebSocketUpgrade,
) -> Response {
    // Before the answer: an event sent after the client knows it is connected is not lost.
    let mut events = server.events.subscribe();
    server.asked.send(query.unwrap_or_default()).unwrap();
    socket.on_upgrade(move |mut socket| async move {
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Ok(event) if !event.is_empty() => {
                        let _ = socket.send(Frame::Text(event.into())).await;
                    }
                    _ => return,
                },
                message = socket.recv() => match message {
                    Some(Ok(message)) => server.asked.send(format!("{message:?}")).unwrap(),
                    _ => return,
                },
            }
        }
    })
}

struct Test {
    server: Server,
    asked: mpsc::UnboundedReceiver<String>,
    told: mpsc::UnboundedReceiver<Told>,
    address: String,
    tasks: Vec<JoinHandle<()>>,
}

impl Drop for Test {
    fn drop(&mut self) {
        self.tasks.iter().for_each(JoinHandle::abort);
    }
}

impl Test {
    /// Serves, but nobody follows yet.
    async fn serve(snapshot: Value, presentation: Option<Value>) -> Test {
        let (events, _) = broadcast::channel(16);
        let (asked, asked_for) = mpsc::unbounded_channel();
        let stand = Stand {
            snapshot,
            presentation,
        };
        let server = Server {
            stand: Arc::new(Mutex::new(stand)),
            events,
            asked,
        };
        let presentation = |Path(id): Path<String>, State(server): State<Server>| async move {
            let answer = server.stand.lock().unwrap().presentation.clone();
            let answer = answer.filter(|answer| answer["presentation"]["id"] == id.as_str());
            if answer.is_none() {
                server.asked.send(format!("refused {id}")).unwrap();
            }
            answer.map(axum::Json).ok_or(StatusCode::NOT_FOUND)
        };
        let now = |State(server): State<Server>| async move {
            axum::Json(server.stand.lock().unwrap().snapshot.clone())
        };
        let libraries = || async {
            let songs = [
                "020 Koleda",
                "020 Iná",
                "20 x",
                "1634 x",
                "163. x",
                "Oznamy",
            ];
            let listed =
                |(i, name): (usize, &&str)| json!({ "id": format!("p{}", i + 1), "name": name });
            let songs: Vec<Value> = songs.iter().enumerate().map(listed).collect();
            let other = json!([{ "id": "p9", "name": "163 Iná knižnica" }]);
            axum::Json(json!([
                { "id": "l0", "name": "TYMY", "presentationCount": 1, "presentations": other },
                { "id": "l1", "name": "NEW LEVEL", "presentationCount": 6, "presentations": songs },
            ]))
        };
        let router = Router::new()
            .route("/live/ws", get(live))
            .route("/stage/snapshot", get(now))
            .route("/presentations/{id}", get(presentation))
            .route("/libraries/summary", get(libraries))
            .with_state(server.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let serving = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Test {
            server,
            asked: asked_for,
            told: mpsc::unbounded_channel().1,
            address,
            tasks: vec![serving],
        }
    }

    async fn start(snapshot: Value, presentation: Option<Value>) -> Test {
        let mut test = Test::serve(snapshot, presentation).await;
        let (tell, told) = mpsc::unbounded_channel();
        test.told = told;
        // With a slash at the end, as people write addresses.
        let address = format!("{}/", test.address);
        let following = async move {
            let told = |news| tell.send(news).unwrap();
            follow_with(&address, QUICK, told).await;
        };
        test.tasks.push(tokio::spawn(following));
        test
    }

    async fn next(&mut self) -> Told {
        let wait = timeout(Duration::from_secs(20), self.told.recv());
        wait.await.expect("nothing is told").unwrap()
    }

    /// The texts of the presentation that is told next.
    async fn pages(&mut self) -> Vec<String> {
        match self.next().await {
            Told::Presentation(presentation) => {
                let pages = presentation.pages.iter();
                pages.map(|page| page.text.clone()).collect()
            }
            other => panic!("not a presentation: {other:?}"),
        }
    }

    async fn slide(&mut self) -> Slide {
        match self.next().await {
            Told::Slide(_, slide) => slide,
            other => panic!("not a slide: {other:?}"),
        }
    }

    async fn lost(&mut self) -> String {
        match self.next().await {
            Told::Lost(why) => why,
            other => panic!("not lost: {other:?}"),
        }
    }
}

#[tokio::test]
async fn it_tells_what_is_on_and_then_every_slide() {
    let first = snapshot(carol(), json!(["s1", BORN]), json!(["s2", JOY]));
    let slides = whole(&[("s0", ""), ("s1", BORN), ("s2", JOY), ("s3", BORN)]);
    let mut test = Test::start(first, Some(slides)).await;
    assert_eq!(test.next().await, Told::Connected);
    // At once with what the slide brings, then with all the others.
    assert_eq!(test.pages().await, [BORN, JOY_TIDY]);
    let slide = Slide {
        presentation: Some("p1".into()),
        library: Some("NEW LEVEL".into()),
        number: Some(20),
        id: Some("s1".into()),
        text: BORN.into(),
    };
    assert_eq!(test.slide().await, slide);
    let Told::Presentation(all) = test.next().await else {
        panic!("the other slides");
    };
    assert_eq!((&*all.name, all.number), ("020 Koleda", Some(20)));
    assert_eq!(all.library.as_deref(), Some("NEW LEVEL"));
    let pages: Vec<_> = all.pages.iter().map(|p| (&*p.id, &*p.text)).collect();
    let expected = [("s0", ""), ("s1", BORN), ("s2", JOY_TIDY), ("s3", BORN)];
    assert_eq!(pages, expected);

    // What is not about the slide, and the texts of another program, change nothing.
    let mut foreign = snapshot(carol(), json!(["s9", "x"]), Value::Null);
    for code in ["api", "api-ambient"] {
        foreign["layout"]["code"] = code.into();
        test.server.stage(foreign.clone());
    }
    test.server
        .send(json!({ "type": "heartbeat", "id": "h", "timestamp": "2026-12-22T19:15:45Z" }));
    test.server
        .send(json!({ "type": "stage_connection", "snapshot": { "id": "x" } }));
    test.server
        .stage(snapshot(carol(), json!(["s1", BORN]), json!(["s2", JOY])));
    test.server
        .stage(snapshot(carol(), json!(["s2", JOY]), json!(["s3", BORN])));
    let second = test.slide().await;
    assert_eq!(
        (second.id.as_deref(), &*second.text),
        (Some("s2"), JOY_TIDY)
    );
    // The same text again is another slide.
    test.server
        .stage(snapshot(carol(), json!(["s3", BORN]), Value::Null));
    assert_eq!(test.slide().await.id.as_deref(), Some("s3"));
    // Nothing is on, but the presentation is still chosen; then not even that.
    test.server
        .stage(snapshot(carol(), Value::Null, Value::Null));
    let nothing = test.slide().await;
    assert_eq!((nothing.id, &*nothing.text), (None, ""));
    assert_eq!(nothing.presentation.as_deref(), Some("p1"));
    test.server
        .stage(snapshot(Value::Null, Value::Null, Value::Null));
    assert_eq!(test.slide().await, Slide::default());

    assert_eq!(test.asked.recv().await.unwrap(), "surface=wall-songs");
    assert!(test.asked.try_recv().is_err(), "it sends nothing");
}

#[tokio::test]
async fn an_edited_slide_comes_with_its_new_text() {
    let slides = whole(&[("s1", BORN), ("s2", JOY), ("s3", BORN)]);
    let first = snapshot(carol(), json!(["s1", BORN]), json!(["s2", JOY]));
    let mut test = Test::start(first, Some(slides)).await;
    assert_eq!(test.next().await, Told::Connected);
    assert_eq!(test.pages().await.len(), 2);
    test.slide().await;
    assert_eq!(test.pages().await, [BORN, JOY_TIDY, BORN]);

    // Two slides are edited; the one that is on is told at once, the other one is fetched.
    let edited = whole(&[("s1", BORN), ("s2", "Radujme sa"), ("s3", "Veseľme sa")]);
    test.server.set(|stand| stand.presentation = Some(edited));
    test.server
        .stage(snapshot(carol(), json!(["s2", "Radujme sa"]), Value::Null));
    assert_eq!(test.pages().await, [BORN, "Radujme sa", BORN]);
    assert_eq!(test.slide().await.text, "Radujme sa");
    assert_eq!(test.pages().await, [BORN, "Radujme sa", "Veseľme sa"]);
}

#[tokio::test]
async fn without_the_other_slides_it_goes_on_with_those_it_gets() {
    let first = snapshot(carol(), json!(["s1", BORN]), json!(["s2", JOY]));
    let mut test = Test::start(first, None).await;
    assert_eq!(test.next().await, Told::Connected);
    assert_eq!(test.pages().await, [BORN, JOY_TIDY]);
    assert_eq!(test.slide().await.text, BORN);
    test.asked.recv().await.unwrap();
    assert_eq!(test.asked.recv().await.unwrap(), "refused p1");
    // They are asked for again with the next slide.
    let slides = whole(&[("s1", BORN), ("s2", JOY), ("s3", "Nám")]);
    test.server.set(|stand| stand.presentation = Some(slides));
    test.server
        .stage(snapshot(carol(), json!(["s2", JOY]), Value::Null));
    assert_eq!(test.slide().await.text, JOY_TIDY);
    assert_eq!(test.pages().await, [BORN, JOY_TIDY, "Nám"]);
}

#[test]
fn the_pauses_grow_up_to_ten_seconds() {
    let next = |pause: &Duration| Some(PATIENCE.after(*pause));
    let pauses = std::iter::successors(Some(PATIENCE.first_pause), next);
    let pauses: Vec<u64> = pauses.map(|pause| pause.as_secs()).take(6).collect();
    assert_eq!(pauses, [1, 2, 4, 8, 10, 10]);
}

#[tokio::test]
async fn a_lost_connection_is_told_and_opened_again() {
    let slides = Some(whole(&[("s1", BORN), ("s2", JOY)]));
    let on = |slide: Value| snapshot(carol(), slide, Value::Null);
    let mut test = Test::start(on(json!(["s1", BORN])), slides).await;
    assert_eq!(test.next().await, Told::Connected);
    test.pages().await;
    test.slide().await;
    test.pages().await;

    // Meanwhile the slide changed; nobody repeats that, so it is asked for.
    test.server
        .set(|stand| stand.snapshot = on(json!(["s2", JOY])));
    test.server.events.send(String::new()).unwrap();
    let why = test.lost().await;
    assert!(why.contains("clos"), "{why}");
    assert_eq!(test.next().await, Told::Connected);
    assert_eq!(test.slide().await.text, JOY_TIDY);

    // Nothing arrives, not even that it is alive.
    assert_eq!(test.lost().await, "it went silent");
    assert_eq!(test.next().await, Told::Connected);
    // The same once more: it was there meanwhile, so it is news.
    assert_eq!(test.lost().await, "it went silent");
    assert_eq!(test.next().await, Told::Connected);

    // A message that cannot be understood is not passed over in silence.
    test.server
        .send(json!({ "type": "stage", "snapshot": { "layout": 7 } }));
    let why = test.lost().await;
    assert!(why.contains("cannot be read"), "{why}");
    assert_eq!(test.next().await, Told::Connected);

    // The server is gone: told once, however often it is tried.
    test.tasks[0].abort();
    test.server.events.send(String::new()).unwrap();
    test.lost().await;
    let why = test.lost().await;
    assert!(!why.is_empty());
    tokio::time::sleep(QUICK.last_pause * 6).await;
    assert!(test.told.try_recv().is_err(), "the same reason again");
}

#[tokio::test]
async fn an_address_that_cannot_work_says_why() {
    for (address, wanted) in [
        ("presenter", "http://"),
        ("https://presenter", "http://"),
        ("http://127.0.0.1:1", "refused"),
    ] {
        let (tell, mut told) = mpsc::unbounded_channel();
        let following = follow_with(address, QUICK, |news| tell.send(news).unwrap());
        let news = tokio::select! {
            _ = following => unreachable!(),
            news = told.recv() => news.unwrap(),
        };
        let Told::Lost(why) = news else {
            panic!("{news:?}");
        };
        assert!(why.contains(wanted), "{address}: {why}");
    }
}

#[tokio::test]
async fn a_song_is_read_ahead_by_its_number() {
    let slides = whole(&[("s1", BORN), ("s2", JOY)]);
    let test = Test::serve(Value::Null, Some(slides)).await;
    let reader = Reader::new(&test.address).unwrap();
    let listed = reader.list("NEW LEVEL").await.unwrap();
    let numbers: Vec<_> = listed.iter().map(Listed::number).collect();
    assert_eq!(numbers, [Some(20), Some(20), None, None, None, None]);

    let song = reader.song("NEW LEVEL", 20).await.unwrap();
    assert_eq!((&*song.id, &*song.name), ("p1", "020 Koleda"), "the first");
    assert_eq!(song.library.as_deref(), Some("NEW LEVEL"));
    assert_eq!((song.number, song.pages.len()), (Some(20), 2));
    assert_eq!(song.pages[1].text, JOY_TIDY);

    let error = reader.song("NEW LEVEL", 163).await.unwrap_err();
    assert_eq!(error, "there is no song 163 in the library \"NEW LEVEL\"");
    let error = reader.song("nikde", 20).await.unwrap_err();
    assert_eq!(error, "there is no library \"nikde\"");
    let error = reader.read("p7").await.unwrap_err();
    assert!(error.contains("404"), "{error}");
}
