//! The songs go at a beat a second, and the loops have one colour a picture, so what has to be
//! seen at a place can be said by hand. The texts are public-domain carols.

use super::*;
use crate::bench::tests::{BAND, Root, close, corner, difference, light, picture_of, with_loops};
use crate::library::SAMPLE_THEME;
use crate::testing::{sound, tone};
use ws_engine::Still;

/// Red and green take turns in the first background, 13 pictures each; the second one is blue.
const SONG: &str = r#"
number = 900
title = "Koleda"
bpm = 60
motion = []
[course]
main = [[1, 1], [3, 0], [9, 1]]
second = [[10, 7]]
background = [[0, 2], [4, 3], [5, 3], [8, 5], [9, 2]]
[[main]]
number = 1
text = "Radujme sa!"
[[second]]
number = 7
text = "Haj"
[[background]]
number = 2
loops = [{ file = "red.mov" }]
[[background]]
number = 3
loops = [{ file = "Blue.mov" }]
[[background]]
number = 5
loops = [{ file = "Gone.mov" }]
"#;

/// The same without anything behind the texts.
fn dark() -> String {
    let background = SONG.lines().find(|line| line.starts_with("background"));
    let (song, _) = SONG.split_once("[[background]]").unwrap();
    song.replace(background.unwrap(), "")
}

fn stretch(song: &str, beat: f64, count: u32) -> Stretch {
    Stretch {
        song: song.into(),
        beat,
        count,
        rate: RATE,
        playback: None,
    }
}

fn film(bench: &Bench, stretch: &Stretch) -> Film {
    bench.stretch(stretch, || true).unwrap().unwrap()
}

/// The first picture at a beat.
fn at(bench: &Bench, song: &str, beat: f64) -> Still {
    picture_of(&film(bench, &stretch(song, beat, 1)), 0)
}

#[test]
fn a_place_of_a_song_has_the_background_that_the_course_has_there() {
    let (_root, bench) = with_loops("stretch-behind");
    let seen = |beat| corner(&at(&bench, SONG, beat));
    // It is there after a third of a second, and the loop goes by the second of the song.
    close(seen(0.0), [0, 0, 0]);
    close(seen(0.2), [153, 0, 0]);
    close(seen(0.4), [255, 0, 0]);
    close(seen(2.2), [255, 0, 0]);
    close(seen(2.7), [0, 255, 0]);
    // The next one comes over it.
    close(seen(5.0), [0, 128, 128]);
    close(seen(5.75), [0, 32, 223]);
    close(seen(6.2), [0, 0, 255]);
    // One whose loop is not there is dark, and the next one comes over all that is still seen.
    close(seen(9.0), [0, 0, 128]);
    close(seen(9.5), [64, 0, 48]);
    close(seen(11.2), [0, 255, 0]);
    // In another tempo the beat is another second of the song.
    let twice = SONG.replace("bpm = 60", "bpm = 120");
    close(corner(&at(&bench, &twice, 1.2)), [0, 255, 0]);
    // A song that cuts from one to the next begins with a cut.
    let cut = SONG.replace("bpm = 60", "bpm = 6000");
    close(corner(&at(&bench, &cut, 2.0)), [255, 0, 0]);
}

#[test]
fn a_background_that_gets_calm_keeps_its_lowest_light() {
    let (_root, bench) = with_loops("stretch-calm");
    let song = SONG.replace(
        "[[0, 2], [4, 3], [5, 3], [8, 5], [9, 2]]",
        "[[0, 2], [4, 0], [12, 2]]",
    );
    let song = song.replace(
        "[{ file = \"red.mov\" }]",
        "[{ file = \"red.mov\" }, { file = \"Blue.mov\" }]",
    );
    let seen = |beat| corner(&at(&bench, &song, beat));
    // The loop is green in these seconds. The blue one over it goes away in four seconds.
    close(seen(3.8), [0, 255, 255]);
    close(seen(5.9), [0, 255, 134]);
    close(seen(8.2), [0, 255, 0]);
    close(seen(11.2), [0, 255, 0]);
    // It comes back over two beats.
    close(seen(13.1), [0, 255, 140]);
    close(seen(15.1), [0, 255, 255]);
}

#[test]
fn a_calm_drawing_does_not_jump_with_the_drums() {
    let root = Root::new("stretch-calm-drawing");
    let bench = root.bench();
    let drawn = "[[background]]\nnumber = 2\nloops = [{ live = \"waves\" }]\n\
                 [[background]]\nnumber = 5\nloops = [{ live = \"rays\" }]\n";
    // How much more light there is with a hit than shortly before the next one.
    let seen = |course: &str, beat| {
        let course = format!("[course]\nbackground = {course}");
        at(&bench, &(dark().replace("[course]", &course) + drawn), beat)
    };
    let jump = |course: &str| {
        let [hit, later] = [20.0, 20.9].map(|beat| {
            let still = seen(course, beat);
            let parts = still.rgba.iter().map(|part| f64::from(*part));
            parts.sum::<f64>()
        });
        hit / later
    };
    let (loud, calm) = (jump("[[0, 2]]"), jump("[[0, 2], [2, 0]]"));
    assert!(loud > 1.08 && (calm - 1.0).abs() < 0.03, "{loud} {calm}");
    // It goes on from where it was, and from there it wakes.
    let on = seen("[[0, 2]]", 20.9);
    let far = |course| difference(&seen(course, 20.9), &on);
    let (calm, awake) = (far("[[0, 2], [2, 0]]"), far("[[0, 2], [2, 0], [9, 2]]"));
    assert!(calm < 1.5 && awake < 0.1, "{calm} {awake}");
    let anew = far("[[0, 5], [9, 2]]");
    assert!(anew > 3.0, "{anew}");
}

#[test]
fn a_song_begins_with_the_first_background_of_its_course() {
    let (_root, bench) = with_loops("stretch-begins");
    let from_the_course = "[[0, 2], [4, 3], [5, 3], [8, 5], [9, 2]]";
    let seen = |course, beat| corner(&at(&bench, &SONG.replace(from_the_course, course), beat));
    // The same on the wall, where the one of the song before would be seen otherwise.
    close(seen("[[6, 3]]", 0.2), [0, 0, 153]);
    close(seen("[[6, 3]]", 2.0), [0, 0, 255]);
    close(seen("[[6, 0]]", 0.4), [255, 0, 0]);
    close(seen("[[0, 0], [6, 3]]", 5.0), [0, 0, 255]);
}

#[test]
fn how_calm_it_gets_is_in_the_theme() {
    let (root, bench) = with_loops("stretch-calm-theme");
    let calm = "[calm]\nstrength = 0.2\nseconds = 1\n";
    root.write("themes/event.toml", &format!("{SAMPLE_THEME}\n{calm}"));
    let song = SONG.replace(
        "[[0, 2], [4, 3], [5, 3], [8, 5], [9, 2]]",
        "[[0, 2], [4, 0]]",
    );
    close(corner(&at(&bench, &song, 8.2)), [0, 51, 0]);
}

#[test]
fn a_stretch_goes_on_as_the_same_places_alone_look() {
    let (_root, bench) = with_loops("stretch-row");
    let film = film(&bench, &stretch(SONG, 0.6, 100));
    assert_eq!((film.count, film.rate), (100, RATE));
    for place in [0, 9, 10, 40, 85, 99] {
        let alone = at(&bench, SONG, 0.6 + f64::from(place) / 25.0);
        let far = difference(&picture_of(&film, place), &alone);
        assert!(far < 2.0, "picture {place} is {far} off");
    }
}

#[test]
fn fewer_pictures_are_for_the_same_time() {
    let (_root, bench) = with_loops("stretch-few");
    let few = Stretch {
        rate: 5,
        ..stretch(SONG, 0.6, 9)
    };
    let film = film(&bench, &few);
    assert_eq!((film.count, film.rate), (9, 5));
    for place in [0, 1, 8] {
        let alone = at(&bench, SONG, 0.6 + f64::from(place) / 5.0);
        let far = difference(&picture_of(&film, place), &alone);
        assert!(far < 2.0, "picture {place} is {far} off");
    }
    for rate in [0, RATE + 1] {
        let refused = bench.stretch(
            &Stretch {
                rate,
                ..few.clone()
            },
            || true,
        );
        let told = format!("{rate} pictures a second: 1 to 25 are possible");
        assert_eq!(refused.err(), Some(told));
    }
}

#[test]
fn the_texts_come_and_go_with_the_course() {
    let root = Root::new("stretch-texts");
    let bench = root.bench();
    let song = dark();
    let seen = |beat| {
        let still = at(&bench, &song, beat);
        light(&still, [0, 0, still.width, still.height])
    };
    assert_eq!(seen(0.9), 0);
    let first = seen(2.0);
    assert!(first > 0);
    assert_eq!(seen(5.0), 0, "the number 0 takes it away");
    // Both tracks stand in one place: the text of the second one sends the first one away.
    let (long, short) = (seen(9.9), seen(11.5));
    assert!(short > 0 && short < long / 2, "{short} of {long}");
    // Its letters are drawn once for all the places, until the song is another one.
    let known = || bench.known.lock().unwrap().as_ref().unwrap().song.clone();
    let before = known();
    assert_eq!(seen(2.0), first);
    assert!(Arc::ptr_eq(&before, &known()));
    let other = song.replace("Radujme sa!", "Haj");
    let still = at(&bench, &other, 2.0);
    assert!(light(&still, [0, 0, still.width, still.height]) < first);
    assert!(!Arc::ptr_eq(&before, &known()));
    // And until the band's set has other times for its words.
    assert!(seen(1.9) > 0);
    let word = |text, beat| format!(r#"{{"text":"{text}","beat":{beat},"to":9.9}}"#);
    let words = [word("Radujme", 2.25), word("sa", 2.5)].join(",");
    root.write("sung.json", &format!(r#"{{"900":[{words}]}}"#));
    assert_eq!(seen(1.9), 0);
    assert!(seen(2.9) > 0);
    // And until the event has another style.
    let theme = crate::library::SAMPLE_THEME.replace("#fff4dc", "#ff0000");
    root.write("themes/event.toml", &theme);
    root.write("config.toml", "theme = \"themes/event.toml\"");
    assert_ne!(seen(2.0), first);
}

#[test]
fn a_drawing_has_come_as_far_as_the_song_has() {
    let root = Root::new("stretch-drawing");
    let bench = root.bench();
    let waves = "[[background]]\nnumber = 2\nloops = [{ live = \"waves\" }]";
    let course = "[course]\nbackground = [[8.5, 2]]";
    let song = dark().replace("[course]", course) + waves;
    // From its start on, and from the middle of it on. The ninth row of the sheet has its
    // pictures where the first one has them for a JPEG, which goes by blocks of 16 points.
    let whole = film(&bench, &stretch(&song, 9.0, 100));
    assert_eq!((whole.columns, whole.size), (8, [480, 270]));
    let later = film(&bench, &stretch(&song, 9.0 + 64.0 / 25.0, 4));
    let [first, ninth, alone] =
        [(&whole, 0), (&whole, 64), (&later, 0)].map(|(film, place)| picture_of(film, place));
    let far = difference(&ninth, &alone);
    let moved = difference(&ninth, &first);
    assert!(
        far < 0.1 && moved > 1.0,
        "{far} off, {moved} from the start"
    );
}

#[test]
fn only_what_the_wall_shows_is_sent() {
    let (root, bench) = with_loops("stretch-wall");
    let loops = "[backgrounds]\nfolders = [\"loops\"]\n";
    root.write("config.toml", loops);
    let theme = crate::library::SAMPLE_THEME;
    let theme = theme.replacen(
        "\n[style]",
        "\n[wall]\nwidth = 2560\nheight = 380\n[style]",
        1,
    );
    root.write("themes/event.toml", &theme);
    let film = film(&bench, &stretch(SONG, 2.2, 1));
    assert_eq!(film.size, [960, 142]);
    // The text stands in the middle of the wall, with some room above and below it.
    let still = picture_of(&film, 0);
    let song = dark();
    let text = at(&bench, &song, 2.0);
    let rows: Vec<bool> = (0..142)
        .map(|y| light(&text, [0, y, 960, 1]) > 960 * 30)
        .collect();
    let first = rows.iter().position(|lit| *lit).unwrap();
    let last = rows.iter().rposition(|lit| *lit).unwrap();
    assert!((10..50).contains(&first) && (90..135).contains(&last));
    close(corner(&still), [255, 0, 0]);

    // The films of a phrase and of a background show the same, or the whole picture.
    let phrase = crate::bench::Phrase {
        song: 900,
        draft: Some(song),
        track: ws_model::Track::Main,
        number: 1,
        beat: None,
        behind: crate::bench::Behind::default(),
    };
    let size = |whole| {
        let of_phrase = bench.film(&phrase, None, whole, bench.turn(false));
        let of_lights = bench.film_behind(&[], BAND, whole, bench.turn(false));
        [of_phrase, of_lights].map(|film| film.unwrap().unwrap().size)
    };
    assert_eq!(size(false), [[960, 142]; 2]);
    assert_eq!(size(true), [[480, 270]; 2]);
    // The card is open for them before anybody asks.
    bench.switch(ws_api::PowerState::Off);
    bench.switch(ws_api::PowerState::On);
    bench.get_ready().unwrap();
    let cards = bench.alone();
    assert!(cards.open.contains_key(&[960, 540]) && cards.mixers.contains_key(&[960, 540]));
}

/// The song goes at 75 beats a minute instead of 60, and it is quiet until its second 4.
fn play(root: &Root) {
    let notes = "2026-12-22T17:59:50Z 12 4 100\n\
                 2026-12-22T18:00:01Z at 900 0 75\n2026-12-22T18:00:02.6Z 14 0 100\n\
                 2026-12-22T18:00:12Z at -";
    root.write("decks.toml", "6 = 900");
    root.write("logs/notes.2026-12-22.txt", notes);
    let write = |name: &str, samples: &[f32]| {
        let name = format!("recordings/2026-12-22T18-00-00.000000Z{name}");
        root.write(&name, "");
        sound(&root.0.join(name), samples);
    };
    write(".wav", &[0.1; 48_000].repeat(13));
    write(".motions.wav", &tone(5.0, 13.0));
}

#[test]
fn a_song_goes_as_it_was_played_with_the_sound_of_that_time() {
    let root = Root::new("stretch-played");
    play(&root);
    let song = r#"
number = 900
title = "Koleda"
bpm = 60
motion = []
[[main]]
number = 1
text = "Radujme sa!"
[[main.whole]]
set = "opacity"
sound = "low"
quiet = 0
loud = 1
"#;
    root.write("songs/900.toml", song);
    let bench = root.bench();
    let own = parse(song).unwrap();
    let heard = bench.takes().course(&own).unwrap();
    assert_eq!(heard.course.main, [(2.0, 1)]);
    let playback = bench.takes().playback(&own, heard.zero, (0.0, 1.0));
    let that_time = Some(playback.ok().unwrap());
    let seen = |song: &str, playback: &Option<Arc<Playback>>, beat| {
        let wanted = Stretch {
            playback: playback.clone(),
            ..stretch(song, beat, 1)
        };
        let still = picture_of(&film(&bench, &wanted), 0);
        light(&still, [0, 0, still.width, still.height])
    };
    // Beat 5 is the fourth second. The notes led the text there, and the sound lights it.
    for beat in [1.9, 4.0, 4.9] {
        assert_eq!(seen(song, &that_time, beat), 0, "at {beat}");
    }
    assert!(seen(song, &that_time, 5.5) > 0);
    // A drawing goes by the loudness of each moment; the last step is as long as what is left.
    let going = Going::new(&own, that_time.clone());
    assert_eq!(
        (going.counted, going.bpm, going.second(5.0)),
        (75.0, 75.0, 4.0)
    );
    let mut by_hand = Flow::default();
    for (at, seconds) in [(4.5, 0.04), (4.54, 0.04), (4.58, 0.03)] {
        by_hand.go_on(seconds, 75.0, &going.sounds(at)[0]);
    }
    let far = going.flow(4.5, 4.61).way() - by_hand.way();
    assert!(far.abs() < 1e-9 && by_hand.way() > 0.0, "{far} off");
    assert_eq!(going.flow(4.5, 4.0), Flow::default());
    // Who counts every second beat of a song means the same tempo.
    let twice = Song {
        bpm: 150.0,
        ..own.clone()
    };
    let twice = Going::new(&twice, that_time.clone());
    assert_eq!((twice.counted, twice.bpm), (75.0, 150.0));
    // Without that time nothing leads the song.
    assert_eq!(seen(song, &None, 5.5), 0);
    // With a course the sound is the same, and without the sound there is a made-up drum.
    let led = |course: &str| song.replace("[[main]]", &format!("[course]\n{course}\n[[main]]"));
    let main = led("main = [[5.3, 1]]");
    assert_eq!(seen(&main, &that_time, 5.2), 0);
    assert!(seen(&main, &that_time, 5.5) > 0 && seen(&main, &None, 6.0) > 0);
    // What the song does not lead itself goes on by the notes.
    let waves = "\n[[background]]\nnumber = 1\nloops = [{ live = \"waves\" }]";
    let later = led("background = [[90, 1]]") + waves;
    assert!(seen(&later, &that_time, 5.5) > 0);
    // And its drawings go on from picture to picture in the tempo of that time: the ninth row of
    // the sheet looks as the same place does alone. In the quiet part only the tempo moves them.
    let moving = led("background = [[0.2, 1]]") + waves;
    let row = |beat, count| {
        let wanted = Stretch {
            playback: that_time.clone(),
            ..stretch(&moving, beat, count)
        };
        film(&bench, &wanted)
    };
    let whole = row(0.5, 100);
    let alone = picture_of(&row(0.5 + 64.0 / 25.0 * 75.0 / 60.0, 4), 0);
    let far = difference(&picture_of(&whole, 64), &alone);
    let moved = difference(&picture_of(&whole, 0), &alone);
    assert!(
        far < 0.1 && moved > 1.0,
        "{far} off, {moved} from the start"
    );
}

#[test]
fn what_is_no_stretch_is_refused_and_what_nobody_wants_is_not_drawn() {
    let root = Root::new("stretch-refused");
    let bench = root.bench();
    let song = dark();
    let refused = |beat, count| {
        let refused = bench.stretch(&stretch(&song, beat, count), || true);
        refused.err()
    };
    for beat in [-0.1, 10_000.1, f64::NAN, f64::INFINITY] {
        let told = format!("beat {beat} is not a place in a song");
        assert_eq!(refused(beat, 1), Some(told));
    }
    for count in [0, STRETCH + 1] {
        let told = format!("{count} pictures: a stretch has 1 to 100");
        assert_eq!(refused(0.0, count), Some(told));
    }
    assert_eq!(refused(10_000.0, 1), None);
    assert!(bench.stretch(&stretch("number", 0.0, 1), || true).is_err());

    let left = std::cell::Cell::new(3);
    let wanted = || left.replace(left.get() - 1) > 0;
    let given_up = bench.stretch(&stretch(&song, 0.0, 100), wanted).unwrap();
    assert_eq!((given_up, left.get()), (None, -1));
}
