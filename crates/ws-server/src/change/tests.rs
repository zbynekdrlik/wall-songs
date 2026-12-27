//! The texts are public-domain carols.

use super::*;
use crate::library::SAMPLE_THEME;

/// As an AI writes it: with remarks everywhere, and spaces as it likes.
const SONG: &str = r##"# The song of the shepherds.
number = 900   # as in Presenter
title = "Koleda"
bpm = 120
motion = ["rise", { use = "neon", without = ["fill"], seed = 3 }, "leave"]

[[main]]
number = 1
text = "Narodil sa Kristus Pán"   # sung softly
beats = 8

# The loud part begins here.
[[main]]
number=3
text = 'Radujme sa!'
beats   =   4.5 # until the drum
motion = [
  "land",      # it lands on the wall
  { use = "sparkle", strength = 0.5, seed = 7 },  # quiet, sparks
  "blow", # and gone
]   # three of them
lock = { colour = "#ffd166" }

[[main.words]]
set = "fill"   # by hand
only = 2
keys = [{ beat = 0, to = 0 }]

[[second]]
number = 1
text = "Nám, nám"
motion = "open"
# The end.
"##;

fn theme() -> Theme {
    Theme::from_toml(SAMPLE_THEME).unwrap()
}

fn applied(text: &str, change: Change) -> Result<String, String> {
    apply(text, &theme(), &[change]).map_err(|why| why.to_string())
}

/// A song of one phrase that moves in this way.
fn moving(motion: &str) -> String {
    format!(
        "number = 9\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"x\"\nmotion = {motion}\n"
    )
}

/// That song with these motions instead.
fn moves(before: &str, motion: Vec<Used>) -> Result<String, String> {
    let motion = Some(motion);
    applied(&moving(before), Change { motion, ..main(1) })
}

const TOLD: &str = "phrase 1 is written in the file in a way that can only be changed there";

fn main(number: u16) -> Change {
    Change {
        number,
        ..Change::default()
    }
}

fn used(was: Option<usize>, name: &str) -> Used {
    Used {
        was,
        name: name.into(),
        strength: 1.0,
        speed: 1.0,
        delay: 0.0,
    }
}

/// The song with one place of it written in another way, and nothing else.
fn with(one: &str, other: &str) -> String {
    assert_eq!(SONG.matches(one).count(), 1, "{one}");
    SONG.replace(one, other)
}

#[test]
fn only_the_value_that_changes_is_written_anew() {
    let beats = |number, beats| {
        let change = Change {
            beats: Some(beats),
            ..main(number)
        };
        applied(SONG, change).unwrap()
    };
    assert_eq!(beats(1, 6.0), with("beats = 8", "beats = 6"));
    let other = with("beats   =   4.5 # until", "beats   =   6.25 # until");
    assert_eq!(beats(3, 6.25), other);
    assert_eq!(beats(3, 4.5), SONG, "it is so already");

    let text = |text: &str| Change {
        text: Some(text.into()),
        ..main(3)
    };
    let changed = applied(SONG, text("Veseľme \"sa\"\n\\ dnes")).unwrap();
    let written = r#"text = "Veseľme \"sa\"\n\\ dnes""#;
    assert_eq!(changed, with("text = 'Radujme sa!'", written));
    assert_eq!(applied(SONG, text("Radujme sa!")).unwrap(), SONG);
    assert_eq!(
        applied(SONG, main(3)).unwrap(),
        SONG,
        "nothing is asked for"
    );
}

#[test]
fn the_times_of_the_words_are_a_list_of_beats() {
    let sung = |sung: &[f64]| Change {
        sung: Some(sung.to_vec()),
        ..main(3)
    };
    let text = "text = 'Radujme sa!'";
    let timed = applied(SONG, sung(&[0.5, 2.0])).unwrap();
    assert_eq!(timed.replacen("\nsung = [0.5, 2]", "", 1), SONG);
    assert!(timed.find("sung = ") > timed.find(text));
    let again = applied(&timed, sung(&[0.25, 1.75])).unwrap();
    assert_eq!(again, timed.replace("[0.5, 2]", "[0.25, 1.75]"));
    assert_eq!(applied(&timed, sung(&[0.5, 2.0])).unwrap(), timed);
    assert!(applied(SONG, sung(&[2.0, 0.5])).is_err());
}

#[test]
fn what_was_not_there_comes_after_the_text() {
    let change = Change {
        track: Named::Second,
        beats: Some(16.0),
        ..main(1)
    };
    let changed = applied(SONG, change).unwrap();
    let line = "text = \"Nám, nám\"\n";
    assert_eq!(changed, with(line, &format!("{line}beats = 16\n")));
    // Both at once keep their order, and a remark behind the text stays there.
    let song = "number = 9\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"Haj\" # soft";
    let change = Change {
        beats: Some(2.0),
        motion: Some(vec![used(None, "land")]),
        ..main(1)
    };
    let changed = applied(song, change.clone()).unwrap();
    assert_eq!(changed, format!("{song}\nbeats = 2\nmotion = [\"land\"]"));
    // Lines as Windows ends them stay so.
    let song = song.replace('\n', "\r\n") + "\r\n# end\r\n";
    let changed = applied(&song, change).unwrap();
    let added = "# soft\r\nbeats = 2\r\nmotion = [\"land\"]\r\n# end\r\n";
    assert_eq!(changed, song.replace("# soft\r\n# end\r\n", added));
}

#[test]
fn a_phrase_can_be_a_line_of_a_list() {
    let song = "number = 9\ntitle = \"x\"\nbpm = 60\nmain = [\n  \
                { number = 1, text = \"Haj\" }, # one\n  { text = \"Pán\", number = 2 },\n]\n";
    let change = Change {
        text: Some("Haj, haj".into()),
        beats: Some(2.0),
        motion: Some(vec![used(None, "land")]),
        ..main(1)
    };
    let changed = applied(song, change).unwrap();
    let line = "text = \"Haj, haj\", beats = 2, motion = [\"land\"] }, # one";
    assert_eq!(changed, song.replace("text = \"Haj\" }, # one", line));
    let change = Change {
        beats: Some(2.0),
        ..main(2)
    };
    let changed = applied(song, change).unwrap();
    let line = "text = \"Pán\", beats = 2, number = 2";
    assert_eq!(changed, song.replace("text = \"Pán\", number = 2", line));
}

/// The list of phrase 3 as the page has it.
fn three() -> [Used; 3] {
    [
        used(Some(0), "land"),
        Used {
            strength: 0.5,
            ..used(Some(1), "sparkle")
        },
        used(Some(2), "blow"),
    ]
}

fn moved(motion: Vec<Used>) -> Result<String, String> {
    let motion = Some(motion);
    applied(SONG, Change { motion, ..main(3) })
}

#[test]
fn a_motion_is_changed_and_the_others_stay_as_they_are_written() {
    let [land, sparkle, blow] = three();
    assert_eq!(moved(three().into()).unwrap(), SONG);
    let later = Used {
        delay: 1.5,
        ..land.clone()
    };
    let changed = moved(vec![later, sparkle.clone(), blow.clone()]).unwrap();
    let written = "{ use = \"land\", delay = { beat = 1.5 } },      # it lands";
    assert_eq!(changed, with("\"land\",      # it lands", written));

    // The page does not know the seed.
    let all = Used {
        strength: 0.3,
        speed: 2.0,
        delay: 0.25,
        ..sparkle.clone()
    };
    let changed = moved(vec![land.clone(), all, blow.clone()]).unwrap();
    let written =
        "strength = 0.3, seed = 7, speed = 2, delay = { beat = 0.25 } },  # quiet, sparks";
    let before = "strength = 0.5, seed = 7 },  # quiet, sparks";
    assert_eq!(changed, with(before, written));

    // Not even the way the others are written is touched.
    let song = with("\"blow\", # and gone", "'blow', # and gone");
    let mut motion = Vec::from(three());
    motion[1].strength = 0.3;
    let motion = Some(motion);
    let changed = applied(&song, Change { motion, ..main(3) }).unwrap();
    assert_eq!(changed, song.replace("strength = 0.5", "strength = 0.3"));

    let usual = Used {
        strength: 1.0,
        ..sparkle.clone()
    };
    let changed = moved(vec![land.clone(), usual, blow.clone()]).unwrap();
    assert_eq!(changed, with("strength = 0.5, seed", "seed"));

    // Another motion has nothing to do with the changes of the one before.
    let other = Used {
        name: "float".into(),
        strength: 1.0,
        delay: 2.0,
        ..sparkle
    };
    let changed = moved(vec![land, other, blow]).unwrap();
    let before = "{ use = \"sparkle\", strength = 0.5, seed = 7 }";
    let written = "{ use = \"float\", delay = { beat = 2 } }";
    assert_eq!(changed, with(before, written));
}

#[test]
fn a_remark_inside_a_motion_stays() {
    let song = moving;
    let written = "[{ use=\"land\", # hard\n  strength=0.5, # not too much\n  speed = 2 }]";
    let changed = |name: &str, strength, speed| {
        let used = Used {
            strength,
            speed,
            ..used(Some(0), name)
        };
        let motion = Some(vec![used]);
        applied(&song(written), Change { motion, ..main(1) }).unwrap()
    };
    let expected = |from: &str, to: &str| song(&written.replace(from, to));
    assert_eq!(changed("land", 0.5, 2.0), song(written));
    assert_eq!(changed("land", 0.8, 2.0), expected("0.5", "0.8"));
    // What is usual again stays where a remark would go with it.
    assert_eq!(changed("land", 1.0, 2.0), expected("0.5", "1"));
    assert_eq!(
        changed("land", 0.5, 1.0),
        expected("speed = 2", "speed = 1")
    );
    assert_eq!(changed("drop", 0.5, 2.0), expected("land", "drop"));
    // Without a remark it goes, and the space at the end does not.
    let plain = "{ use = \"land\", speed = 2 }";
    let motion = Some(vec![used(Some(0), "land")]);
    let changed = applied(&song(plain), Change { motion, ..main(1) }).unwrap();
    assert_eq!(changed, song("{ use = \"land\" }"));
}

#[test]
fn a_remark_inside_a_value_stays_or_nothing_is_changed() {
    let land = used(Some(0), "land");
    let later = |delay| {
        vec![Used {
            delay,
            ..land.clone()
        }]
    };
    // Only the number is written anew.
    let inside = "{ use = \"land\", delay = { beat = 1, # on the second beat\n } }";
    let expected = moving(&inside.replace("= 1", "= 2"));
    assert_eq!(moves(inside, later(2.0)).unwrap(), expected);
    let dotted = "{ use = \"land\", # hard\n delay.beat = 1 }";
    let expected = moving(&dotted.replace("= 1", "= 2.5"));
    assert_eq!(moves(dotted, later(2.5)).unwrap(), expected);
    // A remark stays with what it stands behind.
    let behind = "{ use = \"land\" # hard\n }";
    let strong = Used {
        strength: 1.5,
        ..land.clone()
    };
    let expected = moving("{ use = \"land\" # hard\n , strength = 1.5 }");
    assert_eq!(moves(behind, vec![strong]).unwrap(), expected);

    let comma = "{ use = \"land\", # hard\n }";
    let later = later(0.5);
    let expected = moving("{ use = \"land\", # hard\n delay = { beat = 0.5 },\n }");
    assert_eq!(moves(comma, later).unwrap(), expected);
    for strong in ["strength = 1.5, # hard\n", "strength = 1.5 # hard\n"] {
        let strong = format!("{{ use = \"land\", {strong} }}");
        let expected = moving(&strong.replace("1.5", "1"));
        assert_eq!(moves(&strong, vec![land.clone()]).unwrap(), expected);
    }

    // Here a remark would go with what it is about.
    let without = "[{ use = \"land\", without = [\"y\" # why\n] }]";
    let drop = used(Some(0), "drop");
    for (written, motion) in [
        (inside, vec![land]),
        (without, vec![drop]),
        (without, vec![]),
    ] {
        assert_eq!(moves(written, motion).unwrap_err(), TOLD, "{written}");
    }
    assert_eq!(remarks("a = \"# no\" # yes\r\n#two"), ["# yes", "#two"]);
}

#[test]
fn a_file_of_windows_keeps_its_line_ends() {
    let song = SONG.replace('\n', "\r\n");
    let [land, sparkle, blow] = three();
    let weaker = Used {
        strength: 0.25,
        ..sparkle.clone()
    };
    let new = used(None, "fade");
    let motion = Some(vec![land, weaker, blow, new]);
    let changed = applied(&song, Change { motion, ..main(3) }).unwrap();
    let expected = with("strength = 0.5", "strength = 0.25");
    let expected = expected.replace("# and gone\n", "# and gone\n  \"fade\",\n");
    assert_eq!(changed, expected.replace('\n', "\r\n"));
}

#[test]
fn a_motion_that_goes_away_leaves_its_remarks() {
    let [land, sparkle, blow] = three();
    let changed = moved(vec![land.clone(), blow.clone()]).unwrap();
    let line = "  { use = \"sparkle\", strength = 0.5, seed = 7 },  # quiet, sparks\n";
    assert_eq!(changed, with(line, "    # quiet, sparks\n"));
    let changed = moved(vec![sparkle.clone(), blow]).unwrap();
    let line = "  \"land\",      # it lands on the wall\n";
    assert_eq!(changed, with(line, "        # it lands on the wall\n"));
    let changed = moved(vec![land, sparkle]).unwrap();
    assert_eq!(changed, with("  \"blow\", # and gone\n", "   # and gone\n"));
    let changed = moved(vec![]).unwrap();
    for remark in [
        "# it lands on the wall",
        "# quiet, sparks",
        "# and gone",
        "# three",
    ] {
        assert!(changed.contains(remark), "{remark}: {changed}");
    }
    let song = Song::from_toml(&changed).unwrap();
    assert_eq!(song.main[1].motion, Some(Uses(vec![])));
}

#[test]
fn a_new_motion_comes_after_the_others() {
    let mut four = Vec::from(three());
    four.push(Used {
        speed: 0.5,
        ..used(None, "fade")
    });
    let changed = moved(four).unwrap();
    let written = "\"blow\", # and gone\n  { use = \"fade\", speed = 0.5 },\n]";
    assert_eq!(changed, with("\"blow\", # and gone\n]", written));

    // The other shapes a list can have.
    let song = moving;
    for (motion, was, written) in [
        ("[]", vec![], "[\"fade\"]"),
        ("[ \"land\" ]", vec!["land"], "[ \"land\", \"fade\" ]"),
        ("\"land\"", vec!["land"], "[\"land\", \"fade\"]"),
        (
            "[\n  \"land\"\n]",
            vec!["land"],
            "[\n  \"land\",\n  \"fade\"\n]",
        ),
        (
            "[\n  \"land\",\n]",
            vec!["land"],
            "[\n  \"land\",\n  \"fade\",\n]",
        ),
        (
            "[\"land\", # a\n]",
            vec!["land"],
            "[\"land\", # a\n\"fade\",\n]",
        ),
        (
            "[\"land\" # a\n]",
            vec!["land"],
            "[\"land\" # a\n, \"fade\"]",
        ),
        ("[ # nothing yet\n]", vec![], "[ # nothing yet\n\"fade\"\n]"),
        // The one before goes away in the same step.
        ("[\"land\" # a\n]", vec![], "[ # a\n\"fade\"\n]"),
    ] {
        let motion_of = |names: &[&str]| {
            let kept = names.iter().enumerate();
            let mut kept: Vec<Used> = kept.map(|(was, name)| used(Some(was), name)).collect();
            kept.push(used(None, "fade"));
            Some(kept)
        };
        let change = Change {
            motion: motion_of(&was),
            ..main(1)
        };
        assert_eq!(applied(&song(motion), change).unwrap(), song(written));
    }
}

#[test]
fn a_list_on_one_line_stays_one_line() {
    let song = |motion: &str| {
        format!(
            "number = 9\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"x\"\nmotion = {motion}"
        )
    };
    let kept = |before: &str, kept: &[(usize, &str)]| {
        let motion = kept.iter().map(|(was, name)| used(Some(*was), name));
        let motion = Some(motion.collect());
        applied(&song(before), Change { motion, ..main(1) }).unwrap()
    };
    let three = "[ \"land\", \"punch\", \"leave\" ]";
    let out = |list: &[(usize, &str)]| kept(three, list);
    assert_eq!(
        out(&[(1, "punch"), (2, "leave")]),
        song("[ \"punch\", \"leave\" ]")
    );
    assert_eq!(
        out(&[(0, "land"), (2, "leave")]),
        song("[ \"land\", \"leave\" ]")
    );
    assert_eq!(
        out(&[(0, "land"), (1, "punch")]),
        song("[ \"land\", \"punch\" ]")
    );
    let lines = "[\n  \"land\",\n  \"leave\"\n]";
    assert_eq!(kept(lines, &[(0, "land")]), song("[\n  \"land\"\n]"));
    // One motion alone stays one, also when it is another one.
    assert_eq!(kept("\"land\"", &[(0, "drop")]), song("\"drop\""));
    assert_eq!(kept("\"land\"", &[]), song("[]"));
}

#[test]
fn a_phrase_that_moved_as_the_song_does_gets_a_list_of_its_own() {
    let mut usual = vec![
        used(Some(0), "rise"),
        used(Some(1), "neon"),
        used(Some(2), "leave"),
    ];
    let change = |motion| Change {
        motion: Some(motion),
        ..main(1)
    };
    // Nothing is different, so the phrase still follows the song.
    assert_eq!(applied(SONG, change(usual.clone())).unwrap(), SONG);
    usual[0].delay = 0.5;
    let changed = applied(SONG, change(usual.clone())).unwrap();
    let line = "text = \"Narodil sa Kristus Pán\"   # sung softly\n";
    let motion = "motion = [{ use = \"rise\", delay = { beat = 0.5 } }, \
                  { use = \"neon\", seed = 3, without = [\"fill\"] }, \"leave\"]\n";
    assert_eq!(changed, with(line, &format!("{line}{motion}")));

    // Without a motion of the song it is that of the event.
    let song = SONG.replacen(
        "motion = [\"rise\", { use = \"neon\", without = [\"fill\"], seed = 3 }, \"leave\"]\n",
        "",
        1,
    );
    let event = format!("motion = [\"fade\", \"leave\"]\n{SAMPLE_THEME}");
    let event = Theme::from_toml(&event).unwrap();
    let motion = vec![used(Some(1), "leave")];
    let changed = apply(&song, &event, &[change(motion)]).unwrap();
    let phrase = &Song::from_toml(&changed).unwrap().main[0];
    assert_eq!(phrase.motion, Some(Uses(vec![Use::of("leave")])));
}

#[test]
fn a_delay_in_seconds_stays_until_somebody_moves_it() {
    let song = "number = 9\ntitle = \"x\"\nbpm = 90\n[[main]]\nnumber = 1\ntext = \"x\"\n\
                motion = { use = \"land\", speed = 1.1, delay = { second = 0.1 } }\n";
    let motion = |delay, strength| {
        let used = Used {
            strength,
            speed: 1.1 + 1e-9,
            delay,
            ..used(Some(0), "land")
        };
        let motion = Some(vec![used]);
        applied(song, Change { motion, ..main(1) }).unwrap()
    };
    // As it comes back from the page: 0.1 seconds are 0.15 beats, nearly.
    assert_eq!(motion(0.150_000_000_1, 1.0), song);
    let stronger = song.replace("{ second = 0.1 }", "{ second = 0.1 }, strength = 1.5");
    assert_eq!(motion(0.15, 1.5), stronger);
    let later = song.replace("{ second = 0.1 }", "{ beat = 0.25 }");
    assert_eq!(motion(0.25, 1.0), later);
    let at_once = song.replace(", delay = { second = 0.1 }", "");
    assert_eq!(motion(0.0, 1.0), at_once);
}

#[test]
fn only_a_real_difference_counts() {
    assert!(!differ(0.0, 1e-6) && !differ(1e-6, 0.0) && differ(0.0, 2e-6));
    assert!(differ(1.0, 0.75) && differ(0.75, 1.0));
}

#[test]
fn several_changes_come_one_after_another() {
    let changes = [
        Change {
            beats: Some(4.0),
            ..main(1)
        },
        Change {
            track: Named::Second,
            text: Some("Haj".into()),
            ..main(1)
        },
        Change {
            beats: Some(2.0),
            ..main(1)
        },
    ];
    let expected = with("beats = 8", "beats = 2").replace("\"Nám, nám\"", "\"Haj\"");
    let all = |changes: &[Change]| apply(SONG, &theme(), changes).map_err(|why| why.to_string());
    assert_eq!(all(&changes).unwrap(), expected);
    assert_eq!(all(&[]).unwrap(), SONG);
    // There are three phrases.
    let four = vec![main(1); 4];
    let error = "4 changes are more than the song has phrases";
    assert_eq!(all(&four).unwrap_err(), error);
}

#[test]
fn what_cannot_be_done_is_told() {
    let error = |change| applied(SONG, change).unwrap_err();
    assert_eq!(error(main(2)), "song 900 has no main phrase 2");
    let second = Change {
        track: Named::Second,
        ..main(3)
    };
    assert_eq!(error(second), "song 900 has no second phrase 3");
    let empty = Change {
        text: Some(" ".into()),
        ..main(3)
    };
    assert!(error(empty).contains("phrase 3: the text is empty"));
    let short = Change {
        beats: Some(0.0),
        ..main(1)
    };
    assert!(error(short).contains("`beats`"));
    let broken = applied("number = ", main(1)).unwrap_err();
    assert!(broken.contains("cannot be read"), "{broken}");

    let order = "the motions of a phrase stay in their order, new ones come after them";
    let [land, sparkle, blow] = three();
    let new = used(None, "fade");
    for motion in [
        vec![sparkle.clone(), land.clone()],
        vec![land.clone(), land.clone()],
        vec![new, land.clone()],
        vec![used(Some(3), "fade")],
        vec![land.clone(), sparkle, blow, used(Some(3), "fade")],
    ] {
        assert_eq!(moved(motion).unwrap_err(), order);
    }
}

#[test]
fn what_is_written_in_an_unusual_way_is_left_alone() {
    let head = "number = 9\ntitle = \"x\"\nbpm = 60\n";
    let phrase = "[[main]]\nnumber = 1\ntext = \"x\"\n";
    let later = Used {
        delay: 1.0,
        ..used(Some(0), "land")
    };
    let change = Change {
        motion: Some(vec![later]),
        ..main(1)
    };
    for motion in ["[main.motion]\nuse = \"land\"\n", "motion.use = \"land\"\n"] {
        let song = format!("{head}{phrase}{motion}");
        assert!(Song::from_toml(&song).is_ok(), "{song}");
        assert_eq!(applied(&song, change.clone()).unwrap_err(), TOLD);
        // What does not touch the motion is possible.
        let beats = Change {
            beats: Some(2.0),
            ..main(1)
        };
        let expected = format!("{head}{phrase}beats = 2\n{motion}");
        assert_eq!(applied(&song, beats).unwrap(), expected);
    }
    let line = "main = [{ number = 1, text = \"x\", motion.use = \"land\" }]\n";
    let error = applied(&format!("{head}{line}"), change).unwrap_err();
    assert_eq!(error, TOLD);
}
