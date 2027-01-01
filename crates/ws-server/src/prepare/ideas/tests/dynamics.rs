//! The draft of the dynamics of a whole song.

use super::*;
use crate::testing::film;
use ws_api::prepare::course::Course;
use ws_api::prepare::ideas::Dynamics;
use ws_api::prepare::{Background, Lit, Over, Part, Used, What};

const NOTES: &str = "\
2026-12-22T17:59:50Z 12 4 100  # deck 6
2026-12-22T18:00:02Z at 900 0 120
2026-12-22T18:00:18Z at -
";
const COURSE: &str = "[course]\nmain = [[0, 1], [7, 3], [14.5, 1], [23, 0]]\n";

/// How loud each of the four passages of eight beats was, in both of its halves.
const LOUD: [[f32; 2]; 4] = [[0.05, 0.05], [0.2, 0.2], [0.1, 0.2], [0.2, 0.02]];

/// The song with one loop behind it and others beside it, played and recorded once.
fn site(name: &str, song: &str) -> (Folder, Bench, String) {
    let (root, bench) = root(&format!("ideas-dynamics-{name}"));
    let behind = "[[background]]\nnumber = 1\nloops = [{ file = \"Red Sea - Slow.mov\", strength = 0.9 }]\n\
                  [[background]]\nnumber = 3\nloops = [{ live = \"waves\" }]\n\
                  [[background]]\nnumber = 6\nloops = [{ live = \"rays\" }]\n";
    let text = format!("{song}\n{behind}{COURSE}");
    root.write("songs/900.toml", &text);
    root.write("decks.toml", "6 = 900");
    root.write("logs/notes.2026-12-22.txt", NOTES);
    let loops = [
        ("Red Sea - Slow.mov", 0xf800),
        ("Red Rain - Fast.mov", 0xf800),
        ("Blue Rain - Fast.mov", 0x001f),
    ];
    for (name, colour) in loops {
        film(&root.0.join(name), [16, 16], &[colour]);
    }
    let folders = std::slice::from_ref(&root.0);
    let films = bench.films().clone();
    films.look_through(folders, &Default::default());
    let half = |loud: f32| (0..96_000).map(move |i| loud * (i as f32 * 0.13).sin());
    let before = std::iter::repeat_n(0.0, 96_000);
    let hall: Vec<f32> = before
        .chain(LOUD.into_iter().flatten().flat_map(half))
        .collect();
    let tape = "recordings/2026-12-22T18-00-00.000000Z";
    root.write(&format!("{tape}.wav"), "");
    root.write_sound(&format!("{tape}.wav"), &hall);
    root.write_sound(&format!("{tape}.motions.wav"), &vec![0.0; hall.len()]);
    (root, bench, text)
}

fn passages() -> [Passage; 4] {
    [
        ("Sloha", 0.0, Some(8.0)),
        ("Refrén", 8.0, Some(16.0)),
        ("Most", 16.0, Some(24.0)),
        ("Záver", 24.0, None),
    ]
    .map(|(name, beat, to)| Passage {
        name: name.into(),
        beat,
        to,
    })
}

fn wish(text: &str) -> Wish {
    Wish {
        draft: draft(&version(text), Vec::new()),
        about: About::Dynamics,
        words: "podľa nahrávky".into(),
    }
}

fn look(bright: f64, jump: f64, over: &[(&str, f64)]) -> Value {
    let over = over
        .iter()
        .map(|(light, strength)| json!({ "light": light, "over": "screen", "strength": strength }));
    json!({ "bright": bright, "jump": jump, "over": over.collect::<Vec<_>>(), "motion": [] })
}

/// The looks with motions for one strength.
fn with_motion(place: usize, motions: &[(&str, f64)]) -> [Value; 4] {
    let mut looks = looks();
    let motion = motions.iter();
    let motion = motion.map(
        |(name, strength)| json!({ "use": name, "strength": strength, "speed": 1, "delay": 0 }),
    );
    looks[place]["motion"] = motion.collect();
    looks
}

fn answer(strengths: [&str; 4], looks: [Value; 4]) -> Value {
    let passages = ["p01", "p02", "p03", "p04"].into_iter().zip(strengths);
    let passages: BTreeMap<_, _> = passages.collect();
    let looks = ["quiet", "middle", "strong", "strongest"]
        .into_iter()
        .zip(looks);
    let looks: BTreeMap<_, _> = looks.collect();
    json!({ "first": { "name": "Oblúk", "why": "Rastie.", "passages": passages, "looks": looks } })
}

fn looks() -> [Value; 4] {
    [
        look(0.42, 0.0, &[]),
        look(0.3, 0.05, &[("Rays", 0.2)]),
        // One is not there, one is the lowest light, and one is too much.
        look(
            0.8,
            0.5,
            &[
                ("nowhere", 0.4),
                ("red sea", 0.4),
                ("red rain", 0.9),
                ("rays", 0.3),
                ("stars", 0.3),
            ],
        ),
        look(1.0, 0.1, &[]),
    ]
}

fn made(bench: &Bench, text: &str, passages: &[Passage], answer: Value) -> Option<Dynamics> {
    match &drafts(bench, 900, &wish(text), passages, answer)
        .ok()?
        .ideas[..]
    {
        [
            Idea {
                made: Made::Dynamics(made),
                ..
            },
        ] => Some(made.clone()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_ai_gets_what_was_measured_in_each_passage_and_what_is_sung_there() {
    let (_root, bench, text) = site("asked", SONG);
    let question = asked(&bench, 900, &wish(&text), &passages()).unwrap();
    assert_eq!(question.purpose, "song_dynamics");
    for line in [
        "- p01 \"Sloha\", 8 beats, -12 to -12 dB, 0.0 hits; sung: Narodil sa Kristus Pán\n",
        // A text belongs to the passage that begins with it, also when it comes a little sooner.
        "- p02 \"Refrén\", 8 beats, 0 to 0 dB, 0.0 hits; sung: Radujme sa!\n",
        "- p03 \"Most\", 8 beats, -5 to 0 dB, 0.0 hits; sung: Narodil sa Kristus Pán\n",
        "- p04 \"Záver\", 0 to -7 dB, 0.0 hits; sung: nothing\n",
        "The lowest light of the whole song is `Red Sea`.",
        "- red, fast: Red Rain\n",
        "- 6: [{\"light\":\"rays\",\"over\":\"add\",\"strength\":1.0}]\n",
        "- `slam` (comes, ",
        "- main 3, 8 beats: \"Radujme sa!\" [",
    ] {
        assert!(question.text.contains(line), "{line} in {}", question.text);
    }
    assert!(
        !question.text.contains("Blue"),
        "another colour is another design"
    );
    assert!(
        question.rules.contains("You hear nothing.") && !question.rules.contains("three drafts")
    );
    assert_eq!(question.form["required"], json!(["first"]));
    let first = &question.form["properties"]["first"]["properties"];
    let names = &first["passages"]["required"];
    assert_eq!(names, &json!(["p01", "p02", "p03", "p04"]));
    let strengths = json!(["quiet", "middle", "strong", "strongest"]);
    assert_eq!(first["passages"]["properties"]["p03"]["enum"], strengths);
    assert_eq!(first["looks"]["required"].as_array().unwrap().len(), 4);

    // Without passages or without a background there is nothing to begin with.
    assert!(asked(&bench, 900, &wish(&text), &[]).is_err());
    let (_root, bench) = root("ideas-dynamics-dark");
    assert!(asked(&bench, 900, &wish(SONG), &passages()).is_err());
}

#[test]
fn one_draft_goes_with_the_song_and_keeps_one_design() {
    let (_root, bench, text) = site("made", SONG);
    let answered = answer(["quiet", "strong", "strong", "middle"], looks());
    let made = made(&bench, &text, &passages(), answered).unwrap();
    let low = |strength, pulse| Lit {
        what: What::File("Red Sea - Slow.mov".into()),
        over: Over::Add,
        strength,
        pulse,
    };
    let over = |what, strength| Lit {
        what,
        over: Over::Screen,
        strength,
        pulse: 0.0,
    };
    let rays = || What::Live("rays".into());
    let rain = What::File("Red Rain - Fast.mov".into());
    let expected = [
        (1, vec![low(0.4, 0.0)]),
        // Stronger than the one before, so not darker.
        (2, vec![low(0.4, 0.05), over(rays(), 0.2)]),
        (3, vec![low(0.8, 0.12), over(rain, 0.6), over(rays(), 0.3)]),
        // The notes of Ableton can still ask for it.
        (
            6,
            vec![Lit {
                strength: 1.0,
                what: rays(),
                ..Lit::default()
            }],
        ),
    ];
    let expected = expected.map(|(number, loops)| Background {
        number,
        loops,
        lights: None,
    });
    assert_eq!(made.backgrounds, expected);
    // The band falls silent in the last passage, but not at once.
    assert_eq!(made.steps, [(0.0, 1), (8.0, 3), (24.0, 2), (28.0, 0)]);
    assert_eq!(made.parts, [], "the texts move as they say themselves");
}

#[test]
fn the_texts_of_a_passage_move_by_its_strength() {
    let (_root, bench, text) = site("parts", SONG);
    let of = |strengths, looks| made(&bench, &text, &passages(), answer(strengths, looks)).unwrap();
    let used = |was, name: &str, strength| Used {
        was: Some(was),
        name: name.into(),
        strength,
        speed: 1.0,
        delay: 0.0,
    };
    // A motion that nobody knows is left out.
    let strong = with_motion(2, &[("slam", 0.8), ("nothing", 1.0), ("leave", 1.0)]);
    let part = Part {
        // A text begins a little before its passage. Two that follow each other are one.
        from: 6.0,
        to: 22.0,
        motion: vec![used(0, "slam", 0.8), used(1, "leave", 1.0)],
    };
    let first = of(["quiet", "strong", "strong", "middle"], strong);
    assert_eq!(first.parts, [part]);
    let quiet = with_motion(0, &[("settle", 1.0)]);
    let long = |made: Dynamics| {
        let parts = made.parts.iter().map(|part| (part.from, part.to));
        parts.collect::<Vec<_>>()
    };
    let both = of(["quiet", "strong", "middle", "quiet"], quiet.clone());
    let nobody = "nobody knows how long the last one is";
    assert_eq!(long(both), [(0.0, 6.0), (22.0, 86.0)], "{nobody}");
    let both = of(["middle", "strong", "quiet", "quiet"], quiet.clone());
    assert_eq!(long(both), [(14.0, 86.0)], "{nobody}");
    // AbleSet does.
    let mut known = passages();
    known[3].to = Some(200.0);
    let answered = answer(["middle", "strong", "quiet", "quiet"], quiet);
    let both = made(&bench, &text, &known, answered).unwrap();
    assert_eq!(long(both), [(14.0, 198.0)]);
    // One that is over before its first text can begin has nothing to move.
    let mut close = passages();
    (close[0].to, close[1].beat) = (Some(1.0), 1.0);
    let both = with_motion(0, &[("settle", 1.0)]);
    let answered = answer(["quiet", "strong", "strong", "quiet"], both);
    let both = made(&bench, &text, &close, answered).unwrap();
    assert_eq!(long(both), [(22.0, 86.0)]);
}

#[test]
fn what_the_operator_has_said_already_stays_in_a_draft() {
    let its = "\n[[part]]\nfrom = 0\nto = 5\nmotion = \"settle\"\n\
               [[part]]\nfrom = 10\nto = 12\nmotion = \"settle\"\n";
    let (root, bench, text) = site("stays", &format!("{SONG}{its}"));
    let text = text.replace("[course]\n", "[course]\nbackground = [[0, 1], [26, 0]]\n");
    root.write("songs/900.toml", &text);
    let question = asked(&bench, 900, &wish(&text), &passages()).unwrap();
    let told = "\nWhere the texts move otherwise now, in beats of the song:\n- 0 to 5: [{";
    assert!(question.text.contains(told), "{}", question.text);

    let moving = with_motion(2, &[("slam", 0.8)]);
    let strengths = ["quiet", "strong", "quiet", "quiet"];
    let first = made(&bench, &text, &passages(), answer(strengths, moving)).unwrap();
    let parts = first.parts.iter();
    let parts: Vec<_> = parts
        .map(|part| (part.from, part.to, part.motion[0].name.as_str()))
        .collect();
    assert_eq!(parts, [(0.0, 5.0, "settle"), (6.0, 14.0, "slam")]);
    assert_eq!(first.steps, [(0.0, 1), (8.0, 2), (16.0, 1), (26.0, 0)]);
    // No background begins where it gets calm.
    let text = text.replace("[26, 0]", "[24, 0]");
    root.write("songs/900.toml", &text);
    let answered = answer(["quiet", "strong", "quiet", "strong"], looks());
    let other = made(&bench, &text, &passages(), answered).unwrap();
    assert_eq!(other.steps, [(0.0, 1), (8.0, 2), (16.0, 1), (24.0, 0)]);
}

#[test]
fn a_song_that_the_notes_lead_is_sung_as_it_was_played() {
    let (root, bench, text) = site("sung", SONG);
    let text = text.replace(COURSE, "");
    root.write("songs/900.toml", &text);
    let notes = "2026-12-22T18:00:06Z 14 2 90  # main 3\n";
    let (before, after) = NOTES.split_at(NOTES.rfind("2026").unwrap());
    root.write(
        "logs/notes.2026-12-22.txt",
        &format!("{before}{notes}{after}"),
    );
    let question = asked(&bench, 900, &wish(&text), &passages()).unwrap();
    let line = "hits; sung: Radujme sa!\n- p03";
    assert!(question.text.contains(line), "{}", question.text);
}

/// What the page can say is why the file is in the way, not that the AI had no idea.
#[test]
fn a_file_that_cannot_be_changed_is_told() {
    let (root, bench, text) = site("way", SONG);
    let inline = "part = [{ from = 0, to = 4, motion = \"settle\" }]\n";
    let text = format!("{inline}{text}");
    let answered = answer(
        ["quiet", "strong", "strong", "middle"],
        with_motion(0, &[("slam", 1.0)]),
    );
    let refused = |text: &str| {
        root.write("songs/900.toml", text);
        let drafts = drafts(&bench, 900, &wish(text), &passages(), answered.clone());
        drafts.unwrap_err()
    };
    let expected = Refused::Change(crate::change::Refused::Parts);
    assert_eq!(refused(&text), expected);
    // A remark would go with the list.
    let behind = "[course]\nbackground = [\n  [0, 1], # why\n]\n";
    let text = text.replace(inline, "").replace("[course]\n", behind);
    let expected = Refused::Change(crate::change::Refused::Course);
    assert_eq!(refused(&text), expected);
}

#[test]
fn a_slow_song_does_not_jump_and_the_calm_comes_before_a_loud_end() {
    let slow = SONG.replace("bpm = 120", "bpm = 79");
    let (root, bench, text) = site("slow", &slow);
    let mut three = passages()[..3].to_vec();
    let answered = answer(["middle", "strongest", "odd", "quiet"], looks());
    // AbleSet says where it ends, and it ends as loud as it was before.
    three[2].to = Some(28.0);
    let first = made(&bench, &text, &three, answered.clone()).unwrap();
    let jumps = first.backgrounds.iter().flat_map(|one| &one.loops);
    assert!(jumps.clone().count() > 2 && jumps.clone().all(|lit| lit.pulse == 0.0));
    // A strength that nobody knows is the middle.
    let expected = [(0.0, 1), (8.0, 2), (16.0, 1), (24.0, 0)];
    assert_eq!(first.steps, expected);
    let end = |three: &[Passage]| {
        let made = made(&bench, &text, three, answered.clone()).unwrap();
        *made.steps.last().unwrap()
    };
    // It fell silent there, but the band was stopped long before the end.
    three[2].to = Some(120.0);
    assert_eq!(end(&three), (116.0, 0));
    for to in [Some(31.0), None] {
        three[2].to = to;
        assert_eq!(end(&three), (28.0, 0), "it falls silent there");
    }
    let sooner = NOTES.replace("18:00:18Z", "18:00:16Z");
    root.write("logs/notes.2026-12-22.txt", &sooner);
    assert_eq!(end(&three), (23.0, 0), "a bar before what was heard last");
    // Nobody has recorded these passages, so nobody knows how the song ends.
    for one in &mut three {
        one.beat += 100.0;
    }
    assert_eq!(end(&three), (116.0, 1));
    // Unless AbleSet does.
    three[2].to = Some(148.0);
    assert_eq!(end(&three), (144.0, 0));
}

#[test]
fn what_is_there_already_is_no_draft() {
    let (_root, bench, text) = site("again", SONG);
    let strengths = ["quiet", "strong", "strong", "middle"];
    let answered = answer(strengths, with_motion(2, &[("slam", 0.8), ("leave", 1.0)]));
    let first = made(&bench, &text, &passages(), answered.clone()).unwrap();
    let again = |backgrounds: &[Background], steps: &[(f64, u16)], parts: &[Part]| {
        let mut wish = wish(&text);
        wish.draft.backgrounds = Some(backgrounds.to_vec());
        wish.draft.parts = Some(parts.to_vec());
        wish.draft.course = Some(Course {
            background: steps.to_vec(),
            ..Course::default()
        });
        drafts(&bench, 900, &wish, &passages(), answered.clone()).is_ok()
    };
    let parts = &first.parts;
    assert!(!again(&first.backgrounds, &first.steps, parts));
    // A draft can also change only when they begin, how they look, or how the texts move.
    assert!(again(&first.backgrounds, &[(0.0, 1)], parts));
    assert!(again(&first.backgrounds, &first.steps, &[]));
    let mut darker = first.backgrounds.clone();
    darker[2].loops[0].strength = 0.5;
    assert!(again(&darker, &first.steps, parts));
}
