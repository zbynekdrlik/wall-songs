//! The rules as pure functions, and the way of the news against a small server that answers like
//! AbleSet and Presenter. The texts are public-domain carols.

use super::*;
use crate::sung::Question;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};
use std::sync::Mutex;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use ws_api::prepare::sung::{Ask, Sung, Why};
use ws_rig::ableset::{Song, Words};
use ws_rig::presenter::Page;

const BORN: &str = "Narodil sa Kristus Pán, veseľme sa";
const JOY: &str = "Radujme sa!";

fn file(texts: &[&str]) -> File {
    File::Phrases(texts.iter().map(|text| text.to_string()).collect())
}

fn presentation(number: u16, texts: &[&str]) -> Option<Arc<Presentation>> {
    let page = |text: &&str| Page {
        id: "s".into(),
        text: text.to_string(),
    };
    Some(Arc::new(Presentation {
        id: format!("p{number}"),
        name: format!("{number} Koleda"),
        library: None,
        number: Some(number),
        pages: texts.iter().map(page).collect(),
    }))
}

/// Every song of these tests is in a deck, but not 899.
fn decks() -> Decks {
    let lines = (900..=906).map(|song| format!("{} = {song}\n", song - 894));
    Decks::parse(&lines.collect::<String>()).unwrap()
}

/// The readiness of song 900 with this file and this presentation.
fn of(file: Option<File>, slides: Option<Option<Arc<Presentation>>>) -> Readiness {
    let files = file.map(|file| (900, file)).into_iter().collect();
    let slides = slides.map(|slides| (900, slides)).into_iter().collect();
    readiness(900, &files, &decks(), &slides)
}

fn differs(added: &[&str], missing: &[&str]) -> Readiness {
    let [added, missing] = [added, missing].map(|words| {
        let words = words.iter().map(|word| word.to_string());
        words.collect()
    });
    Readiness::Differs { added, missing }
}

const COMPARED: Readiness = Readiness::Ready { compared: true };
const ALONE: Readiness = Readiness::Ready { compared: false };

#[test]
fn what_would_be_on_the_wall_follows_from_the_file_and_the_slides() {
    let slides = || Some(presentation(900, &["", BORN]));
    let empty = || Some(presentation(900, &["", "…"]));
    let why = "songs/900.toml: x".to_string();
    let broken = Some(File::Broken(why.clone()));
    // Also when the slides would do: somebody has to repair it.
    assert_eq!(of(broken, slides()), Readiness::Broken { why });
    assert_eq!(of(None, None), Readiness::Unknown);
    assert_eq!(of(None, Some(None)), Readiness::Textless);
    assert_eq!(of(None, empty()), Readiness::Textless);
    assert_eq!(of(None, slides()), Readiness::Slides);
    let only_style = || Some(file(&[]));
    assert_eq!(of(only_style(), None), Readiness::Unknown);
    assert_eq!(of(only_style(), Some(None)), Readiness::Textless);
    assert_eq!(of(only_style(), slides()), Readiness::Slides);
    let ours = || Some(file(&[BORN]));
    for nothing in [None, Some(None), empty()] {
        assert_eq!(of(ours(), nothing), ALONE);
    }
    assert_eq!(of(ours(), slides()), COMPARED);
    // Another song says nothing about this one.
    let files = Files::from([(901, file(&[BORN]))]);
    let slides = Slides::from([(901, presentation(901, &[BORN]))]);
    assert_eq!(
        readiness(900, &files, &decks(), &slides),
        Readiness::Unknown
    );
}

#[test]
fn an_animated_text_that_no_note_can_start_is_not_ready() {
    let files = |texts: &[&str]| Files::from([(899, file(texts))]);
    let of = |files: Files, slides: Slides| readiness(899, &files, &decks(), &slides);
    let slides = |texts: &[&str]| Slides::from([(899, presentation(899, texts))]);
    assert_eq!(of(files(&[BORN]), Slides::new()), Readiness::Deckless);
    assert_eq!(of(files(&[BORN]), slides(&[BORN])), Readiness::Deckless);
    assert_eq!(of(files(&[BORN]), slides(&[JOY])), Readiness::Deckless);
    // Presenter shows its slides without a note.
    assert_eq!(of(files(&[]), slides(&[BORN])), Readiness::Slides);
    assert_eq!(of(files(&[]), slides(&[])), Readiness::Textless);
}

#[test]
fn a_text_that_the_slides_start_needs_them() {
    let tuned = |texts: &[&str]| File::Slides(texts.iter().map(|text| text.to_string()).collect());
    let ours = || Some(tuned(&[BORN]));
    assert_eq!(of(ours(), Some(presentation(900, &[BORN]))), COMPARED);
    assert_eq!(of(ours(), None), Readiness::Unknown);
    for nothing in [None, presentation(900, &[""])] {
        assert_eq!(of(ours(), Some(nothing)), Readiness::Textless);
    }
    // Without its deck the note of the song says nothing: the last slide of the song before stays.
    let files = Files::from([(899, tuned(&[BORN]))]);
    let slides = Slides::from([(899, presentation(899, &[BORN]))]);
    let without_deck = readiness(899, &files, &decks(), &slides);
    assert_eq!(without_deck, Readiness::Deckless);
}

#[test]
fn a_slide_is_ready_only_with_a_phrase_that_has_all_of_its_words() {
    let of = |texts: &[&str], slides: &[&str]| {
        let texts = texts.iter().map(|text| text.to_string());
        of(
            Some(File::Slides(texts.collect())),
            Some(presentation(900, slides)),
        )
    };
    assert_eq!(
        of(
            &[BORN, JOY],
            &[JOY, "", "NARODIL SA\nKristus Pán - veseľme sa"]
        ),
        COMPARED
    );
    assert_eq!(of(&[BORN], &[BORN, "Haj"]), differs(&[], &["haj"]));
    assert_eq!(of(&[BORN, "Haj"], &[BORN]), differs(&["haj"], &[]));
    // Somebody has cut a slide in two: neither half moves as the phrase any more.
    let words = ["narodil", "sa", "kristus", "pán", "veseľme"];
    let cut = ["Narodil sa Kristus Pán", "veseľme sa"];
    assert_eq!(of(&[BORN], &cut), differs(&words, &words));
    assert_eq!(
        of(&[JOY], &["Sa radujme"]),
        differs(&["radujme", "sa"], &["sa", "radujme"])
    );
}

#[test]
fn the_words_count_and_not_how_they_are_cut_written_or_repeated() {
    let slides = presentation(900, &["Narodil sa\nKristus Pán!", "Haj, haj. Don’t go"]);
    let of = |texts: &[&str]| of(Some(file(texts)), Some(slides.clone()));
    let same = [
        "NARODIL",
        "sa Kristus",
        "Pa\u{301}n",
        "haj",
        "don't",
        "„GO“",
        "haj-haj",
    ];
    assert_eq!(of(&same), COMPARED);
    let others = ["Narodil sa", "Ježiš Pan", "Haj, dont go", "JEŽIŠ"];
    // In the order in which they come, each once.
    assert_eq!(of(&others), differs(&["ježiš", "pan"], &["kristus", "pán"]));
    let more = ["Narodil sa Kristus Pán, haj, don't go dnes"];
    assert_eq!(of(&more), differs(&["dnes"], &[]));
    let less = ["Narodil sa Kristus Pán, don't go"];
    assert_eq!(of(&less), differs(&[], &["haj"]));
}

/// Presenter answered for every song.
fn answered(slides: Slides) -> Answer {
    let trouble = None;
    Answer { slides, trouble }
}

fn trouble(why: &str) -> Answer {
    Answer {
        slides: Slides::new(),
        trouble: Some(why.into()),
    }
}

fn event(numbers: &[u16]) -> Told {
    let song = |number: &u16| Song {
        number: *number,
        title: "Koleda".into(),
        bpm: Some(127.0),
        passages: vec![],
    };
    Told::Event(ableset::Event {
        songs: numbers.iter().map(song).collect(),
        unknown: vec!["Nová".into()],
    })
}

/// Number and readiness of every song.
fn judged(desk: &Desk) -> Vec<(u16, Readiness)> {
    let songs = desk.told().songs.iter();
    songs.map(|s| (s.number, s.readiness.clone())).collect()
}

#[test]
fn every_news_changes_the_readiness() {
    let mut desk = Desk::default();
    assert_eq!(*desk.told(), Event::default());
    desk.asking();
    assert_eq!(desk.told().state, EventState::Asking);
    desk.files(Files::from([(901, file(&[JOY]))]), decks());
    desk.setlist(event(&[901, 900, 901]));
    let told = desk.told();
    assert_eq!(told.state, EventState::Known);
    assert_eq!(told.unknown, ["Nová"]);
    assert_eq!(
        (&*told.songs[0].title, told.songs[0].bpm),
        ("Koleda", Some(127.0))
    );
    let expected = [(901, ALONE), (900, Readiness::Unknown), (901, ALONE)];
    assert_eq!(judged(&desk), expected);
    assert_eq!(desk.numbers(), [900, 901].into());

    let slides = Slides::from([(900, None), (901, presentation(901, &[JOY]))]);
    assert!(!desk.slides(answered(slides)), "there is no trouble");
    assert_eq!(
        judged(&desk)[..2],
        [(901, COMPARED), (900, Readiness::Textless)]
    );
    desk.files(Files::from([(900, file(&[JOY]))]), decks());
    assert_eq!(judged(&desk)[..2], [(901, Readiness::Slides), (900, ALONE)]);

    // What was known last counts until something is known again.
    desk.setlist(Told::Lost("switched off".into()));
    let off = || trouble("switched off too");
    assert!(desk.slides(off()));
    assert!(!desk.slides(off()), "it is known already");
    let told = desk.told();
    assert_eq!(told.state, EventState::Lost);
    assert_eq!(told.error.as_deref(), Some("switched off"));
    assert_eq!(told.slides_error.as_deref(), Some("switched off too"));
    assert_eq!(judged(&desk)[..2], [(901, Readiness::Slides), (900, ALONE)]);
    desk.setlist(event(&[900, 902]));
    assert!(desk.slides(Answer::default()), "the trouble is over");
    let told = desk.told();
    assert_eq!((&told.error, &told.slides_error), (&None, &None));

    desk.setlist(Told::Untrue("over each other"));
    desk.setlist(event(&[900, 902]));
    assert_eq!(desk.told().words_error.as_deref(), Some("over each other"));
    desk.setlist(Told::Words(Words::new()));
    assert_eq!(desk.told().words_error, None);
    assert_eq!(judged(&desk), [(900, ALONE), (902, Readiness::Unknown)]);
}

#[test]
fn what_presenter_does_not_say_is_as_it_was_known_last() {
    let mut desk = Desk::default();
    desk.files(Files::new(), decks());
    desk.setlist(event(&[900, 901, 902]));
    desk.slides(answered(Slides::from([(900, presentation(900, &[JOY]))])));
    let slides = Slides::from([(902, presentation(902, &[JOY]))]);
    let trouble = Some("x".to_string());
    assert!(desk.slides(Answer { slides, trouble }));
    let expected = [
        (900, Readiness::Slides),
        (901, Readiness::Unknown),
        (902, Readiness::Slides),
    ];
    assert_eq!(judged(&desk), expected);
    assert_eq!(desk.ahead().len(), 2);
}

#[test]
fn the_slides_of_every_song_without_an_animated_text_are_prepared() {
    let mut desk = Desk::default();
    desk.setlist(event(&[904, 900, 901, 902, 903, 900, 905]));
    let slides = Slides::from([(904, presentation(904, &[JOY]))]);
    desk.slides(answered(slides));
    // The files may have a text for it: they were not read yet.
    assert_eq!(desk.ahead(), []);
    assert_eq!(judged(&desk)[0], (904, Readiness::Unknown));
    desk.files(
        Files::from([
            (900, file(&[])),
            (901, file(&[JOY])),
            (902, File::Broken("x".into())),
            (905, File::Slides(vec![JOY.into()])),
        ]),
        decks(),
    );
    let numbers = [900, 901, 902, 904, 905, 906];
    let slides = numbers.map(|number| (number, presentation(number, &[JOY])));
    desk.slides(answered(slides.into_iter().chain([(903, None)]).collect()));
    let ahead = desk.ahead();
    // 900 is played twice, 903 has no slides, 906 is not in the event.
    let numbers: Vec<_> = ahead.iter().map(|text| text.number.unwrap()).collect();
    assert_eq!(numbers, [900, 902, 904, 905]);
}

/// The site as the test wants it: the names of the setlist, the presentations of the library by
/// name, and how often one was read.
#[derive(Default)]
struct Site {
    setlist: Vec<&'static str>,
    library: Vec<(&'static str, &'static str)>,
    presenter_is_off: bool,
    /// The places of the presentations in the library that cannot be read.
    broken: Vec<usize>,
    reads: u32,
    /// Where it plays: an entry of the setlist has 1000 beats.
    song_time: f64,
}

type Shared = Arc<Mutex<Site>>;

async fn transport(State(site): State<Shared>) -> Json<Value> {
    let time = site.lock().unwrap().song_time;
    Json(json!({ "songTime": time, "tempo": 0.001, "isPlaying": true }))
}

async fn setlist(State(site): State<Shared>) -> Json<Value> {
    let site = site.lock().unwrap();
    let entry = |(i, name): (usize, &&str)| {
        json!({ "meta": { "raw": name, "name": name }, "time": 1000 * i,
                "internalMeta": { "skipped": false } })
    };
    let begin = ["MODE GO LIVE 1 !!!"];
    let names = begin.iter().chain(&site.setlist);
    let songs: Vec<Value> = names.enumerate().map(entry).collect();
    Json(json!({ "songs": songs }))
}

async fn summary(State(site): State<Shared>) -> Result<Json<Value>, StatusCode> {
    let site = site.lock().unwrap();
    if site.presenter_is_off {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let songs = site.library.iter().enumerate();
    let songs: Vec<Value> = songs
        .map(|(i, (name, _))| json!({ "id": i.to_string(), "name": name }))
        .collect();
    let other = json!([{ "id": "x", "name": "902 Iná knižnica" }]);
    Ok(Json(json!([
        { "id": "a", "name": "INÁ", "presentations": other },
        { "id": "b", "name": "TEST", "presentations": songs },
    ])))
}

async fn whole(
    State(site): State<Shared>,
    Path(id): Path<usize>,
) -> Result<Json<Value>, StatusCode> {
    let mut site = site.lock().unwrap();
    site.reads += 1;
    if site.broken.contains(&id) {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let (name, text) = site.library[id];
    let slide = json!({ "id": "s", "content": { "main": { "value": text } } });
    Ok(Json(json!({
        "libraryName": "TEST",
        "presentation": { "id": id.to_string(), "name": name, "slides": [slide] },
    })))
}

struct Followed {
    site: Shared,
    board: Arc<Board>,
    ahead: UnboundedReceiver<Vec<Arc<Presentation>>>,
    place: UnboundedReceiver<Input>,
}

impl Followed {
    /// Follows a site with this setlist and this library.
    async fn start(site: Site, presenter: bool) -> Followed {
        let site = Arc::new(Mutex::new(site));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let router = axum::Router::new()
            .route("/api/setlist", get(setlist))
            .route("/api/global/status", get(transport))
            .route("/libraries/summary", get(summary))
            .route("/presentations/{id}", get(whole))
            .with_state(site.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let board = Arc::new(Board::default());
        let (tell, ahead) = unbounded_channel();
        let (tell_place, place) = unbounded_channel();
        let told = board.clone();
        tokio::spawn(async move {
            let settings = PresenterConfig {
                url: presenter.then(|| url.clone()),
                library: "TEST".into(),
            };
            let every = Duration::from_millis(20);
            let tell = |texts| tell.send(texts).unwrap();
            let place = |place| tell_place.send(place).unwrap();
            follow_both(&url, &settings, every, &told, tell, place, |_| {}).await
        });
        Followed {
            site,
            board,
            ahead,
            place,
        }
    }

    fn set(&self, change: impl FnOnce(&mut Site)) {
        change(&mut self.site.lock().unwrap());
    }

    async fn until(&self, reached: impl Fn(&Event) -> bool) -> Event {
        let end = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let told = self.board.status().event;
            if reached(&told) {
                return told;
            }
            assert!(std::time::Instant::now() < end, "still {told:?}");
            sleep(Duration::from_millis(5)).await;
        }
    }

    /// The next set of texts to prepare, by the names and what is on the slides.
    async fn next(&mut self) -> Vec<(String, String)> {
        let texts = tokio::time::timeout(Duration::from_secs(20), self.ahead.recv());
        let texts = texts.await.expect("nothing to prepare").unwrap();
        let texts = texts.iter();
        texts
            .map(|text| (text.name.clone(), text.pages[0].text.clone()))
            .collect()
    }
}

fn text(name: &str, text: &str) -> (String, String) {
    (name.into(), text.into())
}

#[tokio::test]
async fn the_texts_of_the_event_are_told_and_again_when_they_are_corrected() {
    let site = Site {
        setlist: vec!["901 Druhá", "900 Koleda {A 127 4/4}", "902 Tretia", "903 X"],
        library: vec![
            ("900 Koleda", JOY),
            ("901 Druhá", BORN),
            ("901 Znova", JOY),
            ("903 X", JOY),
        ],
        ..Site::default()
    };
    let mut followed = Followed::start(site, true).await;
    let ours = Files::from([(901, file(&[BORN])), (903, file(&[JOY]))]);
    followed.board.event(|event| event.files(ours, decks()));
    let known = |event: &Event| {
        event
            .songs
            .iter()
            .all(|s| s.readiness != Readiness::Unknown)
    };
    let told = followed.until(|e| !e.songs.is_empty() && known(e)).await;
    let readiness: Vec<_> = told.songs.into_iter().map(|song| song.readiness).collect();
    // The first 901 counts, and 902 of another library is another song.
    assert_eq!(
        readiness,
        [COMPARED, Readiness::Slides, Readiness::Textless, COMPARED]
    );
    assert_eq!(told.slides_error, None);
    assert_eq!(followed.next().await, [text("900 Koleda", JOY)]);

    // Nothing is told while nothing changes, however often it is looked at.
    let reads = followed.site.lock().unwrap().reads;
    while followed.site.lock().unwrap().reads < reads + 6 {
        sleep(Duration::from_millis(5)).await;
    }
    assert!(followed.ahead.try_recv().is_err());
    followed.set(|site| site.library[0].1 = "Veseľme sa!");
    assert_eq!(followed.next().await, [text("900 Koleda", "Veseľme sa!")]);

    // A Presenter that is gone takes nothing away.
    followed.set(|site| site.presenter_is_off = true);
    let told = followed.until(|event| event.slides_error.is_some()).await;
    assert!(told.slides_error.unwrap().contains("502"));
    assert_eq!(told.songs[1].readiness, Readiness::Slides);
    assert!(followed.ahead.try_recv().is_err());
    followed.set(|site| site.presenter_is_off = false);
    followed.until(|event| event.slides_error.is_none()).await;

    // Broken ones stay as they were, and a correction of another one is still seen.
    followed.set(|site| site.broken = vec![1, 3]);
    let told = followed.until(|event| event.slides_error.is_some()).await;
    let why = told.slides_error.unwrap();
    assert!(
        why.starts_with("song 901, 903: ") && why.contains("500"),
        "{why}"
    );
    assert_eq!(told.songs[0].readiness, COMPARED);
    followed.set(|site| site.library[0].1 = JOY);
    assert_eq!(followed.next().await, [text("900 Koleda", JOY)]);

    // The file gets its own text: the slides are not needed any more.
    let ours = Files::from([
        (900, file(&[JOY])),
        (901, file(&[BORN])),
        (903, file(&[JOY])),
    ]);
    followed.board.event(|event| event.files(ours, decks()));
    assert_eq!(followed.next().await, []);
}

#[tokio::test]
async fn without_presenter_the_event_is_still_known() {
    let site = Site {
        setlist: vec!["900 Koleda"],
        ..Site::default()
    };
    let mut followed = Followed::start(site, false).await;
    followed
        .board
        .event(|event| event.files(Files::new(), decks()));
    // Without its address nothing comes from there: the song has no text at all.
    let textless = |event: &Event| {
        let mut songs = event.songs.iter();
        songs.any(|song| song.readiness == Readiness::Textless)
    };
    let told = followed.until(textless).await;
    assert_eq!(told.state, EventState::Known);
    let why = "config.toml has no address of Presenter, it is read at the start";
    assert_eq!(told.slides_error.as_deref(), Some(why));
    assert!(followed.ahead.try_recv().is_err());
}

#[tokio::test]
async fn a_new_event_is_read_at_once() {
    let site = Site {
        setlist: vec![],
        library: vec![("900 Koleda", JOY)],
        ..Site::default()
    };
    let site = Arc::new(Mutex::new(site));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = axum::Router::new()
        .route("/libraries/summary", get(summary))
        .route("/presentations/{id}", get(whole))
        .with_state(site);
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let board = Arc::new(Board::default());
    board.event(|desk| desk.files(Files::new(), decks()));
    let (changed, event_changed) = watch::channel(());
    let (tell, mut ahead) = unbounded_channel();
    let told = board.clone();
    tokio::spawn(async move {
        let settings = PresenterConfig {
            url: Some(url),
            library: "TEST".into(),
        };
        // Nobody waits this long here.
        let every = Duration::from_secs(3600);
        let tell = |texts| tell.send(texts).unwrap();
        follow_slides(&settings, every, &told, event_changed, tell).await
    });
    sleep(Duration::from_millis(100)).await;
    assert!(ahead.try_recv().is_err(), "there is no event yet");
    board.event(|desk| desk.setlist(event(&[900])));
    changed.send_replace(());
    let texts = tokio::time::timeout(Duration::from_secs(20), ahead.recv());
    assert_eq!(texts.await.unwrap().unwrap()[0].name, "900 Koleda");
}

#[tokio::test]
async fn the_place_in_a_song_goes_to_the_drawing_and_not_to_the_event() {
    let site = Site {
        setlist: vec!["900 a", "901 b"],
        ..Site::default()
    };
    let mut followed = Followed::start(site, false).await;
    let known = followed.until(|event| event.songs.len() == 2).await;
    followed.set(|site| site.song_time = 2040.0);
    // Before that it may be told that nothing plays.
    let place = async {
        loop {
            if let Input::Place(Some(place)) = followed.place.recv().await.unwrap() {
                break place;
            }
        }
    };
    let place = tokio::time::timeout(Duration::from_secs(20), place).await;
    let place = place.unwrap();
    assert_eq!((place.song, place.beat.round()), (901, 40.0));
    // Nobody listens to a recording meanwhile.
    let nothing = Question {
        network: "/nowhere".into(),
        sound: Vec::new(),
        lines: Vec::new(),
    };
    let asked = (Ask::default(), nothing);
    let singing = &followed.board.singing;
    let begun = singing.begin("/nowhere".as_ref(), 901, asked, |_| Err(Why::Silent));
    assert_eq!(begun, Ok(Sung::Failed(Why::Playing)));
    assert_eq!(followed.board.status().event, known);
    let at = |plays| At {
        song: Some(901),
        plays,
    };
    assert_eq!(followed.board.place(|at| *at), at(true));
    // It stands on what is no song.
    followed.set(|site| site.song_time = 40.0);
    let end = tokio::time::Instant::now() + Duration::from_secs(20);
    while followed.board.place(|at| at.plays) {
        assert!(tokio::time::Instant::now() < end, "it still plays");
        sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(followed.board.place(|at| *at), at(false));
}
