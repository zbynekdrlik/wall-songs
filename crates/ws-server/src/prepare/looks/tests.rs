//! With a root folder of its own. The texts are public-domain carols.

use super::*;
use crate::testing::Folder;
use ws_api::prepare::{Property, Style};
use ws_rig::presenter::Page;

const SONG: &str = r##"
number = 900
title = "Koleda"
bpm = 120
[style]
font = "Big Shoulders"
[[main]]
number = 1
text = "Pokoj"
[[main]]
number = 2
text = "Narodil sa Kristus Pán"
[[second]]
number = 1
text = "Radujme sa!"
lock = { glow = "#00ff00" }
[[second]]
number = 2
text = "Narodil sa Kristus Pán, veseľme sa"
"##;

fn root(name: &str) -> (Folder, Bench) {
    let root = Folder::new(&format!("looks-{name}"));
    root.write("songs/900.toml", SONG);
    let bench = Bench::new(root.0.clone());
    (root, bench)
}

fn slides(number: u16, texts: &[&str]) -> Presentation {
    let page = |text: &&str| Page {
        id: String::new(),
        text: (*text).into(),
    };
    Presentation {
        id: number.to_string(),
        name: format!("{number} Hviezda"),
        number: Some(number),
        pages: texts.iter().map(page).collect(),
        ..Presentation::default()
    }
}

#[test]
fn every_song_of_the_event_says_what_is_its_own() {
    let (root, bench) = root("songs");
    // A file that says only how the slides look.
    let look = "number = 901\ntitle = \"Hviezda\"\nbpm = 90\n[style]\nsize = 0.5\n";
    root.write("songs/901.toml", look);
    let star = Some(slides(901, &["", "Dobrá novina"]));
    let coming = [
        (901, star),
        (900, None),
        (901, None),
        (902, Some(slides(902, &["Ó, noc"]))),
        (903, None),
        (904, Some(slides(904, &[""]))),
    ];
    let songs = told(&bench, &coming, false).unwrap().songs;
    let of = |number, title: &str, own: &[Property], shown: &[(Named, u16)]| Styled {
        number,
        title: title.into(),
        own: own.iter().copied().collect(),
        shown: shown.to_vec(),
    };
    let koleda = of(
        900,
        "Koleda",
        &[Property::Font, Property::Glow],
        // The first one that is long enough, and the one with a light of its own.
        &[(Named::Main, 2), (Named::Second, 1)],
    );
    let expected = [
        of(901, "Hviezda", &[Property::Size], &[(Named::Main, 1)]),
        koleda.clone(),
        of(902, "Hviezda", &[], &[(Named::Main, 1)]),
    ];
    assert_eq!(songs, expected);
    // Without an event every file with a text counts.
    let songs = told(&bench, &[], false).unwrap().songs;
    assert_eq!(songs, [koleda]);
}

#[test]
fn a_font_says_what_it_cannot_write() {
    let (_root, bench) = root("fonts");
    let coming = [(902, Some(slides(902, &["Ó, noc \u{4e2d}"])))];
    let fonts = told(&bench, &coming, false).unwrap().fonts;
    let offers: Vec<(&str, f32)> = fonts.iter().map(|f| (&*f.family, f.weight)).collect();
    let expected = [
        ("Anton", 400.0),
        ("Big Shoulders", 400.0),
        ("Big Shoulders", 700.0),
        ("Big Shoulders", 900.0),
    ];
    assert_eq!(offers, expected);
    assert!(
        fonts.iter().all(|font| font.missing == "\u{4e2d}"),
        "{fonts:?}"
    );
    assert_eq!(fonts[1].file, fonts[3].file);
    assert_ne!(fonts[0].file, fonts[1].file);
    // Also in capitals, which a style can ask for.
    let library = bench.open().unwrap().1;
    let song = song_of(
        &slides(1, &["\u{1d79}"]),
        None,
        &library.theme().types[0].motion,
        &[],
        &[],
    );
    let capital = "\u{1d79}".to_uppercase();
    let missing = fonts_of(&library, song);
    assert!(
        missing.contains("\u{1d79}") && missing.contains(&capital),
        "{missing}"
    );
}

fn fonts_of(library: &Library, song: Song) -> String {
    fonts(library, &[song]).remove(0).missing
}

fn draft(bench: &Bench, change: impl FnOnce(&mut Style)) -> StyleDraft {
    let EventStyle {
        version, mut style, ..
    } = told(bench, &[], false).unwrap();
    change(&mut style);
    StyleDraft {
        version,
        before: false,
        style,
    }
}

fn saved(bench: &Bench, draft: &StyleDraft) -> Result<(), Refused> {
    bench
        .restyle(|library| changed(bench, library, draft))
        .map(drop)
}

#[test]
fn a_style_is_saved_on_the_version_that_is_on_the_page_and_can_come_back() {
    let (_root, bench) = root("save");
    let first = told(&bench, &[], false).unwrap();
    assert!(!first.has_before);
    let blue = draft(&bench, |style| {
        style.look.colour = "#0000ff".into();
        style.everywhere.insert(Property::Colour);
    });
    saved(&bench, &blue).unwrap();
    let now = told(&bench, &[], false).unwrap();
    assert_eq!(now.style, blue.style);
    assert!(now.has_before && now.version != first.version);
    // Whoever still has the old one on the page writes over nothing.
    assert_eq!(saved(&bench, &blue), Err(Refused::Stale));

    // The version before is shown, and it is saved as the newest one.
    let before = told(&bench, &[], true).unwrap();
    assert_eq!(
        (before.style.clone(), &before.version),
        (first.style.clone(), &now.version)
    );
    let back = StyleDraft {
        version: before.version,
        before: true,
        style: before.style,
    };
    saved(&bench, &back).unwrap();
    assert_eq!(told(&bench, &[], false).unwrap().style, first.style);
    let wrong = draft(&bench, |style| style.look.size = 9.0);
    assert!(matches!(saved(&bench, &wrong), Err(Refused::Change(_))));
}

#[test]
fn only_songs_with_a_text_are_drawn() {
    let (_root, bench) = root("draw");
    let same = |theme: &Theme| Ok(theme.clone());
    let one = |song, phrase| Poster {
        song,
        phrase,
        ..Poster::default()
    };
    let star = [(902, Some(slides(902, &["Ó, noc"])))];
    let draw = |phrases: &[Poster]| {
        let film = drawn(&bench, &star, same, phrases, bench.turn(false));
        film.map(|film| film.map(|film| film.count))
    };
    assert_eq!(draw(&[one(900, 2), one(902, 1)]), Ok(Some(2)));
    assert_eq!(draw(&[one(903, 1)]), Err("song 903 has no text".into()));
    assert!(draw(&[one(900, 7)]).unwrap_err().contains("phrase 7"));
    // Too many are refused before one of them is looked for.
    let many = vec![one(903, 1); POSTERS + 1];
    assert_eq!(draw(&many), Err("65 pictures: 1 to 64".into()));
    assert_eq!(draw(&many[1..]), Err("song 903 has no text".into()));
    assert_eq!(draw(&[]), Err("0 pictures: 1 to 64".into()));
}
