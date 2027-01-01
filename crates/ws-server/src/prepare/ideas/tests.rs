use super::motions::{Id, Wanted, alike, placed};
use super::*;
use crate::prepare::tests::{SONG, beats, draft, root, shared};
use crate::prepare::version;
use crate::testing::Folder;
use axum::Router;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use std::sync::Mutex;
use tokio::net::TcpListener;
use ws_api::prepare::ideas::Made;
use ws_api::prepare::{Change, Track as Named, Used};
use wstack_https::Token;

mod behind;
mod dynamics;
mod look;

/// What the AI was asked.
type Seen = Arc<Mutex<Vec<Value>>>;

/// An AI on the loopback that always answers the same, and the key and the address of it.
async fn answers(root: &Folder, status: u16, text: &str) -> Seen {
    let seen = Seen::default();
    let message = json!({ "choices": [{ "message": { "content": text } }] }).to_string();
    let status = StatusCode::from_u16(status).unwrap();
    let hears = seen.clone();
    let hear = async move |body: String| {
        hears
            .lock()
            .unwrap()
            .push(serde_json::from_str(&body).unwrap());
        (status, message)
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new().route("/chat/completions", post(hear));
    tokio::spawn(async move { axum::serve(listener, router).await });
    root.write("config.toml", &format!("[ai]\naddress = {address:?}"));
    let key = Token::parse(&"k".repeat(24)).unwrap();
    crate::secrets::keep_ai_key(&root.0, &key).unwrap();
    seen
}

fn wish(phrases: &[Id]) -> Wish {
    Wish {
        draft: draft(&version(SONG), Vec::new()),
        about: About::Phrases(phrases.to_vec()),
        words: "pokojnejšie".into(),
    }
}

async fn ask_for(shared: &Shared, wish: Wish) -> Result<Vec<Idea>, Refused> {
    let answered = ideas(State(shared.clone()), Path(900), Json(wish)).await;
    answered.map(|Json(ideas)| ideas.ideas)
}

fn group(phrases: &[&str], motions: &[(&str, f64)]) -> Value {
    let motion = motions.iter().map(
        |(name, strength)| json!({ "use": name, "strength": strength, "speed": 1, "delay": 0 }),
    );
    let motion: Vec<_> = motion.collect();
    json!({ "phrases": phrases, "motion": motion })
}

fn one(name: &str, groups: &[Value]) -> Value {
    json!({ "name": name, "why": "Prečo.", "groups": groups })
}

/// An answer with these drafts.
fn answer(drafts: &[Value]) -> String {
    let drafts = DRAFTS.iter().zip(drafts);
    let drafts = drafts.map(|(name, draft)| ((*name).to_string(), draft.clone()));
    Value::Object(drafts.collect()).to_string()
}

const FIRST: Id = (Named::Main, 1);
const THIRD: Id = (Named::Main, 3);
const SECOND: Id = (Named::Second, 1);

fn changes(idea: &Idea) -> &[Change] {
    match &idea.made {
        Made::Motions(changes) => changes,
        other => panic!("{other:?}"),
    }
}

/// Motions of a change: the place in the file, the name and the strength.
fn moves(change: &Change) -> Vec<(Option<usize>, &str, f32)> {
    let motion = change.motion.as_ref().unwrap().iter();
    motion
        .map(|used| (used.was, &*used.name, used.strength))
        .collect()
}

#[test]
fn what_an_ai_writes_is_made_to_fit_the_timeline() {
    let wanted = |strength, speed, delay| Wanted {
        name: "land".into(),
        strength,
        speed,
        delay,
    };
    let made = |strength, speed, delay| {
        let made = placed(&[], &[], &[&wanted(strength, speed, delay)]).remove(0);
        (made.strength, made.speed, made.delay)
    };
    assert_eq!(made(0.333, 1.126, 1.3), (0.33, 1.13, 1.25));
    assert_eq!(made(9.0, 99.0, 99.0), (2.0, 10.0, 32.0));
    assert_eq!(made(-1.0, 0.0, -1.0), (0.0, 0.1, 0.0));
}

#[test]
fn an_echo_stays_an_echo_and_a_phrase_does_not_get_too_much() {
    let has = |was: usize, delay| Used {
        was: Some(was),
        name: "land".into(),
        strength: 1.0,
        speed: 1.0,
        delay,
    };
    let there = [has(0, 0.0), has(1, 1.3)];
    let wanted = |name: &str, delay| Wanted {
        name: name.into(),
        strength: 1.0,
        speed: 1.0,
        delay,
    };
    let made = |wanted: &[Wanted]| -> Vec<(Option<usize>, f64)> {
        let wanted: Vec<&Wanted> = wanted.iter().collect();
        let made = placed(&there, &there, &wanted);
        made.iter().map(|one| (one.was, one.delay)).collect()
    };
    let echo = || wanted("land", 1.3);
    assert_eq!(made(&[echo()]), [(Some(1), 1.3)]);
    let both = [(Some(0), 0.0), (Some(1), 1.3)];
    assert_eq!(made(&[echo(), wanted("land", 0.0)]), both);
    assert_eq!(made(&[echo(), wanted("land", 0.0), echo()]), both);
    let many: Vec<Wanted> = (0..9).map(|n| wanted(&format!("m{n}"), 0.0)).collect();
    assert_eq!(made(&many).len(), 6);
    let long: Vec<Used> = (0..8).map(|was| has(was, was as f64)).collect();
    let same: Vec<Wanted> = (0..8).map(|n| wanted("land", f64::from(n))).collect();
    let same: Vec<&Wanted> = same.iter().collect();
    assert_eq!(placed(&long, &long, &same), long);
}

#[test]
fn only_what_one_would_see_is_a_change() {
    let one = |name: &str, strength, speed, delay| Used {
        was: None,
        name: name.into(),
        strength,
        speed,
        delay,
    };
    let has = [one("land", 0.5, 1.0, 0.25)];
    assert!(alike(&[one("land", 0.501, 1.001, 0.251)], &has));
    for other in [
        one("pop", 0.5, 1.0, 0.25),
        one("land", 0.52, 1.0, 0.25),
        one("land", 0.5, 1.02, 0.25),
        one("land", 0.5, 1.0, 0.27),
    ] {
        assert!(!alike(std::slice::from_ref(&other), &has), "{other:?}");
    }
    assert!(!alike(&[], &has) && !alike(&has, &[]));
}

#[tokio::test]
async fn a_draft_keeps_what_the_file_knows_and_can_be_saved() {
    let (root, bench) = root("ideas-good");
    let (shared, _) = shared(bench);
    let quiet = one(
        "Tiché svetlo",
        &[
            // `leave` is in the file already, after `land`.
            group(&["main 3"], &[("settle", 1.0), ("leave", 0.5)]),
            group(&["main 1", "second 1"], &[("focus", 1.0)]),
        ],
    );
    let seen = answers(&root, 200, &answer(&[quiet])).await;
    let ideas = ask_for(&shared, wish(&[])).await.unwrap();
    let [idea] = &ideas[..] else {
        panic!("{ideas:?}");
    };
    assert_eq!((&*idea.name, &*idea.why), ("Tiché svetlo", "Prečo."));
    let changed: Vec<_> = changes(idea)
        .iter()
        .map(|one| (one.track, one.number))
        .collect();
    assert_eq!(changed, [THIRD, FIRST, SECOND]);
    let third = moves(&changes(idea)[0]);
    assert_eq!(third, [(Some(1), "leave", 0.5), (None, "settle", 1.0)]);
    let untouched = changes(idea)
        .iter()
        .all(|one| one.text.is_none() && one.beats.is_none());
    assert!(untouched, "only motions: {idea:?}");
    let draft = draft(&version(SONG), changes(idea).to_vec());
    let library = shared.bench.open().unwrap().1;
    let text = super::super::changed(&shared.bench, &library, 900, &draft).unwrap();
    let song = parse(&text).unwrap();
    let names = |place: usize| {
        let uses = song.main[place].motion.as_ref().unwrap().0.iter();
        uses.map(|used| used.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(0), ["focus"]);
    assert_eq!(names(1), ["leave", "settle"]);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["user"], "song_motions");
}

#[tokio::test]
async fn the_ai_gets_the_song_as_it_is_on_the_page_and_the_form_of_an_answer() {
    let (root, bench) = root("ideas-asked");
    let (shared, _) = shared(bench);
    let seen = answers(&root, 200, "{}").await;
    let mut wish = wish(&[THIRD]);
    wish.words = "  tvrdšie  ".into();
    let mut changes = beats(3, 6.0);
    changes[0].sung = Some(vec![0.5, 1.0]);
    wish.draft = draft(&version(SONG), changes);
    let refused = ask_for(&shared, wish).await.unwrap_err();
    assert_eq!(refused, Refused::Silent(Silent::Nothing), "no drafts in it");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0]["user"], "phrase_motions");
    let said = |place: usize| seen[0]["messages"][place]["content"].as_str().unwrap();
    assert!(said(0).contains("| Tender or holy"), "{}", said(0));
    let table = said(0).split_once("\n\n| Words | Motions |\n|---|---|\n");
    let (_, rows) = table.expect("the table whole");
    assert!(rows.lines().all(|row| row.starts_with("| ")), "{rows}");
    let text = said(1);
    assert!(text.contains("\"Koleda\", 120 beats a minute"), "{text}");
    assert!(text.contains("- `land` (comes, strong): "), "{text}");
    let has = json!([
        { "use": "land", "strength": 1.0, "speed": 2.0, "delay": 0.0 },
        { "use": "leave", "strength": 1.0, "speed": 1.0, "delay": 0.0 },
    ]);
    let third = format!("- main 3, 6 beats, words timed: \"Radujme sa!\" {has}\n");
    assert!(text.contains(&third), "{third} in {text}");
    assert!(
        text.contains("- second 1, 4 beats: \"Veseľme sa!\" []"),
        "{text}"
    );
    assert!(
        text.ends_with("about main 3. The wish: \"tvrdšie\""),
        "{text}"
    );
    let form = &seen[0]["response_format"]["json_schema"]["schema"];
    // None of the three can be left out.
    assert_eq!(form["required"], json!(DRAFTS));
    assert_eq!(form["properties"]["first"], form["properties"]["third"]);
    let group = &form["properties"]["second"]["properties"]["groups"]["items"];
    let phrases = &group["properties"]["phrases"]["items"]["enum"];
    assert_eq!(phrases, &json!(["main 3"]));
    let motion = &group["properties"]["motion"]["items"];
    let names = motion["properties"]["use"]["enum"].as_array().unwrap();
    assert!(names.contains(&json!("mine")) && names.contains(&json!("land")));
    assert_eq!(motion["required"].as_array().unwrap().len(), 4);
    assert_eq!(motion["additionalProperties"], false);
}

#[tokio::test]
async fn what_the_song_cannot_use_is_left_out_of_a_draft() {
    let (root, bench) = root("ideas-odd");
    let (shared, _) = shared(bench);
    let drafts = [
        // Neither the phrase nor the motion is known, one motion is there twice, and the first
        // group of a phrase counts.
        one(
            &"Dlhé meno ".repeat(9),
            &[
                group(
                    &["main 3", "main 7", "main 1"],
                    &[("nowhere", 1.0), ("rise", 9.0), ("rise", 1.0)],
                ),
                group(&["main 3"], &[("slam", 1.0)]),
            ],
        ),
        // Nothing is left of these two.
        one("Nič", &[group(&["main 3"], &[("nowhere", 1.0)])]),
        one(
            "To isté",
            &[json!({
                "phrases": ["main 3"],
                "motion": [
                    { "use": "land", "strength": 1, "speed": 2, "delay": 0 },
                    { "use": "leave", "strength": 1, "speed": 1, "delay": 0 },
                ],
            })],
        ),
    ];
    answers(&root, 200, &answer(&drafts)).await;
    let ideas = ask_for(&shared, wish(&[THIRD])).await.unwrap();
    let [idea] = &ideas[..] else {
        panic!("{ideas:?}");
    };
    assert_eq!(idea.name.chars().count(), NAME, "{}", idea.name);
    let [change] = changes(idea) else {
        panic!("{idea:?}");
    };
    assert_eq!((change.track, change.number), THIRD);
    assert_eq!(moves(change), [(None, "rise", 2.0)]);
}

/// The page shows beats and hundredths; the file knows more, and the AI only says it again.
#[tokio::test]
async fn what_an_ai_leaves_as_it_was_stays_so_in_the_file() {
    let (root, bench) = root("ideas-kept");
    let has = "{ use = \"land\", strength = 2.5, delay = { second = 0.1 } }, \
               { use = \"land\", strength = 0.5, delay = { beat = 1.3 } }";
    let text = SONG.replace("{ use = \"land\", speed = 2 }, \"leave\"", has);
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let land = |strength: f64, delay: f64| json!({ "use": "land", "strength": strength, "speed": 1, "delay": delay });
    let more = json!({ "use": "breathe", "strength": 1, "speed": 1, "delay": 0 });
    let motion = [land(2.5, 0.2), land(0.5, 1.3), more];
    let group = json!({ "phrases": ["main 3"], "motion": motion });
    answers(&root, 200, &answer(&[one("Dych", &[group])])).await;
    let mut wish = wish(&[THIRD]);
    wish.draft.version = version(&text);
    let ideas = ask_for(&shared, wish).await.unwrap();
    let draft = draft(&version(&text), changes(&ideas[0]).to_vec());
    let library = shared.bench.open().unwrap().1;
    let saved = super::super::changed(&shared.bench, &library, 900, &draft).unwrap();
    assert!(
        saved.contains(&format!("motion = [{has}, \"breathe\"]")),
        "{saved}"
    );
}

#[tokio::test]
async fn a_phrase_that_only_the_file_can_change_stays_out() {
    let (root, bench) = root("ideas-elsewhere");
    let text = SONG.replace("motion = []", "[second.motion]\nuse = \"rise\"");
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let both = group(&["main 1", "second 1"], &[("focus", 1.0)]);
    answers(&root, 200, &answer(&[one("Jemne", &[both])])).await;
    let mut wish = wish(&[]);
    wish.draft.version = version(&text);
    let ideas = ask_for(&shared, wish).await.unwrap();
    let changed: Vec<_> = changes(&ideas[0]).iter().map(|one| one.track).collect();
    assert_eq!(changed, [Named::Main]);
}

#[tokio::test]
async fn why_there_are_no_drafts_is_told() {
    let (root, bench) = root("ideas-silent");
    let (shared, _) = shared(bench);
    let silent = async |wish: Wish| match ask_for(&shared, wish).await {
        Err(Refused::Silent(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(silent(wish(&[])).await, Silent::Key, "there is none");
    assert!(shared.bench.ai().is_none());
    for (status, text, why) in [
        (401, "", Silent::Key),
        (402, "", Silent::Credit),
        (429, "", Silent::Busy),
        (503, "", Silent::Away),
        (200, "Nech sa páči.", Silent::Nothing),
        (200, "{\"drafts\":[]}", Silent::Nothing),
    ] {
        answers(&root, status, text).await;
        assert!(shared.bench.ai().is_some());
        assert_eq!(silent(wish(&[])).await, why, "{status} {text}");
    }
    let seen = answers(&root, 200, "{}").await;
    let turn = shared.asking.lock().await;
    assert_eq!(silent(wish(&[])).await, Silent::Busy);
    drop(turn);
    // These are not worth a question.
    for (words, phrases) in [
        (" ".to_string(), vec![]),
        ("a".repeat(WORDS + 1), vec![]),
        ("tichšie".to_string(), vec![(Named::Second, 3)]),
    ] {
        let mut wish = wish(&phrases);
        wish.words = words;
        let refused = ask_for(&shared, wish).await.unwrap_err();
        assert!(matches!(refused, Refused::Change(_)), "{refused:?}");
    }
    let mut old = wish(&[]);
    old.draft.version = "older".into();
    assert_eq!(ask_for(&shared, old).await.unwrap_err(), Refused::Stale);
    assert_eq!(seen.lock().unwrap().len(), 0);

    let told = Refused::Silent(Silent::Credit).into_response();
    assert_eq!(told.status(), StatusCode::FAILED_DEPENDENCY);
    let header = told.headers()[ws_api::prepare::ideas::SILENT].to_str();
    assert_eq!(header.unwrap(), "\"credit\"");
}
