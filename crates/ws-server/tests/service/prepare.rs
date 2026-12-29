//! The addresses of the pages for preparation, asked as a page asks them.

use super::*;
use ws_api::Readiness;
use ws_api::prepare::course::{Course, Known};
use ws_api::prepare::sung::{Ask, Sung, Why};
use ws_api::prepare::takes::{LACK, Lack, Take, Takes};
use ws_api::prepare::{
    Change, Draft, ELSEWHERE, EventStyle, Kind, Looked, Poster, Posters, Question, Song, Songs,
    Track, film,
};

const JSON: &str = "application/json";

/// As an AI leaves it: with remarks that a change by hand must not touch.
const WORKED: &str = r#"# The song of the shepherds.
number = 902
title = "Pastierska"
bpm = 120

[[main]]
number = 1
text = "Radujme sa!"   # loud
beats = 2
motion = ["land"]   # with the drum

# Here the light goes out.
[[main]]
number = 2
text = "Veseľme sa!"
beats = 4
"#;

pub struct Answer {
    pub head: String,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn is(&self, code: u16) -> bool {
        self.head.starts_with(&format!("http/1.1 {code} "))
    }

    fn text(&self) -> &str {
        std::str::from_utf8(&self.body).unwrap()
    }

    fn read<T: serde::de::DeserializeOwned>(&self) -> T {
        assert!(self.is(200), "{} {}", self.head, self.text());
        serde_json::from_slice(&self.body).unwrap()
    }

    fn fact(&self, name: &str) -> u32 {
        let start = format!("{name}: ");
        let line = self.head.lines().find_map(|line| line.strip_prefix(&start));
        line.unwrap_or_else(|| panic!("no {name}: {}", self.head))
            .parse()
            .unwrap()
    }
}

/// A question about the songs.
fn ask(service: &Service, method: &str, path: &str, kind: &str, body: &str) -> Answer {
    let path = format!("/songs{path}");
    ask_for(service, method, &path, kind, body)
}

fn ask_for(service: &Service, method: &str, path: &str, kind: &str, body: &str) -> Answer {
    let path = format!("/api/prepare{path}");
    ask_at(service, method, &path, kind, body)
}

/// One question. The body is sent as it is, also when it is no JSON.
pub fn ask_at(service: &Service, method: &str, path: &str, kind: &str, body: &str) -> Answer {
    let mut connection = TcpStream::connect(("127.0.0.1", service.port)).unwrap();
    connection.set_read_timeout(Some(PATIENCE)).unwrap();
    let length = body.len();
    write!(
        connection,
        "{method} {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\
         Content-Type: {kind}\r\nContent-Length: {length}\r\n\r\n{body}"
    )
    .unwrap();
    let mut answer = Vec::new();
    connection.read_to_end(&mut answer).unwrap();
    let end = answer.windows(4).position(|four| four == b"\r\n\r\n");
    let end = end.expect("an HTTP answer");
    Answer {
        head: String::from_utf8(answer[..end].to_vec())
            .unwrap()
            .to_lowercase(),
        body: answer.split_off(end + 4),
    }
}

fn get(service: &Service, path: &str) -> Answer {
    ask(service, "GET", path, JSON, "")
}

fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}

fn root(name: &str) -> Root {
    let root = Root::with_songs(name);
    root.write("songs/902.toml", WORKED);
    root
}

fn beats(version: &str, beats: f64) -> Draft {
    let change = Change {
        number: 1,
        beats: Some(beats),
        ..Change::default()
    };
    Draft {
        version: version.into(),
        before: false,
        changes: vec![change],
        backgrounds: None,
        parts: None,
        course: None,
        look: None,
        seen: None,
    }
}

/// About the first phrase.
fn question(draft: Draft) -> Question {
    Question {
        draft,
        track: Track::Main,
        number: 1,
        behind: Vec::new(),
        take: None,
        whole: false,
    }
}

#[test]
fn a_song_is_changed_by_hand_and_everything_else_stays() {
    let root = root("prepare");
    let mut service = root.start();
    // The files are read beside the drawing.
    service.until(|s| s.songs.ready.len() == 3 && !s.songs.preparing);
    let songs: Songs = get(&service, "").read();
    let files = songs.files.iter();
    let files: Vec<_> = files
        .map(|file| (file.number, file.title.as_deref().unwrap(), &file.readiness))
        .collect();
    let ready = Readiness::Ready { compared: false };
    let expected = [
        (900, "Koleda", &ready),
        (901, "Druhá", &ready),
        (902, "Pastierska", &Readiness::Deckless),
    ];
    assert_eq!(files, expected);

    let song: Song = get(&service, "/902").read();
    assert_eq!((song.number, song.has_before), (902, false));
    assert_eq!(song.phrases.len(), 2);
    let land = song.phrases[0].shape.blocks[0].unwrap();
    assert_eq!((land.kind, land.from), (Kind::Comes, 0.0));

    let look = |draft: &Draft| {
        let question = json(&question(draft.clone()));
        ask(&service, "POST", "/902/look", JSON, &question)
    };
    let longer = beats(&song.version, 6.5);
    let looked: Looked = look(&longer).read();
    assert_eq!((looked.shape.length, looked.notes), (6.5, vec![]));
    let file = || std::fs::read_to_string(root.path.join("songs/902.toml")).unwrap();
    assert_eq!(file(), WORKED, "nobody has saved it");

    let save = |draft: &Draft| ask(&service, "PUT", "/902", JSON, &json(draft));
    let saved: Song = save(&longer).read();
    let expected = WORKED.replace("beats = 2\n", "beats = 6.5\n");
    assert_eq!(file(), expected);
    assert_eq!(saved.phrases[0].beats, Some(6.5));
    assert!(saved.has_before && saved.version != song.version);
    assert_eq!(get(&service, "/902").read::<Song>(), saved);

    // The page that still has the old song changes nothing any more.
    for answer in [save(&longer), look(&longer)] {
        assert!(answer.is(409), "{}", answer.head);
    }
    assert_eq!(file(), expected);

    // The version before is shown, and saved as the newest one.
    let before: Song = get(&service, "/902?before=true").read();
    assert_eq!(before.phrases[0].beats, Some(2.0));
    assert_eq!(before.version, saved.version);
    let back = Draft {
        version: before.version,
        before: true,
        changes: vec![],
        backgrounds: None,
        parts: None,
        course: None,
        look: None,
        seen: None,
    };
    let again: Song = save(&back).read();
    assert_eq!(file(), WORKED);
    assert_eq!(again.version, song.version);
}

#[test]
fn a_film_is_one_picture_with_the_whole_phrase() {
    let root = root("film");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let song: Song = get(&service, "/902").read();
    let asked = |path: &str, draft: Draft| {
        let question = json(&question(draft));
        let answer = ask(&service, "POST", path, JSON, &question);
        assert!(answer.is(200), "{} {}", answer.head, answer.text());
        assert!(answer.head.contains("content-type: image/jpeg"));
        assert!(answer.body.starts_with(&[0xFF, 0xD8]) && answer.body.ends_with(&[0xFF, 0xD9]));
        answer
    };
    let film = |draft| asked("/902/film", draft);
    // One beat is half a second.
    let first = film(beats(&song.version, 1.0));
    let facts = [
        film::COUNT,
        film::COLUMNS,
        film::WIDTH,
        film::HEIGHT,
        film::RATE,
    ];
    assert_eq!(facts.map(|name| first.fact(name)), [13, 3, 480, 270, 25]);
    let longer = film(beats(&song.version, 1.5));
    let facts = [film::COUNT, film::COLUMNS];
    assert_eq!(facts.map(|name| longer.fact(name)), [19, 4]);
    // The same phrase is the same film, and another text another one.
    let again = asked("/902/film?wait=true", beats(&song.version, 1.0));
    assert!(again.body == first.body);
    let mut other = beats(&song.version, 1.0);
    other.changes[0].text = Some("Nám, nám!".into());
    assert!(film(other).body != first.body);
}

/// Song 902 in a recording of eight seconds: its first phrase after one second, and half a
/// second before the recording ends. The hall hears a hum.
fn played(root: &Root) {
    sounded(root, |second| 60.0 * second);
}

/// The same with another tone: how many waves there were until a second.
fn sounded(root: &Root, waves: impl Fn(f64) -> f64) {
    for folder in ["logs", "recordings"] {
        std::fs::create_dir_all(root.path.join(folder)).unwrap();
    }
    root.write("decks.toml", "6 = 902");
    let notes = "2026-12-22T17:59:50Z 12 4 100\n2026-12-22T18:00:01Z 14 0 100\n\
                 2026-12-22T18:00:07.5Z 14 0 100";
    root.write("logs/notes.2026-12-22.txt", notes);
    for (name, height) in [("", 0.25), (".motions", 0.5)] {
        let name = format!("recordings/2026-12-22T18-00-00.000000Z{name}.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut file = hound::WavWriter::create(root.path.join(name), spec).unwrap();
        for i in 0..2 * 8 * 48_000 {
            let wave = (waves(f64::from(i / 2) / 48_000.0) * std::f64::consts::TAU).sin();
            file.write_sample((height * wave * 8_388_607.0) as i32)
                .unwrap();
        }
        file.finalize().unwrap();
    }
}

#[test]
fn songs_are_seen_in_a_style_that_is_not_saved() {
    let root = root("looks");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let style: EventStyle = ask_for(&service, "GET", "/style", JSON, "").read();
    let first = Poster {
        song: 902,
        track: Track::Main,
        phrase: 1,
    };
    let look = |colour: &str| {
        let mut style = style.style.clone();
        style.look.colour = colour.into();
        let phrases = vec![first, Poster { phrase: 2, ..first }];
        let question = json(&Posters { style, phrases });
        ask_for(&service, "POST", "/style/look", JSON, &question)
    };
    let white = look("#ffffff");
    assert!(white.is(200), "{} {}", white.head, white.text());
    assert_eq!(white.fact(film::COUNT), 2);
    assert!(white.body.starts_with(&[0xff, 0xd8]), "a JPEG");
    assert!(white.body != look("#0000ff").body);

    // The names of the fonts are written in their own letters.
    assert!(!style.fonts.is_empty());
    for one in &style.fonts {
        let font = ask_for(&service, "GET", &format!("/fonts/{}", one.file), JSON, "");
        assert!(font.is(200), "{}: {}", one.family, font.head);
        assert!(
            font.head.contains("content-type: font/sfnt"),
            "{}",
            font.head
        );
        assert!(font.body.starts_with(&[0, 1, 0, 0]), "{}", one.family);
    }
    assert!(ask_for(&service, "GET", "/fonts/none", JSON, "").is(404));
}

#[test]
fn a_film_has_the_sound_of_a_place_in_a_recording() {
    let root = root("sound");
    // With the bass drum.
    let punch = WORKED.replace("[\"land\"]", "[\"punch\"]");
    root.write("songs/902.toml", &punch);
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let song: Song = get(&service, "/902").read();
    let takes = || get(&service, "/902/takes").read::<Takes>().phrases;
    let lacks: Vec<_> = takes().iter().map(|taken| taken.lack).collect();
    assert_eq!(lacks, [Some(Lack::Song); 2]);

    played(&root);
    let takes = takes();
    assert_eq!((takes[1].number, takes[1].lack), (2, Some(Lack::Phrase)));
    let [first, last] = takes[0].places[..] else {
        panic!("{:?}", takes[0]);
    };
    assert_eq!((first.second, last.second), (11.0, 17.5));
    let asked = |path: &str, take: Option<Take>, draft: Draft| {
        let question = Question {
            take: take.map(|take| take.at),
            ..question(draft)
        };
        ask(&service, "POST", path, JSON, &json(&question))
    };
    let same = || beats(&song.version, 2.0);
    let film = asked("/902/film", Some(first), same());
    assert_eq!(film.fact(film::COUNT), 25);
    assert!(!film.head.contains(LACK), "{}", film.head);
    assert!(film.body != asked("/902/film", None, same()).body);

    let sound = asked("/902/sound", Some(first), same());
    assert!(sound.is(200), "{} {}", sound.head, sound.text());
    assert!(sound.head.contains("content-type: audio/wav"));
    assert!(sound.head.contains("cache-control: no-store"));
    let wav = hound::WavReader::new(&*sound.body).unwrap();
    assert_eq!((wav.spec().sample_rate, wav.duration()), (48_000, 48_000));
    // A draft may be longer, and the sound with it.
    let longer = asked("/902/sound", Some(first), beats(&song.version, 3.0));
    let wav = hound::WavReader::new(&*longer.body).unwrap();
    // One and a half seconds are 38 pictures.
    assert_eq!(wav.duration(), 38 * 1_920);

    // Where there is no sound, there is a film with a made-up drum, and the reason.
    let lack = |answer: &Answer, lack: &str| {
        let line = format!("{LACK}: \"{lack}\"");
        assert!(answer.head.contains(&line), "{}", answer.head);
    };
    let film = asked("/902/film", Some(last), same());
    assert_eq!(film.fact(film::COUNT), 25);
    lack(&film, "end");
    let sound = asked("/902/sound", Some(last), same());
    assert!(sound.is(422), "{}", sound.head);
    lack(&sound, "end");
    let mut other = same();
    other.changes[0].text = Some("Haj".into());
    let words = asked("/902/sound", Some(first), other);
    assert!(words.is(422), "{}", words.head);
    lack(&words, "words");
    let nowhere = asked("/902/sound", None, same());
    assert!(nowhere.is(422) && !nowhere.head.contains(LACK));
    assert_eq!(nowhere.text(), "the question names no place of a recording");

    // The version before has the words that were sung, the one of today has not.
    let kept = "songs/902.toml.2026-12-23T00-00-00.000000Z";
    root.write(kept, &punch);
    root.write("songs/902.toml", &punch.replace("Radujme sa!", "Haj"));
    let first = |path: &str| get(&service, path).read::<Takes>().phrases.swap_remove(0);
    assert_eq!(first("/902/takes").lack, Some(Lack::Words));
    let before = first("/902/takes?before=true");
    assert_eq!((before.lack, before.places.len()), (None, 2));
}

#[test]
fn a_song_gets_the_course_in_which_it_was_played() {
    let root = root("course");
    let mut service = root.start();
    service.until(|_| true);
    let song: Song = get(&service, "/902").read();
    assert!(song.course.is_empty() && !song.by_slides);
    let known = || get(&service, "/902/course").read::<Known>();
    assert_eq!(known(), Known::default(), "it was never played");

    played(&root);
    // AbleSet was at beat 0 when the recording began.
    let notes = "2026-12-22T18:00:00.5Z at 902 1 120\n2026-12-22T18:00:01Z 14 0 100\n\
                 2026-12-22T18:00:05Z 14 1 100\n2026-12-22T18:00:07.6Z at -";
    root.write("logs/notes.2026-12-22.txt", notes);
    let heard = known().heard.unwrap();
    assert_eq!((heard.bpm, heard.from, heard.to), (120.0, 1.0, 14.0));
    assert_eq!(heard.course.main, [(2.0, 1), (10.0, 2)]);
    assert!(heard.wave.contains(&255));

    // A player gets all of it, or goes on from a place in it.
    let sound = |zero: u64, range: &str| {
        let more = format!("{JSON}{range}");
        let path = format!("/902/heard?zero={zero}");
        ask(&service, "GET", &path, &more, "")
    };
    let whole = sound(heard.zero, "");
    assert!(whole.is(200), "{} {}", whole.head, whole.text());
    assert!(whole.head.contains("content-type: audio/wav"));
    let only_here = "cross-origin-resource-policy: same-origin";
    assert!(whole.head.contains(only_here), "{}", whole.head);
    let wav = hound::WavReader::new(&*whole.body).unwrap();
    assert_eq!(wav.duration(), 312_000, "6.5 seconds");
    let size = whole.body.len();
    assert_eq!(whole.fact("content-length") as usize, size);
    let later = sound(heard.zero, "\r\nRange: bytes=700001-");
    assert!(later.is(206), "{}", later.head);
    let range = format!("content-range: bytes 700001-{}/{size}", size - 1);
    assert!(later.head.contains(&range), "{}", later.head);
    assert!(later.body == whole.body[700_001..]);
    let few = sound(heard.zero, "\r\nRange: bytes=44-47");
    assert!(few.is(206) && few.body == whole.body[44..48]);
    let behind = sound(heard.zero, "\r\nRange: bytes=9000000-");
    assert!(behind.is(416), "{}", behind.head);
    assert!(sound(heard.zero + 1, "").is(422));

    // It is taken over, a text is moved, and the file has it.
    let course = Course {
        main: vec![(1.5, 1), (10.0, 2)],
        ..Course::default()
    };
    let draft = Draft {
        version: song.version.clone(),
        course: Some(course.clone()),
        ..Draft::default()
    };
    let saved = ask(&service, "PUT", "/902", JSON, &json(&draft));
    assert!(saved.is(200), "{} {}", saved.head, saved.text());
    assert_eq!(saved.read::<Song>().course, course);
    let file = std::fs::read_to_string(root.path.join("songs/902.toml")).unwrap();
    let lines = "[course]\nmain = [\n    [1.5, 1], [10, 2],\n]\n";
    assert_eq!(file, format!("{WORKED}\n{lines}"));
}

#[test]
fn the_texts_are_timed_by_the_singing_in_the_recording() {
    let root = root("sung");
    // The small network of the tests of ws-words has accidental weights. Of a tone that climbs it
    // hears those of the second phrase well, and those of the first one not.
    sounded(&root, |second| 600.0 * second + 50.0 * second * second);
    let notes = "2026-12-22T18:00:00.5Z at 902 1 120\n2026-12-22T18:00:01Z 14 0 100\n\
                 2026-12-22T18:00:03Z 14 1 100\n2026-12-22T18:00:07.6Z at -";
    root.write("logs/notes.2026-12-22.txt", notes);
    let mut service = root.start();
    service.until(|_| true);
    let known = || get(&service, "/902/course").read::<Known>();
    let before = known();
    let heard = before.heard.unwrap();
    let question = |zero: u64, course: &Course| {
        let course = course.clone();
        ask(
            &service,
            "POST",
            "/902/sung",
            JSON,
            &json(&Ask { zero, course }),
        )
    };
    let texts = question(heard.zero, &heard.course);
    assert_eq!(texts.read::<Sung>(), Sung::Failed(Why::Network));
    assert!(!before.listens);

    std::fs::create_dir(root.path.join("words")).unwrap();
    let network = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ws-words/tests/data");
    for name in ["model.safetensors", "config.json", "vocab.json"] {
        std::fs::copy(network.join(name), root.path.join("words").join(name)).unwrap();
    }
    assert!(known().listens);
    assert!(
        question(heard.zero + 1, &heard.course).is(422),
        "another time"
    );
    let nothing = question(heard.zero, &Course::default());
    assert_eq!(nothing.read::<Sung>(), Sung::Failed(Why::Texts));
    let state = || get(&service, "/902/sung").read::<Option<Sung>>();
    assert_eq!(state(), None);

    let begun = question(heard.zero, &heard.course);
    assert_eq!(begun.read::<Sung>(), Sung::Heard(0.0));
    let end = Instant::now() + PATIENCE;
    let timed = loop {
        match state().unwrap() {
            Sung::Heard(_) => assert!(Instant::now() < end, "it does not come to an end"),
            Sung::Timed(timed) => break timed,
            failed => panic!("{failed:?}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let numbers: Vec<u16> = timed
        .course
        .main
        .iter()
        .map(|(_, number)| *number)
        .collect();
    assert_eq!(numbers, [1, 2]);
    let unsure: Vec<_> = timed.unsure.iter().map(|(track, _)| *track).collect();
    assert_eq!(unsure, [Track::Main]);
    let words = timed.words.iter().map(|one| (one.number, one.sung.len()));
    assert_eq!(words.collect::<Vec<_>>(), [(2, 2)]);
    let again = question(heard.zero, &heard.course);
    assert_eq!(
        again.read::<Sung>(),
        Sung::Timed(timed),
        "nobody listens twice"
    );
    assert!(ask(&service, "DELETE", "/902/sung", JSON, "").is(204));
    assert_eq!(state(), None);
}

#[test]
fn the_card_is_open_before_somebody_asks_for_a_film() {
    // Opening it holds up the picture on the wall, so it is done at once after the start. The
    // wall comes first: two cards are never opened at the same time.
    let root = root("opened");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let opened = "a card is open for pictures";
    counted(&root, opened, 2);
    let song: Song = get(&service, "/902").read();
    let question = json(&question(beats(&song.version, 1.0)));
    let film = ask(&service, "POST", "/902/film", JSON, &question);
    assert!(film.is(200), "{}", film.head);
    let log = logged(&root.path, "a film was drawn");
    let [wall, page] = ["engine ready", opened].map(|line| log.find(line).unwrap());
    assert!(wall < page, "{log}");
    counted(&root, opened, 2);
}

#[test]
fn the_wall_goes_on_while_a_film_is_drawn() {
    let root = root("beside");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let song: Song = get(&service, "/902").read();
    // Four seconds are 100 pictures.
    let question = json(&question(beats(&song.version, 8.0)));
    let film = ask(&service, "POST", "/902/film", JSON, &question);
    assert_eq!(film.fact(film::COUNT), 100);
    // The counters are told once a second.
    let told = service.status().unwrap().engine.pictures;
    let last = service.until(|s| s.engine.pictures > told).engine;
    // The log says how long the card had work for the film. If the wall had to wait for all of
    // it, one of its pictures would have taken as long. How many are late says more about the
    // computer of the test: a software card is slow for both.
    let log = logged(&root.path, "a film was drawn");
    let (_, drawn) = log.split_once("drawn_ms=").unwrap();
    let drawn: f32 = drawn.split(' ').next().unwrap().parse().unwrap();
    let longest = last.draw.max;
    assert!(
        2.0 * longest < drawn,
        "{longest} ms for one picture in {drawn} ms"
    );
}

#[test]
fn what_is_no_change_of_a_song_is_refused() {
    let root = root("refuse");
    let mut service = root.start();
    service.until(|_| true);
    let song: Song = get(&service, "/902").read();
    let good = json(&beats(&song.version, 6.0));
    let asked = json(&question(beats(&song.version, 6.0)));
    // A page of a stranger can send a text, but not say that it is JSON.
    for (method, path, body) in [
        ("PUT", "/902", &good),
        ("POST", "/902/look", &asked),
        ("POST", "/902/film", &asked),
        ("POST", "/902/sound", &asked),
    ] {
        let stranger = ask(&service, method, path, "text/plain", body);
        assert!(stranger.is(415), "{path}: {}", stranger.head);
        let missing = ask(&service, method, &path.replace("902", "903"), JSON, body);
        assert!(missing.is(404), "{path}: {}", missing.head);
        assert_eq!(missing.text(), "there is no file of song 903");
        let empty = ask(&service, method, path, JSON, "{}");
        assert!(empty.is(422), "{path}: {}", empty.head);
    }
    assert!(get(&service, "/903").is(404));
    assert!(get(&service, "/903/takes").is(404));
    assert!(get(&service, "/903/course").is(404));
    // Songs have numbers, not paths.
    for path in ["/..%2Fconfig", "/902.toml", "/-1", "/70000"] {
        assert!(get(&service, path).is(400), "{path}");
    }
    let wrong = beats(&song.version, -1.0);
    let wrong = ask(&service, "PUT", "/902", JSON, &json(&wrong));
    assert!(
        wrong.is(422) && wrong.text().contains("`beats`"),
        "{}",
        wrong.text()
    );
    let nowhere = Question {
        number: 7,
        ..question(beats(&song.version, 6.0))
    };
    let nowhere = ask(&service, "POST", "/902/film", JSON, &json(&nowhere));
    assert!(nowhere.is(422), "{}", nowhere.head);
    assert_eq!(nowhere.text(), "song 902 has no main phrase 7");
    assert!(!nowhere.head.contains(ELSEWHERE), "{}", nowhere.head);
    // The page has words of its own for what can be changed only in the file.
    let table = WORKED.replace("motion = [\"land\"]", "motion.use = \"land\"");
    root.write("songs/903.toml", &table.replace("902", "903"));
    let song: Song = get(&service, "/903").read();
    let mut away = beats(&song.version, 2.0);
    away.changes[0].motion = Some(vec![]);
    let away = ask(&service, "PUT", "/903", JSON, &json(&away));
    assert!(away.is(422), "{}", away.head);
    let phrase = format!("{ELSEWHERE}: {{\"phrase\":[\"main\",1]}}");
    assert!(away.head.contains(&phrase), "{}", away.head);
    assert!(away.text().contains("only be changed there"));
    let file = std::fs::read_to_string(root.path.join("songs/902.toml")).unwrap();
    assert_eq!(file, WORKED);
}

#[test]
fn the_pages_for_preparation_are_there() {
    let root = root("pages");
    let mut service = root.start();
    service.until(|_| true);
    for path in ["/prepare", "/prepare/902"] {
        let (head, body) = service.get(path).unwrap();
        assert!(head.starts_with("http/1.1 200"), "{path}: {head}");
        assert!(body.contains("<!doctype html>"), "{path}");
    }
}

#[test]
fn the_sung_words_of_a_song_are_given_for_the_set_of_the_band() {
    let root = root("words");
    let timed = WORKED.replace("beats = 2\n", "beats = 2\nsung = [0.25, 1]\n");
    root.write(
        "songs/902.toml",
        &format!("{timed}\n[course]\nmain = [[4, 1], [8, 2]]\n"),
    );
    let mut service = root.start();
    service.until(|s| s.songs.ready.len() == 3 && !s.songs.preparing);
    let words: serde_json::Value = get(&service, "/902/words").read();
    // Nobody knows when the second text is sung.
    let expected = serde_json::json!({
        "lines": [{ "text": "Radujme sa!", "beat": 4.25, "to": 7.0 }],
        "words": [
            { "text": "Radujme", "beat": 4.25, "to": 5.0 },
            { "text": "sa!", "beat": 5.0, "to": 7.0 },
        ],
    });
    assert_eq!(words, expected);
    assert!(get(&service, "/999/words").is(404));
}
