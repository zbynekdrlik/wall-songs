//! With a root folder of its own and without a graphics card. The texts are public-domain carols.

use super::*;
use crate::event::Answer;
use crate::testing::Folder;
use serde_json::json;
use std::sync::Mutex;
use ws_api::prepare::{Block, Change};
use ws_rig::ableset;
use ws_rig::presenter::{Page, Presentation};

pub(super) const SONG: &str = r#"
number = 900
title = "Koleda"
bpm = 120
motion = ["rise", { use = "pulse", strength = 0.5, delay = { second = 0.5 } }]
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
[[main]]
number = 3
text = "Radujme sa!"
beats = 8
motion = [{ use = "land", speed = 2 }, "leave"]
[[main.whole]]
set = "glow"
keys = [{ beat = 1, to = 0 }, { beat = 3, to = 1 }]
[[second]]
number = 1
text = "Veseľme sa!"
beats = 4
motion = []
[motions.mine]
about = "It shines."
"#;

pub(super) fn root(name: &str) -> (Folder, Bench) {
    let root = Folder::new(&format!("prepare-{name}"));
    root.write("songs/900.toml", SONG);
    let bench = Bench::new(root.0.clone());
    (root, bench)
}

/// With what arrived in the queue of the notes.
pub(super) fn shared(bench: Bench) -> (Shared, Arc<Mutex<Vec<Input>>>) {
    let arrived = Arc::new(Mutex::new(Vec::new()));
    let queue = arrived.clone();
    let inlet: Inlet = Arc::new(move |one: Arrived| queue.lock().unwrap().push(one.input));
    let (board, bench) = (Arc::new(Board::default()), Arc::new(bench));
    let shared = Shared {
        board,
        bench,
        inlet,
        asking: Arc::default(),
    };
    (shared, arrived)
}

pub(super) fn beats(number: u16, beats: f64) -> Vec<Change> {
    vec![Change {
        number,
        beats: Some(beats),
        ..Change::default()
    }]
}

pub(super) fn draft(version: &str, changes: Vec<Change>) -> Draft {
    Draft {
        version: version.into(),
        before: false,
        changes,
        backgrounds: None,
        parts: None,
        course: None,
        look: None,
        seen: None,
    }
}

#[test]
fn a_song_is_told_in_beats_with_all_that_can_be_changed() {
    let (root, bench) = root("told");
    let song = told(&bench, 900, false).unwrap();
    assert_eq!(
        (song.number, &*song.title, song.bpm),
        (900, "Koleda", 120.0)
    );
    assert_eq!((song.version, song.has_before), (version(SONG), false));
    let all = song.phrases.iter();
    let all: Vec<_> = all
        .map(|one| (one.track, one.number, &*one.text, one.beats, one.usual))
        .collect();
    let expected = [
        (api::Track::Main, 1, "Narodil sa Kristus Pán", None, true),
        (api::Track::Main, 3, "Radujme sa!", Some(8.0), false),
        (api::Track::Second, 1, "Veseľme sa!", Some(4.0), false),
    ];
    assert_eq!(all, expected);

    let used = |was, name: &str, strength, speed, delay| Used {
        was: Some(was),
        name: name.into(),
        strength,
        speed,
        delay,
    };
    // Half a second is one beat.
    let usual = [
        used(0, "rise", 1.0, 1.0, 0.0),
        used(1, "pulse", 0.5, 1.0, 1.0),
    ];
    assert_eq!(song.phrases[0].motion, usual);
    let own = [
        used(0, "land", 1.0, 2.0, 0.0),
        used(1, "leave", 1.0, 1.0, 0.0),
    ];
    assert_eq!(song.phrases[1].motion, own);
    assert_eq!(song.phrases[2].motion, []);

    let shape = &song.phrases[1].shape;
    assert_eq!((shape.length, shape.blocks.len()), (8.0, 2));
    let [Some(land), Some(leave)] = &shape.blocks[..] else {
        panic!("{shape:?}");
    };
    assert_eq!(
        (land.kind, land.shifts, land.from),
        (Kind::Comes, true, 0.0)
    );
    assert!(land.to > 0.0 && land.to < 4.0, "{land:?}");
    assert_eq!((leave.kind, leave.shifts), (Kind::Leaves, false));
    assert!(leave.from > 6.0 && leave.to == 8.0, "{leave:?}");
    let own = Block {
        from: 1.0,
        to: 3.0,
        kind: Kind::Comes,
        shifts: true,
    };
    assert_eq!(shape.own, Some(own));
    let first = &song.phrases[0].shape;
    assert_eq!(first.own, None);
    // Without a length of its own it has the one that a phrase alone has.
    let alone = parse(SONG).unwrap().main[0].seconds_alone(120.0);
    assert_eq!(first.length, alone * 2.0);
    assert_eq!(first.blocks[1].unwrap().kind, Kind::Lasts);

    let about = |name: &str| song.motions.iter().find(|motion| motion.name == name);
    let land = about("land").unwrap();
    assert_eq!((&*land.label, land.feel), ("Dopad", Some(Feel::Strong)));
    assert!(land.about.contains("dopadnú"), "{}", land.about);
    assert_eq!(land.kind, Some(Kind::Comes));
    // What the song calls its own has its name and the words of its file.
    let mine = Motion {
        name: "mine".into(),
        label: "mine".into(),
        about: "It shines.".into(),
        feel: None,
        kind: None,
        sung: false,
    };
    assert_eq!(about("mine"), Some(&mine));
    assert!(song.motions.is_sorted_by(|a, b| a.name < b.name));

    // Both tracks take turns in one place, unless the file says otherwise.
    assert!(!song.second_below && !song.by_slides);
    let below = "bpm = 120\nsecond_place = \"below\"";
    root.write("songs/900.toml", &SONG.replacen("bpm = 120", below, 1));
    assert!(told(&bench, 900, false).unwrap().second_below);
}

#[test]
fn a_song_that_is_not_there_or_broken_is_told() {
    let (root, bench) = root("missing");
    let refused = told(&bench, 901, false).unwrap_err();
    assert_eq!(
        refused,
        Refused::Missing("there is no file of song 901".into())
    );
    let before = told(&bench, 900, true).unwrap_err();
    assert!(matches!(before, Refused::Change(_)), "{before:?}");
    let wrong = SONG.replace("motion = []", "motion = \"nowhere\"");
    root.write("songs/900.toml", &wrong);
    let Err(Refused::Change(why)) = told(&bench, 900, false) else {
        panic!("it is not told");
    };
    assert!(why.to_string().contains("nowhere"), "{why}");
}

#[test]
fn a_film_while_it_is_off_is_told_apart_from_a_mistake() {
    let (_root, bench) = root("off");
    bench.switch(ws_api::PowerState::Off);
    let of = |number| Phrase {
        song: 900,
        draft: None,
        track: Track::Main,
        number,
        beat: None,
        behind: Behind::default(),
    };
    let refused = |number| {
        Refused::from(
            bench
                .film(&of(number), None, false, bench.turn(false))
                .unwrap_err(),
        )
    };
    assert_eq!(refused(1), Refused::Off);
    assert!(matches!(refused(2), Refused::Change(_)));
    let answer = Refused::Off.into_response();
    assert_eq!(answer.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn a_change_is_made_only_on_the_version_that_is_on_the_page() {
    let (root, bench) = root("changed");
    let library = bench.open().unwrap().1;
    let changed = |draft: &Draft| changed(&bench, &library, 900, draft);
    let now = version(SONG);
    assert_eq!(changed(&draft(&now, vec![])).unwrap(), SONG);
    let longer = changed(&draft(&now, beats(3, 6.0))).unwrap();
    assert_eq!(longer, SONG.replace("beats = 8", "beats = 6"));
    assert_eq!(changed(&draft("other", vec![])), Err(Refused::Stale));
    let nowhere = changed(&draft(&now, beats(2, 6.0))).unwrap_err();
    assert_eq!(
        nowhere,
        String::from("song 900 has no main phrase 2").into()
    );

    // The version before is changed the same way, but it still depends on what is there now.
    let newer = SONG.replace("Koleda", "Nová");
    bench.write(&newer).unwrap();
    assert_eq!(changed(&draft(&now, vec![])), Err(Refused::Stale));
    let before = Draft {
        before: true,
        ..draft(&version(&newer), beats(3, 6.0))
    };
    assert_eq!(changed(&before).unwrap(), longer);
    let song = told(&bench, 900, true).unwrap();
    assert_eq!((&*song.title, song.version), ("Koleda", version(&newer)));
    assert!(song.has_before);

    // A file that says another number meanwhile is another song.
    let other = newer.replace("number = 900", "number = 901");
    root.write("songs/900.toml", &other);
    let refused = changed(&draft(&version(&other), vec![])).unwrap_err();
    assert_eq!(refused, String::from("this is not song 900").into());
}

#[test]
fn a_phrase_is_looked_at_with_a_change() {
    let (_root, bench) = root("looked");
    let question = |number, changes| Question {
        draft: draft(&version(SONG), changes),
        track: api::Track::Main,
        number,
        behind: Vec::new(),
        take: None,
        whole: false,
    };
    let looked = |question: &Question| looked(&bench, 900, question);
    let now = looked(&question(3, vec![])).unwrap();
    assert_eq!(
        now.shape,
        told(&bench, 900, false).unwrap().phrases[1].shape
    );
    let longer = looked(&question(3, beats(3, 12.0))).unwrap();
    assert_eq!(longer.shape.length, 12.0);
    assert_eq!(longer.shape.blocks[0], now.shape.blocks[0]);
    assert_eq!(longer.shape.blocks[1].unwrap().to, 12.0);
    let missing = looked(&question(2, vec![])).unwrap_err();
    assert_eq!(
        missing,
        String::from("song 900 has no main phrase 2").into()
    );
    // What the wall does differently is told, for this phrase only.
    assert_eq!(now.notes, Vec::<String>::new());
    let text = Change {
        number: 3,
        text: Some("Radujme sa \u{1F514}".into()),
        ..Change::default()
    };
    let bell = looked(&question(3, vec![text.clone()])).unwrap();
    assert!(!bell.notes.is_empty(), "no font of the wall has a bell");
    assert_eq!(looked(&question(1, vec![text])).unwrap().notes, now.notes);
}

#[test]
fn a_file_is_listed_once_by_the_number_of_its_song() {
    let listed = |number, title: Option<&str>| Listed {
        number,
        title: title.map(String::from),
        phrases: 1,
        file: String::new(),
    };
    let readiness = |number| match number {
        12 => Readiness::Ready { compared: true },
        _ => Readiness::Unknown,
    };
    let listed = vec![
        listed(Some(900), None),
        listed(None, None),
        listed(Some(12), Some("Prvá")),
        listed(Some(900), Some("Koleda")),
        listed(Some(12), Some("Druhá")),
    ];
    let file = |number, title: &str, readiness| File {
        number,
        title: Some(title.into()),
        readiness,
    };
    let expected = [
        file(12, "Prvá", Readiness::Ready { compared: true }),
        file(900, "Koleda", Readiness::Unknown),
    ];
    assert_eq!(files(listed, readiness), expected);
}

#[test]
fn another_text_is_another_version() {
    assert_eq!(version(SONG), version(SONG));
    assert_eq!(version(SONG).len(), 16);
    assert_ne!(version(SONG), version(&SONG.replace("Koleda", "Koledy")));
}

#[test]
fn a_film_that_made_room_for_a_newer_one_has_no_content() {
    assert_eq!(sheet(None).status(), StatusCode::NO_CONTENT);
    let film = Film {
        jpeg: vec![1, 2],
        count: 1,
        columns: 1,
        size: [480, 270],
        rate: 25,
    };
    assert_eq!(sheet(Some(film)).status(), StatusCode::OK);
}

#[test]
fn the_backgrounds_are_told_and_changed_with_the_song() {
    let (root, bench) = root("backgrounds");
    let neon = "[[background]]\nnumber = 2\nloops = [\n    \
                { file = \"Neon.mov\" },\n    \
                { file = \"Dots.mov\", over = \"screen\", strength = 0.5 },\n]\n";
    let text = format!("{SONG}\n{neon}");
    root.write("songs/900.toml", &text);
    let song = told(&bench, 900, false).unwrap();
    let lit = |file: &str, over, strength| Lit {
        what: api::What::File(file.into()),
        over,
        strength,
        pulse: 0.0,
    };
    let mut now = song.backgrounds;
    let expected = api::Background {
        number: 2,
        loops: vec![
            lit("Neon.mov", api::Over::Add, 1.0),
            lit("Dots.mov", api::Over::Screen, 0.5),
        ],
        lights: None,
    };
    assert_eq!(now, [expected]);

    // What the page sends is what a song file says.
    let json = serde_json::to_value(&now[0].loops[1]).unwrap();
    assert_eq!(json["file"], "Dots.mov");
    let rays = json!({ "live": "rays", "over": "add", "strength": 1.0 });
    let rays: Lit = serde_json::from_value(rays).unwrap();
    assert_eq!(rays.what, api::What::Live("rays".into()));

    // A phrase and a background at once.
    now[0].loops[1].strength = 0.25;
    let changes = Draft {
        backgrounds: Some(now),
        ..draft(&version(&text), beats(3, 6.0))
    };
    let library = bench.open().unwrap().1;
    let written = changed(&bench, &library, 900, &changes).unwrap();
    let expected = text.replace("strength = 0.5 },\n]", "strength = 0.25 },\n]");
    assert_eq!(written, expected.replace("beats = 8", "beats = 6"));
    let nothing = Draft {
        backgrounds: None,
        course: None,
        ..changes
    };
    let written = changed(&bench, &library, 900, &nothing).unwrap();
    assert_eq!(written, text.replace("beats = 8", "beats = 6"));

    // A drawing instead of a loop.
    let mut drawn = told(&bench, 900, false).unwrap().backgrounds;
    drawn[0].loops[0] = rays;
    let changes = Draft {
        backgrounds: Some(drawn.clone()),
        ..nothing
    };
    let written = changed(&bench, &library, 900, &changes).unwrap();
    assert!(written.contains("    { live = \"rays\" },\n"), "{written}");
    root.write("songs/900.toml", &written);
    assert_eq!(told(&bench, 900, false).unwrap().backgrounds, drawn);
}

#[test]
fn the_page_has_the_times_of_the_set_and_the_file_keeps_its_own() {
    let (root, bench) = root("by-set");
    let of = |main: &str| {
        format!(
            "number = 900\ntitle = \"x\"\nbpm = 60\n\
             [[main]]\nnumber = 1\ntext = \"Radujme sa\"\n\
             [[main]]\nnumber = 2\ntext = \"Haleluja\"\n\
             [[background]]\nnumber = 1\nloops = [{{ live = \"rays\" }}]\n\
             [course]\nmain = {main}\nbackground = [[0, 1]]\n"
        )
    };
    let text = of("[[4, 1], [12, 2]]");
    root.write("songs/900.toml", &text);
    assert_eq!(told(&bench, 900, false).unwrap().by_set, None);
    let words = r#"{"900":[{"text":"Radujme","beat":5,"to":6},{"text":"sa","beat":6,"to":7}]}"#;
    root.write("sung.json", words);
    let song = told(&bench, 900, false).unwrap();
    assert_eq!(song.course.main, [(4.75, 1), (12.0, 2)]);
    assert_eq!(song.phrases[0].sung, [0.25, 1.25]);
    assert_eq!(song.by_set, Some(vec![(api::Track::Main, 12.0)]));

    // A change of something else leaves the times of the file.
    let library = bench.open().unwrap().1;
    let change = draft(&song.version, beats(2, 3.0));
    let changed = changed(&bench, &library, 900, &change).unwrap();
    assert_eq!(parse(&changed).unwrap().course.main[0].beat, 4.0);
    // Passages have their places by the times that the page has seen, so those go in as well.
    let moved = r#"{"900":[{"text":"Radujme","beat":21,"to":22},{"text":"sa","beat":22,"to":23}]}"#;
    root.write("sung.json", moved);
    let library = bench.open().unwrap().1;
    let part = api::Part {
        from: 20.0,
        to: 28.0,
        motion: Vec::new(),
    };
    let change = Draft {
        parts: Some(vec![part.clone()]),
        ..draft(&song.version, Vec::new())
    };
    let changed = super::changed(&bench, &library, 900, &change).unwrap();
    assert_eq!(parse(&changed).unwrap().course.main[0].beat, 20.75);
    root.write("songs/900.toml", &changed);
    let song = told(&bench, 900, false).unwrap();
    assert_eq!((song.parts, song.course.main[0].0), (vec![part], 20.75));
}

#[test]
fn a_background_of_the_course_goes_with_its_place_there() {
    let (root, bench) = root("course");
    let light = |number: u16| {
        format!("[[background]]\nnumber = {number}\nloops = [{{ live = \"rays\" }}]\n")
    };
    let course = "[course]\nmain = [[0, 1]]  # the first\nbackground = [[0, 1], [16, 2]]\n";
    let text = format!("{SONG}\n{}{}\n{course}", light(1), light(2));
    root.write("songs/900.toml", &text);
    let song = told(&bench, 900, false).unwrap();
    assert_eq!(song.course.background, [(0.0, 1), (16.0, 2)]);
    let mut lights = song.backgrounds;
    lights.retain(|one| one.number == 2);
    lights.push(api::Background {
        number: 3,
        ..lights[0].clone()
    });
    let library = bench.open().unwrap().1;
    let mut changes = Draft {
        backgrounds: Some(lights),
        ..draft(&version(&text), Vec::new())
    };
    // Without a word about the course nobody knows what should be there instead.
    let refused = changed(&bench, &library, 900, &changes).unwrap_err();
    let why = "song 900: the course, background at beat 0: the song has no number 1 there";
    let wrong = Refused::Change(change::Refused::Wrong(why.into()));
    assert_eq!(refused, wrong);
    changes.course = Some(api::course::Course {
        background: vec![(0.0, 3), (16.0, 2)],
        ..song.course
    });
    let written = changed(&bench, &library, 900, &changes).unwrap();
    assert!(
        written.contains("main = [[0, 1]]  # the first\n"),
        "{written}"
    );
    root.write("songs/900.toml", &written);
    let now = told(&bench, 900, false).unwrap();
    assert_eq!(now.course.background, [(0.0, 3), (16.0, 2)]);
    assert_eq!(now.backgrounds.len(), 2);
}

#[test]
fn the_look_of_the_song_is_told_and_changed() {
    let (root, bench) = root("look");
    let text = SONG.replace(
        "beats = 4",
        "beats = 4\nlock = { colour = \"#00ff00\", shadow = 1 }",
    );
    root.write("songs/900.toml", &text);
    let song = told(&bench, 900, false).unwrap();
    assert_eq!(song.look.look, song.event.look, "it has nothing of its own");
    assert_eq!(song.look.own, [].into());
    assert!(!song.fonts.is_empty(), "there is something to choose from");
    let own = song.phrases.into_iter().map(|phrase| phrase.own);
    let green = [api::Property::Colour, api::Property::Shadow];
    assert_eq!(
        own.collect::<Vec<_>>(),
        [[].into(), [].into(), green.into()]
    );

    // A phrase and the look of the song at once.
    let mut look = song.look;
    look.look.colour = "#0000ff".into();
    look.own.insert(api::Property::Colour);
    let changes = Draft {
        look: Some(look),
        ..draft(&version(&text), beats(3, 6.0))
    };
    let library = bench.open().unwrap().1;
    let written = changed(&bench, &library, 900, &changes).unwrap();
    let phrase = text.replace("beats = 8", "beats = 6");
    assert_eq!(
        written,
        phrase + "\n[style]\ncolour = \"#0000ff\"\n",
        "only what is different is written"
    );
}

/// The event has song 54 with slides, song 7 without them, and 900 with a file and slides.
fn event(shared: &Shared) {
    let song = |(number, title, bpm): (u16, &str, f64)| ableset::Song {
        number,
        title: title.into(),
        bpm: Some(bpm),
        passages: Vec::new(),
    };
    let songs = [
        (7, "Tichá noc", 60.0),
        (54, "Dobrá novina", 93.0),
        (900, "Koleda", 120.0),
    ];
    let told = ableset::Event {
        songs: songs.map(song).to_vec(),
        ..Default::default()
    };
    let page = |(i, text): (usize, &str)| Page {
        id: format!("{i}"),
        text: text.into(),
    };
    let slides = |number| {
        let texts = ["Nesiem vám noviny", "", "Radujme sa!", "Nesiem vám\nnoviny"];
        let slides = Presentation {
            id: format!("id-{number}"),
            name: format!("{number:03} Dobrá novina"),
            library: None,
            number: Some(number),
            pages: texts.into_iter().enumerate().map(page).collect(),
        };
        (number, Some(Arc::new(slides)))
    };
    shared.board.event(|desk| {
        desk.setlist(ableset::Told::Event(told));
        desk.slides(Answer {
            slides: [slides(54), slides(900), (7, None)].into(),
            trouble: None,
        });
    });
}

#[test]
fn the_look_of_the_event_is_shown_on_its_songs_in_their_order() {
    let (_root, bench) = root("coming");
    let (shared, _) = shared(bench);
    assert_eq!(looks::coming(&shared.board), []);
    event(&shared);
    let coming = looks::coming(&shared.board);
    let coming: Vec<_> = coming
        .iter()
        .map(|(number, slides)| (*number, slides.as_ref().map(|slides| slides.pages.len())))
        .collect();
    assert_eq!(coming, [(7, None), (54, Some(4)), (900, Some(4))]);
}

async fn begun(shared: &Shared, number: u16) -> Result<(StatusCode, api::Song), StatusCode> {
    let answer = begin(State(shared.clone()), Path(number), Json(Begin::Slides)).await;
    let answer = answer.map(|(status, Json(song))| (status, song));
    answer.map_err(|refused| refused.into_response().status())
}

#[tokio::test]
async fn a_song_begins_with_its_slides_and_moves_as_it_did() {
    let (root, bench) = root("begin");
    root.write("live.toml", "type = \"Hravo\"\n");
    let (shared, arrived) = shared(bench);
    event(&shared);
    let (status, song) = begun(&shared, 54).await.unwrap();
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        (song.number, &*song.title, song.bpm),
        (54, "Dobrá novina", 93.0)
    );
    let phrases = song.phrases.iter();
    let phrases: Vec<_> = phrases.map(|one| (one.number, &*one.text)).collect();
    assert_eq!(phrases, [(1, "Nesiem vám noviny"), (2, "Radujme sa!")]);
    // The type that the operator chose for all songs is on the page as the motion of the phrases.
    let theme = shared.bench.open().unwrap().1.theme().clone();
    let playful = &theme.type_of("Hravo").unwrap().motion;
    for phrase in &song.phrases {
        let names: Vec<_> = phrase.motion.iter().map(|used| &used.name).collect();
        let expected: Vec<_> = playful.0.iter().map(|used| &used.name).collect();
        assert_eq!((names, phrase.usual), (expected, true));
    }
    assert!(arrived.lock().unwrap().is_empty(), "nothing to take back");
    // Once there are phrases, nobody writes over them.
    let file = root.0.join("songs/054.toml");
    let before = std::fs::read_to_string(&file).unwrap();
    assert_eq!(begun(&shared, 54).await, Err(StatusCode::CONFLICT));
    assert_eq!(begun(&shared, 900).await, Err(StatusCode::CONFLICT));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
}

#[tokio::test]
async fn a_type_for_this_song_alone_goes_into_its_file_and_is_taken_back() {
    let (root, bench) = root("begin-own");
    root.write("live.toml", "[songs]\n54 = \"Silno\"\n");
    let (shared, arrived) = shared(bench);
    event(&shared);
    let (_, song) = begun(&shared, 54).await.unwrap();
    let theme = shared.bench.open().unwrap().1.theme().clone();
    let strong = &theme.type_of("Silno").unwrap().motion;
    assert_eq!(song.phrases[0].motion[0].name, strong.0[0].name);
    let back = Choose {
        song: Some("54".into()),
        name: None,
    };
    let arrived = arrived.lock().unwrap();
    let taken = |one: &Input| matches!(one, Input::Tap(Tap::Type(choose)) if *choose == back);
    assert!(arrived.len() == 1 && taken(&arrived[0]));
}

#[tokio::test]
async fn only_a_song_of_the_event_with_slides_can_begin() {
    let (root, bench) = root("begin-none");
    let (shared, _) = shared(bench);
    let refused = Err(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(begun(&shared, 54).await, refused, "nobody knows the event");
    event(&shared);
    for number in [7, 55] {
        assert_eq!(begun(&shared, number).await, refused);
        assert!(!root.0.join(format!("songs/{number:03}.toml")).exists());
    }
}

#[tokio::test]
async fn the_page_is_told_whether_it_is_off() {
    let (_root, bench) = root("off");
    let shared = State(shared(bench).0);
    for (state, off) in [(PowerState::Off, true), (PowerState::On, false)] {
        shared.board.clear(state);
        let Json(told) = songs(shared.clone()).await.unwrap();
        assert_eq!((told.off, told.files.len()), (off, 1));
    }
}

#[tokio::test]
async fn the_small_picture_and_the_film_of_a_loop_are_pictures() {
    let (root, bench) = root("small");
    let path = root.0.join("red.mov");
    crate::testing::film(&path, [16, 16], &[0xf800]);
    let films = bench.films().clone();
    films.look_through(std::slice::from_ref(&root.0), &Default::default());
    let shared = State(shared(bench).0);
    let jpeg = async |answer: Response| {
        let headers = answer.headers();
        assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
        let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        assert!(bytes.unwrap().starts_with(&[0xff, 0xd8]));
    };
    jpeg(small(shared.clone(), Path("red.mov".into())).await).await;
    let none = small(shared.clone(), Path("blue.mov".into())).await;
    assert_eq!(none.status(), StatusCode::NOT_FOUND);
    let turn = Turn { wait: false };
    let alone = Alone {
        bpm: 90.0,
        colours: named(),
        ..Alone::default()
    };
    let film = async |alone| film_behind(shared.clone(), Query(Turn { ..turn }), Json(alone)).await;
    jpeg(film(alone.clone()).await.unwrap()).await;
    let no_tempo = Alone {
        bpm: 0.0,
        ..alone.clone()
    };
    let refused = film(no_tempo).await.unwrap_err();
    assert_eq!(refused, "the tempo is 0 beats a minute".to_string().into());
    let no_colour = Alone {
        colours: api::Colours::default(),
        ..alone
    };
    let refused = film(no_colour).await.unwrap_err();
    let why = "a colour is written as #rrggbb, not \"\"".to_string();
    assert_eq!(refused, why.into());

    let of = async |name: &str| drawing(shared.clone(), Path(name.into()), Query(named())).await;
    jpeg(of("waves").await.unwrap()).await;
    assert_eq!(of("nothing").await.unwrap().status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_song_is_shown_from_a_beat_on_with_what_is_not_saved() {
    let (_root, bench) = root("stretch");
    let shared = State(shared(bench).0);
    let asked = |main: &[(f64, u16)], beat, count| api::Stretch {
        draft: Draft {
            course: Some(course::Course {
                main: main.to_vec(),
                ..Default::default()
            }),
            ..draft(&version(SONG), vec![])
        },
        beat,
        count,
        rate: 12,
        zero: None,
    };
    let answer = async |asked| {
        let answer = stretch(shared.clone(), Path(900), Json(asked)).await?;
        let status = answer.status();
        let fact = |name| {
            answer
                .headers()
                .get(name)?
                .to_str()
                .ok()?
                .parse::<u32>()
                .ok()
        };
        let facts = [names::COUNT, names::RATE].map(fact);
        let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        Ok::<_, Refused>((status, facts, bytes.unwrap()))
    };
    let (status, facts, text) = answer(asked(&[(0.0, 1)], 4.0, 2)).await.unwrap();
    assert_eq!((status, facts), (StatusCode::OK, [Some(2), Some(12)]));
    let (.., nothing) = answer(asked(&[(9.0, 1)], 4.0, 2)).await.unwrap();
    assert!(text.starts_with(&[0xff, 0xd8]) && text.len() > nothing.len());

    let refused = answer(asked(&[(0.0, 1)], 4.0, 0)).await.unwrap_err();
    assert!(matches!(refused, Refused::Change(_)), "{refused:?}");
    let mut old = asked(&[(0.0, 1)], 4.0, 1);
    old.draft.version = "other".into();
    assert_eq!(answer(old).await.unwrap_err(), Refused::Stale);

    // A film that somebody asks for meanwhile comes first.
    let film = async {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        shared.bench.turn(false);
    };
    let (given_up, ()) = tokio::join!(answer(asked(&[(0.0, 1)], 4.0, 100)), film);
    assert_eq!(given_up.unwrap().0, StatusCode::NO_CONTENT);
    let gone = Arc::new(AtomicBool::new(false));
    drop(Asker(gone.clone()));
    assert!(gone.load(Ordering::Relaxed));
}

#[test]
fn what_the_page_shows_behind_is_a_background_or_nothing() {
    let one = Lit {
        what: api::What::File("Neon.mov".into()),
        strength: 1.0,
        ..Lit::default()
    };
    assert_eq!(lights(&[]), Ok(vec![]));
    assert_eq!(lights(&vec![one.clone(); 4]).map(|all| all.len()), Ok(4));
    let refused = |all: &[Lit]| lights(all).unwrap_err();
    let too_many = "it needs one to 4 loops".to_string();
    assert_eq!(refused(&vec![one.clone(); 5]), too_many.into());
    let path = Lit {
        what: api::What::File("../config.toml".into()),
        ..one.clone()
    };
    let no_name = "\"../config.toml\" is not the name of a file".to_string();
    assert_eq!(refused(&[path]), no_name.into());
    let nobody = Lit {
        what: api::What::Live("ray".into()),
        ..one
    };
    let unknown = "there is no drawing \"ray\"".to_string();
    assert_eq!(refused(&[nobody]), unknown.into());
}

/// Colours as the page sends them.
fn named() -> api::Colours {
    let [light, second, letters] = ["#ff8000", "#00ff00", "#ffffff"].map(String::from);
    api::Colours {
        light,
        second,
        letters,
    }
}
