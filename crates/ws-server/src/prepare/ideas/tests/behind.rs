//! Drafts of a background.

use super::*;
use crate::testing::film;
use ws_api::prepare::{Background, Lit, Over, What};

/// The wall reads 960 lines of a loop as well as 2160, so the smaller one of two sizes counts.
const LOOPS: [(&str, u16); 3] = [
    ("Neon Dots - Slow - 4K.mov", 0xf800),
    ("Neon Dots - Slow - HD 1080.mov", 0xf800),
    ("Deep Sea - Fast - 4K.mov", 0x001f),
];

/// A song with the background 2 and these loops.
fn song(root: &Folder, bench: &Bench) -> String {
    let text = format!("{SONG}\n[[background]]\nnumber = 2\nloops = [{{ live = \"rays\" }}]\n");
    root.write("songs/900.toml", &text);
    for (name, colour) in LOOPS {
        film(&root.0.join(name), [16, 16], &[colour]);
    }
    // Nobody can use this one.
    root.write("Broken - Slow.mov", "nothing");
    let folders = std::slice::from_ref(&root.0);
    bench
        .films()
        .clone()
        .look_through(folders, &Default::default());
    text
}

fn wish(text: &str, number: Option<u16>) -> Wish {
    Wish {
        draft: draft(&version(text), Vec::new()),
        about: About::Background(number),
        words: "pokojnejšie".into(),
    }
}

fn light(name: &str, over: &str, strength: f64) -> Value {
    json!({ "light": name, "over": over, "strength": strength })
}

fn one(name: &str, lights: &[Value]) -> Value {
    json!({ "name": name, "why": "Prečo.", "lights": lights })
}

fn lit(what: What, over: Over, strength: f32) -> Lit {
    Lit {
        what,
        over,
        strength,
        pulse: 0.0,
    }
}

fn lights(idea: &Idea) -> &[Lit] {
    match &idea.made {
        Made::Background(lights) => lights,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_ai_chooses_from_the_drawings_and_the_loops_by_their_names() {
    let (root, bench) = root("ideas-loops-asked");
    let text = song(&root, &bench);
    let (shared, _) = shared(bench);
    let seen = answers(&root, 200, "{}").await;
    for (number, about) in [(Some(2), "the background 2"), (None, "a new background")] {
        let refused = ask_for(&shared, wish(&text, number)).await.unwrap_err();
        assert_eq!(refused, Refused::Silent(Silent::Nothing));
        let asked = seen.lock().unwrap().pop().unwrap();
        assert_eq!(asked["user"], "background");
        let said = |place: usize| asked["messages"][place]["content"].as_str().unwrap();
        assert!(said(0).contains("Three drafts") && said(0).contains("about a background"));
        let told = said(1);
        for line in [
            "Its words: Narodil sa Kristus Pán / Radujme sa! / Veseľme sa!\n",
            "\n- `rays`: Lúče zhora v dyme.",
            // Two sizes are one loop, and the broken one is none.
            "pace:\n- red, slow: Neon Dots\n- blue, fast: Deep Sea\n\n",
            "\n- 2: [{\"light\":\"rays\",\"over\":\"add\",\"strength\":1.0}]\n",
        ] {
            assert!(told.contains(line), "{line:?} in {told}");
        }
        assert!(told.contains("the light around them is #"), "{told}");
        let end = format!("\nThe wish is about {about}. The wish: \"pokojnejšie\"");
        assert!(told.ends_with(&end), "{told}");
        let form = &asked["response_format"]["json_schema"]["schema"]["properties"]["second"];
        assert_eq!(form["required"], json!(["lights", "name", "why"]));
        let light = &form["properties"]["lights"]["items"]["properties"];
        assert_eq!(light["over"]["enum"], json!(["add", "screen"]));
    }
    // It is not worth a question.
    let refused = ask_for(&shared, wish(&text, Some(1))).await.unwrap_err();
    assert_eq!(refused, "the song has no background 1".to_string().into());
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_draft_is_made_of_what_is_there() {
    let (root, bench) = root("ideas-loops");
    let text = song(&root, &bench);
    let (shared, _) = shared(bench);
    let drafts = [
        one(
            "Neón",
            &[
                light("nowhere", "add", 1.0),
                light(" NEON dots ", "screen", 7.0),
                light("Neon Dots", "add", 0.5),
                light("stars", "screen", 0.33),
                light("Deep Sea", "add", 0.0),
                light("waves", "add", 1.0),
            ],
        ),
        one("Nič", &[light("Broken", "add", 1.0)]),
        one("To isté", &[light("rays", "screen", 1.0)]),
    ];
    answers(&root, 200, &answer(&drafts)).await;
    let expected = [
        // The first one that is there has nothing under it.
        lit(What::File(LOOPS[1].0.into()), Over::Add, 1.0),
        lit(What::Live("stars".into()), Over::Screen, 0.35),
        lit(What::File(LOOPS[2].0.into()), Over::Add, 0.05),
    ];
    let ideas = ask_for(&shared, wish(&text, Some(2))).await.unwrap();
    let [idea] = &ideas[..] else {
        panic!("{ideas:?}");
    };
    assert_eq!((&*idea.name, lights(idea)), ("Neón", &expected[..]));
    // What the song has at another number is new here.
    let ideas = ask_for(&shared, wish(&text, None)).await.unwrap();
    let names: Vec<&str> = ideas.iter().map(|idea| &*idea.name).collect();
    assert_eq!(names, ["Neón", "To isté"]);

    // As the page saves it.
    let mut whole = draft(&version(&text), Vec::new());
    whole.backgrounds = Some(vec![Background {
        number: 2,
        loops: lights(&ideas[0]).to_vec(),
        lights: None,
    }]);
    let library = shared.bench.open().unwrap().1;
    let saved = super::super::super::changed(&shared.bench, &library, 900, &whole).unwrap();
    assert!(saved.contains(LOOPS[1].0), "{saved}");
}

#[tokio::test]
async fn a_background_goes_on_from_what_is_on_the_page() {
    let (root, bench) = root("ideas-loops-page");
    let text = song(&root, &bench);
    let (shared, _) = shared(bench);
    let seen = answers(
        &root,
        200,
        &answer(&[one("Lúče", &[light("rays", "add", 1.0)])]),
    )
    .await;
    let mut wish = wish(&text, Some(2));
    wish.draft.backgrounds = Some(vec![Background {
        number: 2,
        loops: vec![lit(What::Live("aurora".into()), Over::Add, 0.5)],
        lights: None,
    }]);
    let ideas = ask_for(&shared, wish).await.unwrap();
    assert_eq!(lights(&ideas[0]).len(), 1, "it is another one than there");
    let seen = seen.lock().unwrap();
    let told = seen[0]["messages"][1]["content"].as_str().unwrap();
    let now = "- 2: [{\"light\":\"aurora\",\"over\":\"add\",\"strength\":0.5}]";
    assert!(told.contains(now), "{told}");
}

#[tokio::test]
async fn a_background_that_only_the_file_can_get_is_no_offer() {
    let (root, bench) = root("ideas-loops-file");
    let loops = "loops = [\n  { live = \"rays\" }, # as in the video\n]";
    let text = format!("{SONG}\n[[background]]\nnumber = 2\n{loops}\n");
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let draft = one("Hviezdy", &[light("stars", "add", 1.0)]);
    answers(&root, 200, &answer(&[draft])).await;
    // The remark would go with what is there; a new one takes nothing away.
    let refused = ask_for(&shared, wish(&text, Some(2))).await.unwrap_err();
    assert_eq!(refused, Refused::Change(change::Refused::Backgrounds));
    let ideas = ask_for(&shared, wish(&text, None)).await.unwrap();
    assert_eq!(lights(&ideas[0]).len(), 1);
}
