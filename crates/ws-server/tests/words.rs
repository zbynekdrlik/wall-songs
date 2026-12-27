//! `wall-songs words` with the real program and the small network of `ws-words`.

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use ws_api::prepare::course::Course;
use ws_api::prepare::sung::{Ask, Sung, Timed, Why};
use ws_server::sung::{Question, Singing};
use ws_words::Line;

const RATE: u32 = 48_000;

fn network() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../ws-words/tests/data")
}

fn words(question: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_wall-songs"))
        .arg("words")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut asked = child.stdin.take().unwrap();
    asked.write_all(question.as_bytes()).unwrap();
    drop(asked);
    child.wait_with_output().unwrap()
}

/// A tone that climbs, on both sides, in a file that is removed at the end.
struct Sound(PathBuf);

impl Sound {
    fn new(name: &str, seconds: u32) -> Sound {
        let name = format!("wall-songs-words-{name}-{}.wav", std::process::id());
        let path = std::env::temp_dir().join(name);
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..seconds * RATE {
            let time = f64::from(i) / f64::from(RATE);
            let tone = (std::f64::consts::TAU * (110.0 * time + 40.0 * time * time)).sin();
            for _ in 0..2 {
                wav.write_sample((tone * 9_000.0) as i16).unwrap();
            }
        }
        wav.finalize().unwrap();
        Sound(path)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_file(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}

#[test]
fn it_says_how_far_it_is_and_then_where_the_words_are() {
    let sound = Sound::new("whole", 31);
    let ask = |lines: Value| {
        let question = json!({
            "network": network(),
            // 28 seconds of it: that is two pieces for the network.
            "sound": [[sound.0, 1.0, 15.0], [sound.0, 16.0, 30.0]],
            "lines": lines,
        });
        let done = words(&question.to_string());
        assert!(done.status.success(), "{done:?}");
        let news = String::from_utf8(done.stdout).unwrap();
        let news = news.lines().map(|line| serde_json::from_str(line).unwrap());
        news.collect::<Vec<Value>>()
    };
    let news = ask(json!([
        { "words": ["doba", "sa"], "from": 2.0, "to": 5.0, "due": 2.0 },
        { "words": ["mám"], "from": 26.0, "to": 40.0, "due": 26.0 },
    ]));
    assert_eq!(news.len(), 3, "{news:?}");
    assert_eq!(news[0], json!({ "heard": 0.0 }));
    let part = news[1]["heard"].as_f64().unwrap();
    assert!((part - 26.0 / 28.0).abs() < 1e-3, "{part}");
    let found = news[2]["found"].as_array().unwrap();
    let begins = |line: usize, word: usize| found[line]["words"][word].as_f64().unwrap();
    assert!(begins(0, 0) >= 2.0 && begins(0, 0) < begins(0, 1) && begins(0, 1) < 5.0);
    assert!(begins(1, 0) >= 26.0 && begins(1, 0) < 28.0, "{found:?}");
    assert!((0.0..=1.0).contains(&found[1]["sure"].as_f64().unwrap()));

    let late = ask(json!([{ "words": ["mám"], "from": 30.0, "to": 40.0, "due": 30.0 }]));
    assert_eq!(
        late[2],
        json!({ "found": null }),
        "after the end of the sound"
    );
}

#[test]
fn it_says_what_it_cannot_use() {
    let told = |question: &str| {
        let done = words(question);
        assert!(!done.status.success() && done.stdout.is_empty(), "{done:?}");
        String::from_utf8(done.stderr).unwrap()
    };
    assert!(told("yes").contains("the question cannot be read: "));
    let question = |sound: Value, network: &Path| {
        json!({ "network": network, "sound": sound, "lines": [] }).to_string()
    };
    let nowhere = Path::new("/nowhere");
    assert!(told(&question(json!([]), nowhere)).contains("there is no sound"));
    assert!(told(&question(json!([["/no.wav", 0.0, 1.0]]), nowhere)).contains("/no.wav: "));
}

/// Asks for one word in so many seconds of a sound; what is found is in `unsure`.
struct Asker(Singing);

impl Asker {
    fn ask(&self, song: u16, sound: &Sound, zero: u64, line: (f64, f64)) -> Sung {
        self.of(song, sound, zero, line, network())
    }

    fn of(
        &self,
        song: u16,
        sound: &Sound,
        zero: u64,
        (from, to): (f64, f64),
        network: PathBuf,
    ) -> Sung {
        let ask = Ask {
            zero,
            course: Course::default(),
        };
        let words = vec!["mám".to_string()];
        let question = Question {
            network,
            sound: vec![(sound.0.clone(), 0.0, 60.0)],
            lines: vec![Line {
                words,
                from,
                to,
                due: from,
            }],
        };
        let then = |found: Vec<ws_words::Sung>| {
            let track = ws_api::prepare::Track::Main;
            Ok(Timed {
                unsure: found.iter().map(|one| (track, one.words[0])).collect(),
                ..Timed::default()
            })
        };
        let program = Path::new(env!("CARGO_BIN_EXE_wall-songs"));
        self.0.begin(program, song, (ask, question), then).unwrap()
    }

    fn end(&self, song: u16) -> Sung {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            match self.0.state(song).unwrap() {
                Sung::Heard(_) => assert!(Instant::now() < end, "it does not come to an end"),
                state => return state,
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

const BUSY: Sung = Sung::Heard(0.0);

#[test]
fn one_song_at_a_time_is_listened_to() {
    let sound = Sound::new("one", 2);
    let asker = Asker(Singing::default());
    assert_eq!(asker.0.state(1), None);
    assert_eq!(asker.ask(1, &sound, 5, (0.0, 1.0)), BUSY);
    let Sung::Timed(first) = asker.end(1) else {
        panic!("{:?}", asker.end(1));
    };
    let (_, at) = first.unsure[0];
    assert!((0.0..1.0).contains(&at), "{at}");
    // The same question has its answer, another one is another work.
    let known = Sung::Timed(first);
    assert_eq!(asker.ask(1, &sound, 5, (0.0, 1.0)), known);
    assert_eq!(asker.0.state(2), None);
    assert_eq!(asker.ask(1, &sound, 6, (0.0, 1.0)), BUSY);
    assert_eq!(asker.ask(1, &sound, 6, (1.0, 2.0)), BUSY);
    assert_eq!(asker.ask(2, &sound, 6, (1.0, 2.0)), BUSY);
    assert_eq!(asker.0.state(1), None, "nobody waits for it any more");
    asker.0.end(1);
    assert!(matches!(asker.end(2), Sung::Timed(_)));
    asker.0.end(2);
    assert_eq!(asker.0.state(2), None);
}

#[test]
fn it_ends_when_the_band_begins_to_play() {
    let sound = Sound::new("plays", 2);
    let asker = Asker(Singing::default());
    asker.0.plays(false);
    assert_eq!(asker.ask(1, &sound, 5, (0.0, 1.0)), BUSY);
    asker.0.plays(true);
    let playing = Sung::Failed(Why::Playing);
    assert_eq!(asker.0.state(1), Some(playing.clone()));
    assert_eq!(asker.ask(1, &sound, 5, (0.0, 1.0)), playing);
    // What was found before that stays.
    asker.0.plays(false);
    assert_eq!(asker.ask(1, &sound, 5, (0.0, 1.0)), BUSY);
    let found = asker.end(1);
    assert!(matches!(found, Sung::Timed(_)));
    asker.0.plays(true);
    assert_eq!(asker.0.state(1), Some(found));
}

#[test]
fn it_says_why_there_is_no_answer() {
    let sound = Sound::new("why", 2);
    let asker = Asker(Singing::default());
    assert_eq!(asker.ask(1, &sound, 5, (5.0, 6.0)), BUSY);
    assert_eq!(asker.end(1), Sung::Failed(Why::Order));
    let nowhere = PathBuf::from("/nowhere");
    assert_eq!(asker.of(1, &sound, 5, (0.0, 1.0), nowhere), BUSY);
    assert_eq!(asker.end(1), Sung::Failed(Why::Broken));
    // After that the same question is a new work.
    assert_eq!(asker.ask(1, &sound, 5, (5.0, 6.0)), BUSY);
}
