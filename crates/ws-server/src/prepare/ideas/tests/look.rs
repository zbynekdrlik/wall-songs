//! Drafts of the look of the letters.

use super::*;
use ws_api::prepare::{OwnLook, Property};

fn wish(text: &str) -> Wish {
    Wish {
        draft: draft(&version(text), Vec::new()),
        about: About::Look,
        words: "pokojnejšie".into(),
    }
}

/// A draft with these values and those of the sample for the rest.
fn one(name: &str, values: &Value) -> Value {
    let mut draft = json!({
        "name": name, "why": "Prečo.",
        "font": "Anton 400", "size": 1, "capitals": true,
        "colour": "#FFF4DC", "glow": "#ff9a2e", "accent": "#ffffff", "outline": "#ffffff",
        "shadow": 0.6, "shadow_colour": "#000000",
    });
    let values = values.as_object().unwrap().clone();
    draft.as_object_mut().unwrap().extend(values);
    draft
}

fn look(idea: &Idea) -> &OwnLook {
    match &idea.made {
        Made::Look(look) => look,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_ai_gets_both_looks_and_the_fonts_that_can_write_the_song() {
    let (root, bench) = root("ideas-look-asked");
    let text = format!("{SONG}\n[style]\nglow = \"#2040ff\"\n");
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let seen = answers(&root, 200, "{}").await;
    let refused = ask_for(&shared, wish(&text)).await.unwrap_err();
    assert_eq!(refused, Refused::Silent(Silent::Nothing));
    let asked = seen.lock().unwrap().pop().unwrap();
    assert_eq!(asked["user"], "song_look");
    let said = |place: usize| asked["messages"][place]["content"].as_str().unwrap();
    assert!(said(0).contains("Three drafts") && said(0).contains("about the look"));
    let told = said(1);
    let line = |begin: &str| {
        let line = told.lines().find_map(|line| line.strip_prefix(begin));
        let line = line.unwrap_or_else(|| panic!("{begin:?} in {told}"));
        serde_json::from_str::<Value>(line).unwrap()
    };
    let (event, now) = (
        line("The look of the event: "),
        line("The look of the song now: "),
    );
    assert_eq!(event["glow"], "#ff9a2e");
    // Whatever the AI can change it knows as it is.
    let mut known = event.clone();
    let shadow = known["shadow"].take();
    assert!((shadow.as_f64().unwrap() - 0.6).abs() < 1e-6, "{shadow}");
    let expected = json!({
        "font": "Anton 400", "size": 1.0, "capitals": true,
        "colour": "#fff4dc", "glow": "#ff9a2e", "accent": "#ffffff", "outline": "#ffffff",
        "shadow": null, "shadow_colour": "#000000",
    });
    assert_eq!(known, expected);
    assert_eq!(now["glow"], "#2040ff");
    assert_eq!(
        (&now["font"], &now["capitals"]),
        (&json!("Anton 400"), &json!(true))
    );
    assert!(!told.contains("same in all songs"), "{told}");
    let form = &asked["response_format"]["json_schema"]["schema"]["properties"]["first"];
    assert_eq!(form["required"].as_array().unwrap().len(), 11);
    let fonts = form["properties"]["font"]["enum"].as_array().unwrap();
    assert!(fonts.contains(&json!("Anton 400")), "{fonts:?}");
}

/// Whatever it lacks, the song has it already. Another font that cannot write a letter is no offer.
#[tokio::test]
async fn a_font_without_a_letter_is_offered_only_when_the_song_has_it() {
    let (root, bench) = root("ideas-look-fonts");
    let text = SONG.replace("Veseľme sa!", "Veseľme sa! \u{4e2d}");
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let seen = answers(&root, 200, "{}").await;
    ask_for(&shared, wish(&text)).await.unwrap_err();
    let asked = seen.lock().unwrap().pop().unwrap();
    let form = &asked["response_format"]["json_schema"]["schema"]["properties"]["first"];
    assert_eq!(form["properties"]["font"]["enum"], json!(["Anton 400"]));
    // The song has none that is here: there is nothing to choose from.
    let text = format!("{text}\n[style]\nfont = \"Nowhere\"\n");
    root.write("songs/900.toml", &text);
    ask_for(&shared, wish(&text)).await.unwrap_err();
    let asked = seen.lock().unwrap().pop().unwrap();
    let form = &asked["response_format"]["json_schema"]["schema"]["properties"]["first"];
    let parts = form["properties"].as_object().unwrap();
    assert!(parts.contains_key("size") && !parts.contains_key("font"));
}

/// The remark in the file would go with the glow, so the page could not save that draft.
#[tokio::test]
async fn a_look_that_only_the_file_can_get_is_no_offer() {
    let (root, bench) = root("ideas-look-file");
    let style = "style = { glow = \"#2040ff\" # as on the poster\n , size = 1.0 }";
    let text = format!("{style}\n{SONG}");
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let drafts = [
        one("Ako akcia", &json!({})),
        one("Biela", &json!({ "glow": "#ffffff" })),
    ];
    answers(&root, 200, &answer(&drafts)).await;
    let ideas = ask_for(&shared, wish(&text)).await.unwrap();
    let names: Vec<&str> = ideas.iter().map(|idea| &*idea.name).collect();
    assert_eq!(names, ["Biela"]);
}

#[tokio::test]
async fn what_the_event_holds_is_not_asked_for_and_not_changed() {
    let (root, bench) = root("ideas-look-held");
    let theme = |held: &str| {
        let sample = crate::library::SAMPLE_THEME;
        root.write("theme.toml", &format!("everywhere = [{held}]\n{sample}"));
    };
    let config = format!("theme = {:?}\n", root.0.join("theme.toml"));
    let (shared, _) = shared(bench);
    let drafts = [
        one("Modrá", &json!({ "glow": "#2040ff", "size": 1.3 })),
        one("Len veľkosť", &json!({ "size": 0.7 })),
    ];
    let seen = answers(&root, 200, &answer(&drafts)).await;
    let ai = std::fs::read_to_string(root.0.join("config.toml")).unwrap();
    root.write("config.toml", &(config + &ai));
    theme(r#""size", "font""#);
    let ideas = ask_for(&shared, wish(SONG)).await.unwrap();
    let [idea] = &ideas[..] else {
        panic!("{ideas:?}");
    };
    let made = look(idea);
    assert_eq!(made.own, [Property::Glow].into());
    assert_eq!((&*made.look.glow, made.look.size), ("#2040ff", 1.0));
    let asked = seen.lock().unwrap().pop().unwrap();
    let told = asked["messages"][1]["content"].as_str().unwrap();
    assert!(told.contains("same in all songs"), "{told}");
    let form = &asked["response_format"]["json_schema"]["schema"]["properties"]["first"];
    let parts = &form["properties"];
    assert!(parts["size"].is_null() && parts["font"].is_null() && !parts["glow"].is_null());

    theme(r#""size", "font", "capitals", "colour", "glow", "accent", "outline", "shadow""#);
    let refused = ask_for(&shared, wish(SONG)).await.unwrap_err();
    let why = "the event holds the whole look of its songs".to_string();
    assert_eq!(refused, why.into());
    assert!(seen.lock().unwrap().is_empty(), "not worth a question");
}

#[tokio::test]
async fn a_look_is_the_song_s_own_only_where_it_is_another_one() {
    let (root, bench) = root("ideas-look");
    let text = format!("{SONG}\n[style]\nglow = \"#2040ff\"\nsize = 1.0\n");
    root.write("songs/900.toml", &text);
    let (shared, _) = shared(bench);
    let drafts = [
        // The glow goes back to that of the event, and the size stays the song's own.
        one(
            "Tieň",
            &json!({ "size": 1, "shadow": 7, "shadow_colour": "#0A0A20", "font": "Nowhere 400" }),
        ),
        one("Farba", &json!({ "glow": "#2040FF", "size": 9.0 })),
        // As it is, in other letters.
        one("To isté", &json!({ "glow": "#2040FF" })),
    ];
    answers(&root, 200, &answer(&drafts)).await;
    let ideas = ask_for(&shared, wish(&text)).await.unwrap();
    let names: Vec<&str> = ideas.iter().map(|idea| &*idea.name).collect();
    assert_eq!(names, ["Tieň", "Farba"]);
    let shadow = look(&ideas[0]);
    assert_eq!(shadow.own, [Property::Size, Property::Shadow].into());
    let has = &shadow.look;
    assert_eq!((has.shadow, &*has.shadow_colour), (1.0, "#0a0a20"));
    assert_eq!((&*has.glow, &*has.font), ("#ff9a2e", "Anton"));
    assert_eq!(look(&ideas[1]).look.size, 1.5);

    // As the page saves it.
    let mut whole = draft(&version(&text), Vec::new());
    whole.look = Some(shadow.clone());
    let library = shared.bench.open().unwrap().1;
    let saved = super::super::super::changed(&shared.bench, &library, 900, &whole).unwrap();
    assert!(
        saved.contains("shadow_colour = \"#0a0a20\"") && !saved.contains("glow = \"#"),
        "{saved}"
    );

    // One that cannot be read leaves the others.
    let drafts = [
        one("Bez farby", &json!({ "glow": "modrá" })),
        one("Dobrá", &json!({ "glow": "#ffffff" })),
    ];
    answers(&root, 200, &answer(&drafts)).await;
    let ideas = ask_for(&shared, wish(&text)).await.unwrap();
    assert_eq!((ideas.len(), &*ideas[0].name), (1, "Dobrá"));
}
