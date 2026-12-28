//! With recordings, notes and songs made up by hand. The texts are public-domain carols.

use super::*;
use crate::bench::{Bench, parse};
use crate::recording::START;
use crate::testing::{Folder, drums, other, struck, tone};

/// Half a second a beat. The third passage of eight beats has motions of its own.
const SONG: &str = r#"
number = 900
title = "Koleda"
bpm = 120
[[part]]
from = 16
to = 24
motion = []
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
beats = 4
[[main]]
number = 2
text = "Radujme sa!"
[[second]]
number = 1
text = "Veseľme sa!"
"#;

/// Song 900 from ten seconds before the recording of 18:00 on.
const NOTES: &str = "\
2026-12-22T17:59:50Z 12 4 100  # deck 6
2026-12-22T17:59:58Z 14 0 100  # main 1
2026-12-22T18:00:01.5Z 14 0 100  # main 1
2026-12-22T18:00:04Z 14 1 100  # main 2
2026-12-22T18:00:04.25Z at 900 16.5 120
2026-12-22T18:00:07.5Z 14 0 100  # main 1
2026-12-22T18:00:12Z 14 1 100  # main 2
";

/// What the hall hears in this second of a recording: every one is as loud as no other.
fn loud(second: usize) -> f32 {
    0.02 * (second + 1) as f32
}

struct Site {
    folder: Folder,
    bench: Bench,
}

impl Site {
    fn new(name: &str) -> Site {
        let folder = Folder::new(&format!("takes-{name}"));
        folder.write("songs/900.toml", SONG);
        folder.write("decks.toml", "6 = 900\n7 = 901");
        folder.write("logs/notes.2026-12-22.txt", NOTES);
        let bench = Bench::new(folder.0.clone());
        Site { folder, bench }
    }

    fn sound(&self, name: &str, samples: &[f32]) {
        let name = format!("recordings/2026-12-{name}");
        // For its folder.
        self.folder.write(&name, "");
        self.folder.write_sound(&name, samples);
    }

    /// A recording with a deep tone from the fifth second on for the motions.
    fn record(&self, name: &str, seconds: usize) {
        let hall = (0..seconds).flat_map(|second| vec![loud(second); 48_000]);
        self.sound(&format!("{name}Z.wav"), &hall.collect::<Vec<_>>());
        self.sound(&format!("{name}Z.motions.wav"), &tone(5.0, seconds as f64));
    }

    fn song(&self) -> Song {
        parse(&self.bench.read(900, 0).unwrap()).unwrap()
    }

    /// For each phrase the times after 18:00 at which it began, or why there is none.
    fn list(&self) -> Vec<Result<Vec<f64>, Lack>> {
        let told = self.takes().phrases.into_iter().map(|taken| {
            let places = taken.places.iter();
            let places = places.map(|take| (take.at - micros(at(0.0))) as f64 / 1e6);
            match taken.lack {
                Some(lack) => Err(lack),
                None => Ok(places.collect()),
            }
        });
        told.collect()
    }

    fn takes(&self) -> Told {
        let library = self.bench.open().unwrap().1;
        self.bench.takes().list(&library, &self.song())
    }

    /// A phrase of the main track by its place in the file, played so many seconds after 18:00.
    fn hear(&self, song: &Song, place: usize, seconds: f64) -> Result<Played, Lack> {
        let library = self.bench.open().unwrap().1;
        let phrase = (Track::Main, &song.main[place]);
        let moment = micros(at(seconds));
        let takes = self.bench.takes();
        let played = takes.hear(&library, song, phrase, moment, || true)?;
        Ok(played.expect("somebody waits for it"))
    }
}

/// So many seconds after 18:00.
fn at(seconds: f64) -> SystemTime {
    let start = ws_wire::file::stamped("2026-12-22T18-00-00.000000Z").unwrap();
    SystemTime::from(start) + Duration::from_secs_f64(seconds)
}

/// The left side of a WAV file.
fn left(wav: &[u8]) -> Vec<f32> {
    let samples = hound::WavReader::new(wav).unwrap().into_samples::<i16>();
    let left = samples.step_by(2).map(|sample| f32::from(sample.unwrap()));
    left.map(|sample| sample / 32_767.0).collect()
}

#[test]
fn every_phrase_is_told_with_its_places_in_the_newest_recording_of_the_song() {
    let site = Site::new("list");
    let nowhere = vec![Err(Lack::Song); 3];
    assert_eq!(site.list(), nowhere, "there is no recording");
    // Two that are of no use: before the song, and of a day without notes.
    site.record("22T17-00-00.000000", 20);
    site.record("24T18-00-00.000000", 20);
    assert_eq!(site.list(), nowhere);

    site.record("22T18-00-00.000000", 20);
    let expected = [Ok(vec![1.5, 7.5]), Ok(vec![4.0, 12.0]), Err(Lack::Phrase)];
    assert_eq!(site.list(), expected);
    let takes = site.takes().phrases;
    let tracks: Vec<_> = takes.iter().map(|one| (one.track, one.number)).collect();
    assert_eq!(
        tracks,
        [(Named::Main, 1), (Named::Main, 2), (Named::Second, 1)]
    );
    let facts = |place: usize| {
        let places = takes[place].places.iter();
        let facts = places.map(|take| (take.second, take.faster, take.passage));
        facts.collect::<Vec<_>>()
    };
    // Before AbleSet has told where it is, the song goes on from its note.
    assert_eq!(facts(0), [(11.5, 1.0, false), (11.5, 1.0, true)]);
    assert_eq!(facts(1), [(8.0, 1.0, true), (16.0, 1.0, false)]);

    // A recording goes up to its end and no further.
    site.record("22T18-00-00.000000", 12);
    assert_eq!(site.list()[1], Ok(vec![4.0]));
    // Another song in a newer one does not matter, this song does.
    site.folder
        .write("logs/notes.2026-12-23.txt", "2026-12-23T18:00:02Z 12 5 100");
    site.record("23T18-00-00.000000", 5);
    assert_eq!(site.list()[1], Ok(vec![4.0]));
    let again = "2026-12-23T18:00:02Z 12 4 100\n2026-12-23T18:00:03Z 9 0 100";
    site.folder.write("logs/notes.2026-12-23.txt", again);
    let day = 24.0 * 3600.0;
    let expected = [Err(Lack::Phrase), Err(Lack::Phrase), Ok(vec![day + 3.0])];
    assert_eq!(site.list(), expected);
}

#[test]
fn a_phrase_that_had_other_words_is_not_taken_for_the_one_of_today() {
    let site = Site::new("words");
    site.record("22T18-00-00.000000", 20);
    let before = SONG
        .replace("Radujme sa!", "Haj, haj")
        .replace("Pán", "pán!");
    // Corrected between the two places of phrase 2: the first one still had the old words.
    let kept = "songs/900.toml.2026-12-22T18-00-10.000000Z";
    site.folder.write(kept, &before);
    let expected = [Ok(vec![1.5, 7.5]), Ok(vec![12.0]), Err(Lack::Phrase)];
    assert_eq!(site.list(), expected, "only the words count");
    let kept = "songs/900.toml.2026-12-23T00-00-00.000000Z";
    site.folder.write(kept, &before);
    assert_eq!(site.list()[1], Err(Lack::Words));
    let song = site.song();
    let heard = site.hear(&song, 1, 12.0);
    assert_eq!(heard.err(), Some(Lack::Words));
    // A draft with those words is what was sung.
    let draft = parse(&before).unwrap();
    assert!(site.hear(&draft, 1, 12.0).is_ok());
}

#[test]
fn a_song_of_presenter_is_found_by_the_words_of_its_slides() {
    let site = Site::new("slides");
    let song = SONG.replace("bpm", "led_by = \"presenter\"\nbpm");
    // Presenter shows one text at a time.
    let song_text = song.replace("[[second]]\nnumber = 1", "[[main]]\nnumber = 3");
    site.folder.write("songs/900.toml", &song_text);
    let notes = "2026-12-22T17:59:00Z text 900 Koleda\n2026-12-22T18:00:01Z text 900 \n\
                 2026-12-22T18:00:02Z text 900 RADUJME sa\n2026-12-22T18:00:05Z text 900\n\
                 2026-12-22T18:00:08Z text 900 Veseľme sa!";
    site.folder.write("logs/notes.2026-12-22.txt", notes);
    site.record("22T18-00-00.000000", 20);
    let expected = [Err(Lack::Phrase), Ok(vec![2.0]), Ok(vec![8.0])];
    assert_eq!(site.list(), expected);
    let song = site.song();
    let played = site.hear(&song, 1, 2.0).unwrap();
    assert_eq!(played.length, 3.0, "until the next slide");
    // Text that is not saved yet, and the same when it is.
    let draft = parse(&std::fs::read_to_string(site.folder.0.join("songs/900.toml")).unwrap());
    let mut draft = draft.unwrap();
    draft.main[1].text = "Haj, haj".into();
    let heard = site.hear(&draft, 1, 2.0);
    assert_eq!(heard.err(), Some(Lack::Words));
    let kept = "songs/900.toml.2026-12-23T00-00-00.000000Z";
    site.folder.write(kept, &song_text);
    site.folder.write(
        "songs/900.toml",
        &song_text.replace("Radujme sa!", "Haj, haj"),
    );
    let expected = [Err(Lack::Phrase), Err(Lack::Words), Ok(vec![8.0])];
    assert_eq!(site.list(), expected);
    // The other way round: Presenter showed the words of today when the song still had others.
    let changed = song_text.replace("Radujme sa!", "Haj, haj");
    site.folder.write(kept, &changed);
    site.folder.write("songs/900.toml", &song_text);
    assert_eq!(site.list()[1], Ok(vec![2.0]));
    // Only an empty slide came: that is no song.
    let empty = "2026-12-22T18:00:01Z text 900";
    site.folder.write("logs/notes.2026-12-22.txt", empty);
    assert_eq!(site.list(), vec![Err(Lack::Song); 3]);
}

#[test]
fn a_phrase_sounds_as_it_did_at_its_place() {
    let site = Site::new("hear");
    site.record("22T18-00-00.000000", 20);
    let song = site.song();
    let folder = site.folder.0.join("recordings");
    let whole = folder.join("2026-12-22T18-00-00.000000Z.motions.wav");
    let whole = Recorded::read(&whole).unwrap();

    let first = site.hear(&song, 0, 1.5).unwrap();
    assert_eq!((first.length, first.beat, first.faster), (2.0, None, 1.0));
    let sounds = |played: &Played, seconds| played.sounds(seconds).map(|sound| sound.low);
    assert_eq!(sounds(&first, 1.0), [0.0; 2]);
    let wav = left(&first.wav().unwrap());
    assert_eq!(wav.len(), 96_000);
    let is_loud = |sample: f32, second| (sample - loud(second)).abs() < 1e-3;
    assert!(is_loud(wav[0], 1) && is_loud(wav[23_999], 1) && is_loud(wav[24_000], 2));
    assert!(is_loud(wav[95_999], 3));

    // Without a length of its own it is on until the next one. AbleSet told the beat later.
    let second = site.hear(&song, 1, 4.0).unwrap();
    assert_eq!((second.length, second.beat), (3.5, Some(16.0)));
    for seconds in [0.0, 0.5, 1.01, 1.02, 3.4] {
        let at = [4.0 + seconds, 4.0 + seconds - SHUTTER];
        assert_eq!(
            second.sounds(seconds),
            at.map(|at| whole.at(at)),
            "{seconds}"
        );
    }
    assert!(sounds(&second, 2.0)[0] > 0.9);
    assert_eq!(
        left(&second.wav().unwrap()).len(),
        88 * 1_920,
        "whole pictures"
    );
    // Nothing came after the last one, so it is as long as one alone: 8 beats.
    let last = site.hear(&song, 1, 12.0).unwrap();
    assert_eq!(last.length, 4.0);

    // There is no such place, neither for this phrase nor at all.
    for seconds in [1.5, 5.0] {
        let heard = site.hear(&song, 1, seconds);
        assert_eq!(heard.err(), Some(Lack::Phrase));
    }
}

#[test]
fn a_phrase_far_in_a_recording_is_heard_after_what_was_before_it() {
    let site = Site::new("far");
    let notes = "2026-12-22T18:00:00Z 12 4 100\n2026-12-22T18:00:00Z 14 0 100\n\
                 2026-12-22T18:01:10Z 14 1 100";
    site.folder.write("logs/notes.2026-12-22.txt", notes);
    // Quiet at first; what the hearing gets used to is in the minute before the phrase.
    let mut motions = tone(0.0, 80.0);
    motions.iter_mut().take(5 * 48_000).for_each(|s| *s = 0.0);
    site.sound("22T18-00-00.000000Z.wav", &vec![0.1; 80 * 48_000]);
    site.sound("22T18-00-00.000000Z.motions.wav", &motions);
    let song = site.song();
    let played = site.hear(&song, 1, 70.0).unwrap();
    let path = site
        .folder
        .0
        .join("recordings/2026-12-22T18-00-00.000000Z.motions.wav");
    let cut = |from, to| ws_sound::Cut {
        file: path.clone(),
        from,
        to,
    };
    let expected = Recorded::of(&[cut(10.0, 80.0)]).unwrap();
    for seconds in [0.0, 1.0, 3.9] {
        assert_eq!(played.sounds(seconds)[0], expected.at(60.0 + seconds));
    }
    // Before the first one there is nothing.
    let first = site.hear(&song, 0, 0.0).unwrap();
    assert_eq!(first.wav().unwrap().len(), 44 + 2 * 4 * 48_000);
}

#[test]
fn a_song_that_goes_over_midnight_is_known_by_the_notes_of_the_day_before() {
    let site = Site::new("midnight");
    let before = "2026-12-22T23:59:50Z 12 4 100";
    site.folder.write("logs/notes.2026-12-22.txt", before);
    site.folder
        .write("logs/notes.2026-12-23.txt", "2026-12-23T00:00:02Z 14 0 100");
    site.record("23T00-00-00.000000", 5);
    let takes = site.takes().phrases;
    assert_eq!(takes[0].places.len(), 1);
    assert_eq!(takes[0].places[0].second, 12.0);
}

#[test]
fn a_song_that_was_played_faster_has_a_shorter_film() {
    let site = Site::new("faster");
    let mut notes = String::from("2026-12-22T17:59:50Z 12 4 100\n");
    for tap in 0..8 {
        notes += &format!("2026-12-22T17:59:5{:.1}Z 1 69 100\n", f64::from(tap) * 0.4);
    }
    notes += "2026-12-22T18:00:01Z 14 0 100\n2026-12-22T18:00:04Z 14 1 100";
    site.folder.write("logs/notes.2026-12-22.txt", &notes);
    site.record("22T18-00-00.000000", 20);
    let takes = site.takes().phrases;
    assert!((takes[0].places[0].faster - 1.25).abs() < 1e-3);
    let song = site.song();
    let played = site.hear(&song, 0, 1.0).unwrap();
    assert!((played.faster - 1.25).abs() < 1e-3);
    assert!((played.length - 1.6).abs() < 1e-3, "{}", played.length);
    let alone = site.hear(&song, 1, 4.0).unwrap();
    assert!((alone.length - 3.2).abs() < 1e-3, "{}", alone.length);
}

#[test]
fn what_cannot_be_heard_has_a_reason() {
    let site = Site::new("lacks");
    let song = site.song();
    let hear = |place, seconds| site.hear(&song, place, seconds).err();
    assert_eq!(hear(0, 1.5), Some(Lack::Song));
    // Phrase 1 takes two seconds from 1.5 on.
    site.record("22T18-00-00.000000", 3);
    assert_eq!(hear(0, 1.5), Some(Lack::End));
    site.sound("22T18-00-00.000000Z.wav", &vec![0.2; 168_000]);
    site.sound("22T18-00-00.000000Z.motions.wav", &vec![0.0; 168_000]);
    assert_eq!(hear(0, 1.5), None, "drums that are silent are no lack");
    // It goes on meanwhile, and so does what was heard already.
    site.record("22T18-00-00.000000", 20);
    let wav = site.hear(&song, 0, 1.5).unwrap().wav().unwrap();
    assert!((left(&wav)[50_000] - loud(2)).abs() < 1e-3);

    let quiet = |level: f32| {
        let mut samples = vec![level; 20 * 48_000];
        // Loud is only what is after the film.
        samples[170_000..].fill(0.5);
        site.sound("22T18-00-00.000000Z.wav", &samples);
        site.bench.takes().last.lock().unwrap().take();
        hear(0, 1.5)
    };
    assert_eq!(quiet(0.0), Some(Lack::Silence));
    assert_eq!(quiet(NOTHING * 0.9), Some(Lack::Silence));
    assert_eq!(quiet(NOTHING), None);

    let motions = "recordings/2026-12-22T18-00-00.000000Z.motions.wav";
    std::fs::remove_file(site.folder.0.join(motions)).unwrap();
    site.bench.takes().last.lock().unwrap().take();
    assert_eq!(hear(0, 1.5), Some(Lack::Files));
}

#[test]
fn the_same_place_is_read_once() {
    let site = Site::new("once");
    site.record("22T18-00-00.000000", 20);
    let song = site.song();
    let hear = |place, seconds| site.hear(&song, place, seconds).unwrap().piece;
    let first = hear(0, 1.5);
    assert!(Arc::ptr_eq(&first, &hear(0, 1.5)));
    let other = hear(1, 4.0);
    assert!(!Arc::ptr_eq(&first, &other));
    assert!(Arc::ptr_eq(&other, &hear(1, 4.0)));

    // Nobody waits any more: what is known is told, but nothing is read.
    let library = site.bench.open().unwrap().1;
    let unwanted = |seconds| {
        let phrase = (Track::Main, &song.main[1]);
        let takes = site.bench.takes();
        let played = takes.hear(&library, &song, phrase, micros(at(seconds)), || false);
        played.unwrap()
    };
    assert!(unwanted(12.0).is_none());
    assert!(Arc::ptr_eq(&other, &unwanted(4.0).unwrap().piece));
}

/// From the second second of the recording to the seventeenth: beats 0 to 30.
const PLAYED: &str = "\
2026-12-22T18:00:02.2Z at 900 0.4 120
2026-12-22T18:00:04Z 14 0 100  # main 1
2026-12-22T18:00:10Z 14 1 100  # main 2
2026-12-22T18:00:17.6Z at -
";

fn steps_of(course: &api::Course) -> (Vec<api::Step>, Vec<api::Step>) {
    (course.main.clone(), course.second.clone())
}

#[test]
fn the_course_of_a_song_is_that_of_the_newest_recording_with_its_wave() {
    let site = Site::new("course");
    site.folder.write("logs/notes.2026-12-22.txt", PLAYED);
    site.record("22T18-00-00.000000", 20);
    let heard = || site.bench.takes().course(&site.song());
    let first = heard().unwrap();
    assert_eq!(first.zero, micros(at(2.0)));
    assert_eq!((first.bpm, first.from, first.to), (120.0, 0.4, 30.0));
    let main = vec![(4.0, 1), (16.0, 2)];
    assert_eq!(steps_of(&first.course), (main.clone(), vec![]));
    // From 2.2 to 17 seconds; each second is as loud as no other, and the last one is the loudest.
    assert_eq!(first.wave.len(), WAVE);
    assert_eq!(first.wave[WAVE - 1], 255);
    let least = f64::from(loud(2)) / f64::from(loud(16)) * 255.0;
    assert_eq!(first.wave[0], least as u8);
    assert!(first.wave.is_sorted());
    assert_eq!(heard().unwrap(), first, "it is kept");

    // It is played again without a recording: that has no sound, so the old one stays.
    let later = PLAYED.replace("12-22T", "12-23T").replace("14 0 ", "9 0 ");
    site.folder.write("logs/notes.2026-12-23.txt", &later);
    assert_eq!(heard().unwrap(), first);
    // And with one, of a hall in which nothing is heard.
    site.sound("23T18-00-00.000000Z.wav", &[0.0; 20 * 48_000]);
    let newest = heard().unwrap();
    assert_eq!(steps_of(&newest.course), (vec![(16.0, 2)], vec![(4.0, 1)]));
    assert!(newest.wave.is_empty());
}

#[test]
fn a_whole_song_is_heard_once_for_all_its_places() {
    let site = Site::new("playback");
    site.folder.write("logs/notes.2026-12-22.txt", PLAYED);
    site.record("22T18-00-00.000000", 20);
    let (song, takes) = (site.song(), site.bench.takes());
    let zero = micros(at(2.0));
    let playback = |part| takes.playback(&song, zero, part);
    let first = playback((4.0, 3.0)).unwrap();
    assert_eq!((first.bpm, first.to), (120.0, 30.0));
    assert_eq!(steps(&first.course).main, [(4.0, 1), (16.0, 2)]);
    // Beat 0 was two seconds after the start of the recording.
    let file = "recordings/2026-12-22T18-00-00.000000Z.motions.wav";
    let whole = Recorded::read(&site.folder.0.join(file)).unwrap();
    for seconds in [0.0, 2.9, 3.1, 7.7, 14.9] {
        let [now, before] = first.sounds(seconds).unwrap();
        assert_eq!(now, whole.at(2.0 + seconds), "at {seconds}");
        assert_eq!(before, whole.at(2.0 + seconds - SHUTTER));
    }
    let quiet = first.sounds(17.0).unwrap()[0].low;
    assert!(quiet < 0.01, "after its end it is quiet: {quiet}");

    // The same time up to the last beat, and behind it when there is nothing new.
    for part in [(24.0, 3.0), (24.0, 3.1), (90.0, 1.0)] {
        assert!(Arc::ptr_eq(&first, &playback(part).unwrap()), "{part:?}");
    }
    let other = takes.playback(&song, zero + 1, (0.0, 1.0));
    assert_eq!(other.err(), Some(Lack::Song));
    // The song goes on: what is behind the end so far is heard as soon as somebody wants it.
    let longer = PLAYED.replace("18:00:17.6Z", "18:00:19.6Z");
    site.folder.write("logs/notes.2026-12-22.txt", &longer);
    let known = playback((4.0, 3.0)).unwrap();
    assert_eq!(known.to, 30.0, "as long as that is enough");
    assert_eq!(playback((28.5, 0.5)).unwrap().to, 30.0);
    assert_eq!(playback((0.5, 15.0)).unwrap().to, 34.0, "half a beat more");
    // Another song is not this one, even if it was played at the same time.
    let another = Song {
        number: 901,
        ..song.clone()
    };
    let another = takes.playback(&another, zero, (4.0, 3.0));
    assert_eq!(another.err(), Some(Lack::Song));
}

#[test]
fn the_passages_are_told_with_how_loud_they_were_and_how_often_the_drums_hit() {
    let site = Site::new("passages");
    site.folder.write("logs/notes.2026-12-22.txt", PLAYED);
    // From the second second on that is the song: four seconds soft, four loud, then soft and loud.
    let strong = |second: usize| match second {
        2..=5 | 10 | 11 => 0.05,
        _ => 0.2,
    };
    let hiss = |second: usize| {
        let tone = move |i: usize| (i as f32 * 0.13).sin() * strong(second);
        (0..48_000).map(tone)
    };
    let hall: Vec<f32> = (0..20).flat_map(hiss).collect();
    site.sound("22T18-00-00.000000Z.wav", &hall);
    // The bass drum on each beat of the second passage and of the half of the third one, nearly in
    // time, and nothing else: a deep tone, a knock and a click.
    let mut drums = vec![0.0_f32; 20 * 48_000];
    for beat in 8..20 {
        let from = 96_000 + beat * 24_000 + beat * 523 % 1_920;
        for (i, sample) in drums[from..from + 9_600].iter_mut().enumerate() {
            let i = i as f32;
            let tone = |hertz: f32, long: f32| {
                (-i / long).exp() * (i * hertz * std::f32::consts::TAU / 48_000.0).sin()
            };
            *sample =
                0.4 * tone(60.0, 2_400.0) + 0.3 * tone(180.0, 1_200.0) + 0.2 * tone(3_000.0, 150.0);
        }
    }
    site.sound("22T18-00-00.000000Z.motions.wav", &drums);
    let begins = [0.0, 8.0, 16.0, 24.0, 34.0];
    let takes = site.bench.takes();
    let heard = takes.passages(&site.song(), &begins).unwrap();
    // The band did not play the fourth one to its end, and what stands after it not at all.
    assert_eq!((heard.len(), heard[4]), (5, None));
    let heard: Vec<Passage> = heard.into_iter().flatten().collect();
    let ends: Vec<_> = heard.iter().map(|one| (one.from, one.to)).collect();
    assert_eq!(ends, [(0.4, 8.0), (8.0, 16.0), (16.0, 24.0), (24.0, 30.0)]);
    let loud = [[-12.0, -12.0], [0.0, 0.0], [-12.0, 0.0], [0.0, 0.0]];
    for (one, loud) in heard.iter().zip(loud) {
        let far = [0, 1].map(|half| (one.loud[half] - loud[half]).abs());
        assert!(far.iter().all(|far| *far < 1.5), "{one:?}");
    }
    let hits: Vec<f64> = heard.iter().map(|one| one.hits.unwrap()).collect();
    assert_eq!(hits, [0.0, 1.0, 0.5, 0.0]);
    // Two that begin at the same beat: nothing was played in the first one.
    let twice = takes.passages(&site.song(), &[8.0, 8.0, 16.0]).unwrap();
    let there: Vec<bool> = twice.iter().map(Option::is_some).collect();
    assert_eq!(there, [false, true, true]);
    // Of this one three beats of thirteen were played.
    let cut = takes.passages(&site.song(), &[27.0, 40.0]).unwrap();
    assert_eq!(cut, [None, None]);
    // Nobody can say it of a song that was not played.
    let other = Song {
        number: 901,
        ..site.song()
    };
    assert_eq!(takes.passages(&other, &begins).err(), Some(Lack::Song));
}

#[test]
fn a_song_without_a_recording_has_its_course_and_no_sound() {
    let site = Site::new("playback-notes");
    site.note("0 at 900 0 120\n5 14 0 100\n20 at -");
    let song = site.song();
    let takes = site.bench.takes();
    let zero = takes.course(&song).unwrap().zero;
    let playback = takes.playback(&song, zero, (0.0, 1.0)).unwrap();
    assert_eq!(steps(&playback.course).main, [(10.0, 1)]);
    assert!(playback.sounds(5.0).is_none());
}

impl Site {
    /// The song as [`PLAYED`] has it on a day of December, while the hall heard `hall`.
    fn play(&self, day: u8, hall: &[f64]) {
        let notes = PLAYED.replace("12-22T", &format!("12-{day}T"));
        let file = format!("logs/notes.2026-12-{day}.txt");
        self.folder.write(&file, &notes);
        let name = format!("{day}T18-00-00.000000Z");
        self.sound(&format!("{name}.wav"), &struck(20, hall));
        self.sound(&format!("{name}.motions.wav"), &struck(20, &drums()));
    }
}

#[test]
fn a_recording_with_other_music_is_not_taken_for_the_song() {
    let site = Site::new("foreign");
    // The hall is a little behind the drums.
    let late: Vec<f64> = drums().into_iter().map(|hit| hit + 0.04).collect();
    site.play(22, &late);
    site.play(23, &other());
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert_eq!(
        heard.zero,
        micros(at(2.0)),
        "the newest one is not the band"
    );
    assert!(!heard.wave.is_empty() && !heard.foreign);
    assert_eq!(site.list()[0], Ok(vec![4.0]));
    // The band again: that is the newest one now.
    site.play(24, &late);
    let day = 48.0 * 3600.0;
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert_eq!(heard.zero, micros(at(day + 2.0)));
    assert_eq!(site.list()[0], Ok(vec![day + 4.0]));
    // A person takes that one away and lays the voices alone beside the notes of the 23rd.
    let newest = "recordings/2026-12-24T18-00-00.000000Z.wav";
    std::fs::remove_file(site.folder.0.join(newest)).unwrap();
    site.sound("23T17-59-59.000000Z.wav", &struck(21, &other()));
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert_eq!(heard.zero, micros(at(day / 2.0 + 2.0)));
    assert!(!heard.wave.is_empty());
}

#[test]
fn the_song_after_it_does_not_count() {
    let site = Site::new("foreign-before");
    site.play(22, &other());
    // The hall is opened, and the band goes on with another song.
    let next = drums().into_iter().map(|hit| hit + 30.0);
    let both = |first: Vec<f64>| first.into_iter().chain(next.clone()).collect::<Vec<_>>();
    let name = "22T18-00-00.000000Z";
    site.sound(&format!("{name}.wav"), &struck(50, &both(other())));
    site.sound(&format!("{name}.motions.wav"), &struck(50, &both(drums())));
    assert_eq!(site.list(), vec![Err(Lack::Foreign); 3]);
}

#[test]
fn of_a_song_with_other_music_there_is_no_sound_but_it_moves_by_its_drums() {
    let site = Site::new("foreign-alone");
    site.play(22, &other());
    let (song, takes) = (site.song(), site.bench.takes());
    let heard = takes.course(&song).unwrap();
    assert_eq!((heard.from, heard.to), (0.4, 30.0));
    assert!(heard.wave.is_empty() && heard.foreign);
    let foreign = Some(Lack::Foreign);
    assert_eq!(takes.heard(&song, heard.zero).err(), foreign);
    assert_eq!(takes.passages(&song, &[0.0, 8.0]).err(), foreign);
    let playback = takes.playback(&song, heard.zero, (0.0, 4.0)).unwrap();
    assert!(playback.sounds(1.0).unwrap()[0].high > 0.0);
    assert_eq!(site.list(), vec![Err(Lack::Foreign); 3]);
    assert_eq!(site.hear(&song, 0, 4.0).err(), foreign);
}

impl Site {
    /// The only notes there are: lines `SECONDS WHAT`, from an hour ago on.
    fn note(&self, lines: &str) {
        self.note_before(time::Duration::HOUR, lines);
    }

    fn note_before(&self, before: time::Duration, lines: &str) {
        let now = time::OffsetDateTime::now_utc() - before;
        let line = |line: &str| {
            let Some((seconds, what)) = line.split_once(' ').filter(|_| line != START) else {
                return format!("{line}\n");
            };
            let at = now + time::Duration::seconds(seconds.parse().unwrap());
            let at = at.format(&time::format_description::well_known::Rfc3339);
            format!("{} {what}\n", at.unwrap())
        };
        let lines: String = lines.lines().map(line).collect();
        // Those of the other tests are of a day that is not long ago, or that will be.
        self.folder.write("logs/notes.2026-12-22.txt", "");
        let file = format!("logs/notes.{}.txt", now.date());
        self.folder.write(&file, &lines);
    }
}

#[test]
fn without_a_recording_the_notes_alone_tell_the_course() {
    let site = Site::new("course-notes");
    site.note("");
    assert_eq!(site.bench.takes().course(&site.song()), None);
    site.note("0 at 900 0 120\n5 14 0 100\n20 at -");
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert_eq!(steps_of(&heard.course), (vec![(10.0, 1)], vec![]));
    assert!(heard.wave.is_empty());
    let sound = site.bench.takes().heard(&site.song(), heard.zero);
    assert_eq!(sound.err(), Some(Lack::Song));
}

#[test]
fn the_notes_of_a_month_are_looked_through() {
    let before = |days| {
        let site = Site::new(&format!("course-{days}"));
        site.note_before(
            time::Duration::days(days),
            "0 at 900 0 120\n5 14 0 100\n20 at -",
        );
        site.bench.takes().course(&site.song()).is_some()
    };
    assert_eq!([before(28), before(32)], [true, false]);
}

#[test]
fn a_song_that_wall_songs_did_not_see_end_is_as_long_as_what_it_heard() {
    let site = Site::new("course-cut");
    // It was off when the song ended, and half an hour later AbleSet does not play.
    site.note("0 at 900 0 120\n2 14 0 100\n8 14 1 100\n# start\n1800 at -");
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert_eq!(heard.to.round(), 16.0);
    assert_eq!(steps_of(&heard.course).0, [(4.0, 1), (16.0, 2)]);
}

#[test]
fn a_song_during_which_ableset_was_away_and_then_wall_songs_ends_where_it_was_known() {
    let site = Site::new("course-away");
    site.note("0 at 900 0 120\n2 14 0 100\n6 at ?\n8 14 1 100\n# start\n1800 at -");
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert!((heard.to - 10.8).abs() < 0.1, "{}", heard.to);
    assert_eq!(steps_of(&heard.course).0, [(4.0, 1)]);
}

#[test]
fn a_piece_of_a_song_does_not_take_the_place_of_the_whole() {
    let site = Site::new("course-piece");
    site.folder.write("logs/notes.2026-12-22.txt", PLAYED);
    site.record("22T18-00-00.000000", 20);
    // The next day the band tries only beats 14 to 22, and the second track.
    let piece = "2026-12-23T18:00:02Z at 900 14 120\n2026-12-23T18:00:03Z 9 0 100\n\
                 2026-12-23T18:00:06.6Z at -\n";
    site.folder.write("logs/notes.2026-12-23.txt", piece);
    site.record("23T18-00-00.000000", 10);
    let heard = site.bench.takes().course(&site.song()).unwrap();
    assert_eq!((heard.zero, heard.to), (micros(at(2.0)), 30.0));
    let main = vec![(4.0, 1), (16.0, 2)];
    assert_eq!(steps_of(&heard.course), (main, vec![]));
}

#[test]
fn a_song_is_heard_from_its_beginning_to_its_end() {
    let site = Site::new("heard");
    site.folder.write("logs/notes.2026-12-22.txt", PLAYED);
    site.record("22T18-00-00.000000", 20);
    let zero = micros(at(2.0));
    let heard = |zero| site.bench.takes().heard(&site.song(), zero);
    let whole = heard(zero).ok().unwrap();
    let wav = left(&whole.bytes(0..whole.size()).unwrap());
    // From 2.2 to 17 seconds.
    assert!(wav.len().abs_diff(710_400) <= 1, "{}", wav.len());
    for second in 3..17 {
        let sample = wav[((second as f64 + 0.5 - 2.2) * 48_000.0) as usize];
        assert!((sample - loud(second)).abs() < 1e-3, "{second}: {sample}");
    }
    // It is played again: the page asks for a time that is not the newest any more.
    assert_eq!(heard(zero + 1).err(), Some(Lack::Song));
}
