//! With a root folder of its own, and pictures from whatever graphics card there is. The texts
//! are public-domain carols.

use super::*;
use crate::testing::film;
use ws_model::Colour;

pub(super) struct Root(pub PathBuf);

impl Root {
    pub fn new(name: &str) -> Root {
        let path = std::env::temp_dir().join(format!("ws-bench-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Root(path)
    }

    pub fn bench(&self) -> Bench {
        Bench::new(self.0.clone())
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }

    /// The names in the folder `songs`.
    fn songs(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.0.join("songs")).unwrap();
        let mut names: Vec<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        names
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}

fn song(number: u16, text: &str) -> String {
    format!(
        "number = {number}\ntitle = \"Koleda\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"{text}\""
    )
}

/// A path from the root folder, as this system writes it.
fn in_songs(name: &str) -> String {
    Path::new("songs").join(name).display().to_string()
}

#[test]
fn a_song_is_saved_and_the_versions_before_it_are_kept() {
    let root = Root::new("versions");
    let bench = root.bench();
    assert_eq!(bench.list().unwrap(), []);
    let texts = ["Narodil sa", "Radujme sa", "Veseľme sa"].map(|text| song(9, text));
    let first = Written {
        file: in_songs("009.toml"),
        kept: None,
        notes: vec![],
    };
    // The folder is not there yet.
    assert_eq!(bench.write(&texts[0]).unwrap(), first);
    assert_eq!(bench.write(&texts[0]).unwrap(), first, "it is the same");
    assert_eq!(root.songs(), ["009.toml"]);

    let mut kept = Vec::new();
    for text in &texts[1..] {
        let written = bench.write(text).unwrap();
        assert_eq!(written.file, first.file);
        kept.push(written.kept.unwrap());
    }
    assert!(kept[0] < kept[1], "sorted by time: {kept:?}");
    assert_eq!(root.songs().len(), 3, "nothing else is left");
    assert_eq!(root.read(&kept[0]), texts[0]);
    let versions = [2, 1, 0].map(|back| bench.read(9, back).unwrap());
    assert_eq!(versions, texts);
    let too_far = bench.read(9, 3).unwrap_err();
    assert_eq!(
        too_far,
        format!("{} has 2 older versions", in_songs("009.toml"))
    );

    let list = bench.list().unwrap();
    let only = Listed {
        number: Some(9),
        title: Some("Koleda".into()),
        phrases: 1,
        file: in_songs("009.toml"),
    };
    assert_eq!(list, [only], "a version before is not a song");
}

#[test]
fn a_song_that_cannot_be_drawn_is_refused_and_changes_nothing() {
    let root = Root::new("refused");
    let bench = root.bench();
    let good = song(900, "Radujme sa!");
    bench.write(&good).unwrap();
    for (text, reason) in [
        ("number = \"nine\"".to_string(), "number"),
        (song(900, " "), "the text is empty"),
        (format!("{good}\nmotion = \"nowhere\""), "nowhere"),
        (format!("{good}\npath = \"../config.toml\""), "path"),
    ] {
        let refused = bench.write(&text).unwrap_err();
        assert!(refused.contains(reason), "{reason}: {refused}");
    }
    assert_eq!(root.songs(), ["900.toml"]);
    assert_eq!(bench.read(900, 0).unwrap(), good);
}

#[test]
fn a_song_has_a_size_that_can_be_drawn() {
    let root = Root::new("size");
    let bench = root.bench();
    let mut text = song(900, "Pán");
    text += "\n#";
    text += &"x".repeat(LARGEST - text.len());
    assert!(bench.write(&text).is_ok());
    text.push('x');
    let refused = bench.write(&text).unwrap_err();
    assert_eq!(refused, "the song has more than 262144 bytes");
    // Letters are counted as a reader counts them, on both tracks.
    let second = |count: usize| {
        let words = "áááá ".repeat(count / 4) + &"á".repeat(count % 4);
        song(900, "Pán") + &format!("\n[[second]]\nnumber = 4\ntext = \"{words}\"")
    };
    assert!(bench.write(&second(LETTERS)).is_ok());
    let refused = bench.write(&second(LETTERS + 1)).unwrap_err();
    assert_eq!(refused, "phrase 4 has more than 500 letters");
}

#[test]
fn a_failed_attempt_leaves_nothing_behind() {
    let root = Root::new("failed");
    // Nothing can take the place of a folder.
    root.write("songs/900.toml/inside", "");
    let path = root.0.join("songs").join("900.toml");
    assert!(replace(&path, Some(b"before"), "after").is_err());
    assert_eq!(root.songs(), ["900.toml"]);
}

/// Whoever cannot read a file cannot keep its version either.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let root = Root::new("unreadable");
    let text = song(900, "Radujme sa!");
    root.write("songs/900.toml", &text);
    let path = root.0.join("songs/900.toml");
    let allow = |mode| std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o200);
    let refused = root.bench().write(&song(900, "Pán")).unwrap_err();
    assert!(refused.contains("900.toml"), "{refused}");
    allow(0o600);
    assert_eq!(root.read("songs/900.toml"), text);
    assert_eq!(root.songs(), ["900.toml"]);
}

#[test]
fn what_is_done_differently_is_told() {
    let root = Root::new("notes");
    let text =
        song(900, "Radujme sa!").replace("[[main]]", "[style]\nfont = \"Nowhere\"\n[[main]]");
    let notes = root.bench().write(&text).unwrap().notes;
    assert!(
        notes.len() == 1 && notes[0].contains("Nowhere"),
        "{notes:?}"
    );
}

#[test]
fn a_song_goes_into_its_own_file_and_never_out_of_the_folder() {
    let root = Root::new("files");
    let bench = root.bench();
    // The song that plays by itself can be anywhere; it is not one that is written here.
    root.write("config.toml", "song = \"alone.toml\"");
    root.write("alone.toml", &song(900, "Sám"));
    root.write("songs/koleda.toml", &song(901, "Radujme sa"));
    root.write("songs/902 nova.toml", "number = ");
    root.write("songs/904.toml", &song(903, "Pán"));

    let written = |number: u16| bench.write(&song(number, "Veseľme sa")).map(|w| w.file);
    assert_eq!(written(900).unwrap(), in_songs("900.toml"));
    assert_eq!(root.read("alone.toml"), song(900, "Sám"));
    assert_eq!(written(901).unwrap(), in_songs("koleda.toml"));
    assert_eq!(written(902).unwrap(), in_songs("902 nova.toml"));
    assert_eq!(bench.read(902, 1).unwrap(), "number = ", "it is not lost");
    assert_eq!(written(903).unwrap(), in_songs("904.toml"));
    let taken = format!("{} is another song", in_songs("904.toml"));
    assert_eq!(written(904).unwrap_err(), taken);
    let missing = bench.read(904, 0).unwrap_err();
    assert_eq!(missing, "there is no file of song 904 in songs");
}

#[test]
fn a_picture_has_the_shape_of_the_wall() {
    let config = |width, height| Config {
        width,
        height,
        ..Config::default()
    };
    assert_eq!(height(&config(1920, 1080), 480), 270);
    assert_eq!(height(&config(1000, 333), 1280), 426);
    // A graphics card has its limits.
    assert_eq!(height(&config(16, 8192), 480), 4096);
    assert_eq!(height(&config(8192, 16), 480), 16);
}

/// All of them on one sheet.
fn sheet(pictures: &[Still], columns: usize) -> Still {
    let size = [pictures[0].width, pictures[0].height];
    let mut sheet = Sheet::new(pictures.len(), columns, size, GAP);
    for (place, picture) in pictures.iter().enumerate() {
        sheet.put(place, picture);
    }
    sheet.still
}

#[test]
fn a_sheet_is_read_like_a_page() {
    let picture = |value: u8| Still {
        width: 2,
        height: 1,
        rgba: [[value; 4], [value + 1; 4]].concat(),
    };
    let sheet = sheet(&[picture(10), picture(20), picture(30)], 2);
    // Two pictures and the gap between them; two lines and the gap between those.
    assert_eq!((sheet.width, sheet.height), (8, 6));
    let mut expected = vec![96; 8 * 6];
    for (at, value) in [(0, 10), (1, 11), (6, 20), (7, 21), (40, 30), (41, 31)] {
        expected[at] = value;
    }
    let first: Vec<u8> = sheet.rgba.iter().step_by(4).copied().collect();
    assert_eq!(first, expected);
    let one = self::sheet(&[picture(10)], 4);
    assert_eq!(one, picture(10), "no gap around");
}

/// A low wall: a small picture for a software card, and the shape has to come from here.
const WALL: &str = "width = 1920\nheight = 288";

/// The first phrase comes slowly out of the dark: a later picture is a brighter one.
const DAWN: &str = r#"
number = 900
title = "Koleda"
bpm = 60
motion = []
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
beats = 4
[[main.whole]]
set = "opacity"
keys = [{ second = 0, to = 0 }, { second = 4, to = 1 }]
[[main]]
number = 3
text = "Radujme sa!"
[[second]]
number = 1
text = "Veseľme sa!"
"#;

/// With two texts in each other's place. The song has the same letters then, and only so the
/// same text is the same picture to the last bit.
fn swapped(song: &str, one: &str, other: &str) -> String {
    let song = song.replace(one, "@").replace(other, one);
    song.replace('@', other)
}

fn phrase(track: Track, number: u16) -> Phrase {
    Phrase {
        song: 900,
        draft: None,
        track,
        number,
        beat: None,
        behind: Behind::default(),
    }
}

fn decoded(png: &[u8]) -> Still {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgba).unwrap();
    Still {
        width: info.width,
        height: info.height,
        rgba,
    }
}

/// How much light is in a part of a picture.
pub(super) fn light(picture: &Still, [left, top, width, height]: [u32; 4]) -> u64 {
    let rows = (top..top + height).flat_map(|y| (left..left + width).map(move |x| (x, y)));
    rows.map(|(x, y)| {
        let [red, green, blue, alpha] = picture.pixel(x, y);
        assert_eq!(alpha, 255, "the wall is black, not transparent");
        u64::from(red) + u64::from(green) + u64::from(blue)
    })
    .sum()
}

// Pictures are compared with `==`, because `assert_eq!` would print all of their bytes.

/// The picture of a phrase at a time.
fn drawn(bench: &Bench, phrase: &Phrase, second: f64) -> Still {
    let drawn = bench.picture(phrase, second).unwrap();
    assert_eq!(drawn.seconds, [second]);
    let picture = decoded(&drawn.png);
    assert_eq!((picture.width, picture.height), (1280, 192));
    picture
}

#[test]
fn a_phrase_is_drawn_at_its_time() {
    let root = Root::new("time");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let first = phrase(Track::Main, 1);
    let light = |second| light(&drawn(&bench, &first, second), [0, 0, 1280, 192]);
    assert_eq!(light(0.0), 0);
    assert!(light(4.0) > 0);
}

#[test]
fn the_right_phrase_is_drawn_also_from_a_draft() {
    let root = Root::new("picture");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let third = drawn(&bench, &phrase(Track::Main, 3), 4.0);
    assert!(third != drawn(&bench, &phrase(Track::Second, 1), 4.0));
    // The number counts, not the place in the list. A draft is drawn and not saved.
    let draft = Phrase {
        draft: Some(swapped(DAWN, "Narodil sa Kristus Pán", "Radujme sa!")),
        ..phrase(Track::Main, 1)
    };
    assert!(
        drawn(&bench, &draft, 4.0) == third,
        "the same text and time"
    );
    assert_eq!(root.read("songs/900.toml"), DAWN);
    assert_eq!(root.songs(), ["900.toml"]);
}

#[test]
fn a_row_shows_a_phrase_from_its_start_to_its_end() {
    let root = Root::new("row");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let first = phrase(Track::Main, 1);
    let row = bench.row(&first, 0.0, None, 5).unwrap();
    assert_eq!(row.seconds, [0.0, 1.0, 2.0, 3.0, 4.0]);
    let sheet = decoded(&row.png);
    assert_eq!((sheet.width, sheet.height), (4 * 480 + 3 * 4, 2 * 72 + 4));
    let places = [[0, 0], [484, 0], [968, 0], [1452, 0], [0, 76]];
    let lights = places.map(|[left, top]| light(&sheet, [left, top, 480, 72]));
    assert!(lights[0] == 0 && lights.is_sorted(), "{lights:?}");
    assert!(lights[4] > lights[1] && lights[1] > 0, "{lights:?}");

    let part = bench.row(&first, 1.0, Some(2.0), 3).unwrap();
    assert_eq!(part.seconds, [1.0, 1.5, 2.0]);
}

#[test]
fn the_graphics_card_is_open_for_every_size_of_the_wall() {
    let root = Root::new("ready");
    let bench = root.bench();
    let open = || bench.alone().open.keys().copied().collect::<Vec<_>>();
    // Also with no song at all.
    bench.get_ready().unwrap();
    assert_eq!(open(), [[480, 270], [1280, 720]]);
    root.write("config.toml", WALL);
    bench.get_ready().unwrap();
    assert_eq!(open(), [[480, 72], [1280, 192]]);
    bench.switch(PowerState::Off);
    assert_eq!(bench.get_ready(), Err(OFF.into()));
    assert!(open().is_empty());
}

#[test]
fn the_graphics_card_stays_open_for_the_next_picture() {
    let root = Root::new("open");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let open = || bench.alone().open.keys().copied().collect::<Vec<_>>();
    let [first, third] = [1, 3].map(|number| phrase(Track::Main, number));
    let before = drawn(&bench, &first, 4.0);
    assert_eq!(open(), [[1280, 192]]);

    // Another song has letters of its own.
    let other = Phrase {
        draft: Some(DAWN.replace("Narodil sa Kristus Pán", "Čas radosti, veselosti")),
        ..first.clone()
    };
    assert!(drawn(&bench, &other, 4.0) != before);
    assert!(drawn(&bench, &first, 4.0) == before);
    assert!(drawn(&bench, &third, 4.0) != before);
    assert_eq!(open(), [[1280, 192]]);

    bench.row(&first, 0.0, None, 2).unwrap();
    assert_eq!(open(), [[480, 72], [1280, 192]]);

    // Until it is switched off.
    bench.switch(PowerState::Off);
    assert!(open().is_empty());
    let refused = bench.picture(&first, 4.0).unwrap_err();
    assert_eq!(refused, OFF);
    let no_film = bench
        .film(&first, None, false, bench.turn(false))
        .unwrap_err();
    assert_eq!(no_film, OFF);
    assert!(open().is_empty());
    bench.switch(PowerState::On);
    assert!(drawn(&bench, &first, 4.0) == before);
}

#[test]
fn what_cannot_be_drawn_is_told() {
    let root = Root::new("wrong");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let first = phrase(Track::Main, 1);
    for second in [-0.1, f64::NAN, f64::INFINITY, 3600.1] {
        let refused = bench.picture(&first, second).unwrap_err();
        assert!(refused.contains("is not a time in a phrase"), "{refused}");
    }
    for count in [0, 1, 13] {
        let refused = bench.row(&first, 0.0, None, count).unwrap_err();
        assert_eq!(refused, format!("{count} pictures: a row has 2 to 12"));
    }
    for (from, to) in [
        (-1.0, Some(1.0)),
        (2.0, Some(2.0)),
        (3.0, Some(2.0)),
        (4.0, None),
        (0.0, Some(3600.1)),
        (f64::NAN, Some(1.0)),
        (0.0, Some(f64::NAN)),
    ] {
        let refused = bench.row(&first, from, to, 2).unwrap_err();
        assert!(refused.contains("is not a part of a phrase"), "{refused}");
    }
    let refused = |change: &dyn Fn(&mut Phrase)| {
        let mut phrase = first.clone();
        change(&mut phrase);
        bench.picture(&phrase, 0.0).unwrap_err()
    };
    let other = refused(&|phrase| phrase.number = 2);
    assert_eq!(other, "song 900 has no main phrase 2");
    let missing = refused(&|phrase| phrase.song = 901);
    assert_eq!(missing, "there is no file of song 901 in songs");
    let draft = refused(&|phrase| phrase.draft = Some(song(901, "Pán")));
    assert_eq!(draft, "this is song 901, not 900");
    let broken = refused(&|phrase| phrase.draft = Some("number = ".into()));
    assert!(broken.contains("cannot be read"), "{broken}");
}

// Films. Their pictures are those of a row, but as a JPEG: a little different.

/// One second long, on the second track, and slowly out of the dark.
const SHORT: &str = r#"
number = 900
title = "Koleda"
bpm = 120
motion = []
[[main]]
number = 1
text = "Narodil sa Kristus Pán"
[[second]]
number = 1
text = "Radujme sa!"
[[second]]
number = 4
text = "Veseľme sa!"
beats = 2.1
[[second.whole]]
set = "opacity"
keys = [{ second = 0, to = 0 }, { second = 1, to = 1 }]
"#;

/// The picture at a place of a film.
pub(super) fn picture_of(film: &Film, place: u32) -> Still {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options};
    let options = options::DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(&film.jpeg), options);
    let rgba = decoder.decode().unwrap();
    let info = decoder.info().unwrap();
    let sheet = Still {
        width: info.width.into(),
        height: info.height.into(),
        rgba,
    };
    let [width, height] = film.size;
    let rows = film.count.div_ceil(film.columns);
    let expected = (film.columns * width, rows * height);
    assert_eq!((sheet.width, sheet.height), expected);
    let (left, top) = (place % film.columns * width, place / film.columns * height);
    let points = (0..height).flat_map(|y| (0..width).map(move |x| (left + x, top + y)));
    Still {
        width,
        height,
        rgba: points.flat_map(|(x, y)| sheet.pixel(x, y)).collect(),
    }
}

/// How far two pictures are from each other, for a point and a colour.
pub(super) fn difference(one: &Still, other: &Still) -> f64 {
    let pairs = one.rgba.iter().zip(&other.rgba);
    let all: u64 = pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    all as f64 / one.rgba.len() as f64
}

#[test]
fn a_film_shows_the_whole_phrase_picture_by_picture() {
    let root = Root::new("film");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", SHORT);
    let bench = root.bench();
    let last = phrase(Track::Second, 4);
    let film = bench
        .film(&last, None, false, bench.turn(false))
        .unwrap()
        .unwrap();
    // 2.1 beats are 1.05 seconds, and the last picture begins before the end.
    assert_eq!((film.count, film.columns, film.rate), (27, 3, 25));
    assert_eq!(film.size, [480, 72]);
    let all = |picture: &Still| light(picture, [0, 0, 480, 72]);
    assert_eq!(all(&picture_of(&film, 0)), 0, "it comes out of the dark");
    // The fourth picture of a row over the same time is the one after 0.6 seconds.
    let row = decoded(&bench.row(&last, 0.0, Some(0.8), 5).unwrap().png);
    let there = |x: u32, y: u32| row.pixel(3 * 484 + x, y);
    let points = (0..72).flat_map(|y| (0..480).map(move |x| (x, y)));
    let there = Still {
        width: 480,
        height: 72,
        rgba: points.flat_map(|(x, y)| there(x, y)).collect(),
    };
    let far = |place| difference(&picture_of(&film, place), &there);
    let [before, same, after] = [far(5), far(15), far(26)];
    assert!(
        same < 1.5 && before > 2.0 * same && after > 2.0 * same,
        "{before} {same} {after}"
    );

    // It is drawn on the card for the small pictures, and a draft is drawn as well.
    assert_eq!(
        bench.alone().open.keys().copied().collect::<Vec<_>>(),
        [[480, 72]]
    );
    let draft = Phrase {
        draft: Some(SHORT.replace("beats = 2.1", "beats = 1")),
        ..last
    };
    let film = bench
        .film(&draft, None, false, bench.turn(false))
        .unwrap()
        .unwrap();
    assert_eq!((film.count, film.columns), (13, 2));
}

#[test]
fn a_film_shows_the_phrase_as_its_passage_moves_it() {
    let root = Root::new("film-passage");
    root.write("config.toml", WALL);
    let passage = "number = 900\ntitle = \"Koleda\"\nbpm = 120\nmotion = []\n\
                   [[motions.dark.whole]]\nset = \"opacity\"\nkeys = [{ beat = 0, to = 0 }]\n\
                   [[part]]\nfrom = 8\nto = 16\nmotion = \"dark\"\n\
                   [[main]]\nnumber = 1\ntext = \"Radujme sa!\"\nbeats = 1";
    root.write("songs/900.toml", passage);
    let bench = root.bench();
    let light_at = |beat| {
        let phrase = Phrase {
            beat,
            ..phrase(Track::Main, 1)
        };
        let film = bench
            .film(&phrase, None, false, bench.turn(false))
            .unwrap()
            .unwrap();
        light(&picture_of(&film, 5), [0, 0, 480, 72])
    };
    assert_eq!(light_at(Some(9.0)), 0);
    assert!(light_at(None) > 0 && light_at(Some(16.0)) > 0);
}

/// The wall, and loops in a folder that somebody has looked through.
pub(super) fn with_loops(name: &str) -> (Root, Bench) {
    let root = Root::new(name);
    root.write(
        "config.toml",
        &format!("{WALL}\n[backgrounds]\nfolders = [\"loops\"]"),
    );
    root.write("songs/900.toml", BEHIND);
    let folder = root.0.join("loops");
    std::fs::create_dir(&folder).unwrap();
    // Half a second red, then half a second green.
    let colours = [[0xf800; 13], [0x07e0; 13]].concat();
    film(&folder.join("Red.mov"), [64, 64], &colours);
    film(&folder.join("Blue.mov"), [64, 64], &[0x001f]);
    let bench = root.bench();
    let running = crate::films::start(vec![folder], bench.films().clone()).unwrap();
    crate::testing::soon(|| bench.films().known());
    drop(running);
    (root, bench)
}

const BEHIND: &str = r#"
number = 900
title = "Koleda"
bpm = 60
motion = []
[[main]]
number = 1
text = "Radujme sa!"
beats = 1
[[background]]
number = 2
loops = [{ file = "red.mov" }, { file = "Blue.mov", over = "screen", strength = 0.5 }]
[[background]]
number = 3
loops = [{ file = "Gone.mov" }, { file = "Blue.mov" }]
"#;

/// Something red for the drawings.
pub(super) const BAND: Band = Band {
    bpm: 60.0,
    colours: Colours {
        light: Colour { r: 255, g: 0, b: 0 },
        second: Colour { r: 255, g: 0, b: 0 },
        letters: Colour { r: 255, g: 0, b: 0 },
    },
};

/// Red, green and blue of a whole picture, all its points together.
fn colours_in(still: &Still) -> [u64; 3] {
    let points = still.rgba.as_chunks::<4>().0;
    [0, 1, 2].map(|part| points.iter().map(|point| u64::from(point[part])).sum())
}

#[test]
fn a_drawing_needs_no_folder_and_has_the_colours_of_the_song() {
    let root = Root::new("drawn");
    root.write("config.toml", WALL);
    let song = BEHIND.replace("{ file = \"red.mov\" }", "{ live = \"aurora\" }");
    let song = song.replace(
        ", { file = \"Blue.mov\", over = \"screen\", strength = 0.5 }",
        "",
    );
    root.write(
        "songs/900.toml",
        &format!("{song}\n[style]\nglow = \"#ff0000\"\naccent = \"#ff0000\""),
    );
    let bench = root.bench();
    let of_song = bench.background(900, None, 2).unwrap();
    let [red, green, blue] = colours_in(&decoded(&of_song.png));
    // What is very bright gets a little white.
    assert!(
        red > 100_000 && red > 50 * green.max(blue),
        "{red} {green} {blue}"
    );
    assert_eq!(of_song.notes, Vec::<String>::new());
    // Another tempo is another picture, and so are other colours of a draft.
    let draft = |from, to| {
        let text = root.read("songs/900.toml").replace(from, to);
        bench.background(900, Some(text), 2).unwrap().png
    };
    assert!(draft("bpm = 60", "bpm = 90") != of_song.png);
    let [red, _, blue] = colours_in(&decoded(&draft("#ff0000", "#0000ff")));
    assert!(blue > 100_000 && blue > 50 * red, "{red} {blue}");
    // Behind a text, and alone for the page.
    let over = Phrase {
        behind: Behind::Number(2),
        ..phrase(Track::Main, 1)
    };
    let black = drawn(&bench, &phrase(Track::Main, 1), 0.2);
    assert!(colours_in(&drawn(&bench, &over, 0.2))[0] > colours_in(&black)[0]);
    let lights = parse(&root.read("songs/900.toml")).unwrap().background;
    let film = bench.film_behind(&lights[0].loops, BAND, false, bench.turn(false));
    let film = film.unwrap().unwrap();
    assert!(picture_of(&film, 2).rgba != picture_of(&film, 100).rgba);
    // One with a file still waits for the folders.
    assert_eq!(bench.background(900, None, 3).unwrap_err(), UNSEEN);
}

#[test]
fn a_drawing_has_a_small_picture() {
    let root = Root::new("small");
    root.write("config.toml", WALL);
    let bench = root.bench();
    let of = |drawing| bench.drawing(drawing, BAND.colours).unwrap();
    let rays = of(Drawing::Rays);
    assert!(rays.starts_with(&[0xff, 0xd8]) && rays.len() > 1000);
    assert!(rays != of(Drawing::Waves));
    let sizes: Vec<_> = bench.alone().mixers.keys().copied().collect();
    assert_eq!(sizes, [SMALL]);
    bench.switch(PowerState::Off);
    assert_eq!(bench.drawing(Drawing::Rays, BAND.colours), Err(OFF.into()));
}

/// The colour of a corner, where no text is.
pub(super) fn corner(picture: &Still) -> [u8; 3] {
    let [red, green, blue, _] = picture.pixel(3, 3);
    [red, green, blue]
}

pub(super) fn close(is: [u8; 3], expected: [u8; 3]) {
    let far = is.iter().zip(expected).any(|(a, b)| a.abs_diff(b) > 4);
    assert!(!far, "{is:?} is not {expected:?}");
}

#[test]
fn a_background_is_seen_as_on_the_wall() {
    let (root, bench) = with_loops("behind");
    let loops = parse(&root.read("songs/900.toml")).unwrap().background;
    let film = bench.film_behind(&loops[0].loops, BAND, false, bench.turn(false));
    let film = film.unwrap().unwrap();
    // Six seconds.
    assert_eq!((film.count, film.columns, film.rate), (150, 5, 25));
    close(corner(&picture_of(&film, 2)), [255, 0, 128]);
    close(corner(&picture_of(&film, 20)), [0, 255, 128]);
    // It began again after 26 pictures.
    close(corner(&picture_of(&film, 28)), [255, 0, 128]);
    // Nothing is black, and one that is not the newest is given up.
    let nothing = bench
        .film_behind(&[], BAND, false, bench.turn(false))
        .unwrap()
        .unwrap();
    close(corner(&picture_of(&nothing, 2)), [0; 3]);
    assert_eq!(bench.film_behind(&loops[0].loops, BAND, false, 1), Ok(None));

    // The same for an AI, and what is missing is told.
    let drawn = bench.background(900, None, 2).unwrap();
    assert_eq!(drawn.seconds, [0.0, 1.5, 3.0, 4.5]);
    let row = decoded(&drawn.png);
    assert_eq!((row.width, row.height), (4 * 480 + 3 * 4, 72));
    close(corner(&row), [255, 0, 128]);
    assert_eq!(drawn.notes, Vec::<String>::new());
    let third = bench.background(900, None, 3).unwrap();
    close(corner(&decoded(&third.png)), [0, 0, 255]);
    assert_eq!(third.notes, ["Gone.mov: it is not in the folders"]);
    let draft = BEHIND.replace("number = 2", "number = 7");
    assert!(bench.background(900, Some(draft), 7).is_ok());
    let missing = bench.background(900, None, 7).unwrap_err();
    assert_eq!(missing, "song 900 has no background 7");
}

#[test]
fn a_phrase_is_seen_over_a_background() {
    let (root, bench) = with_loops("over");
    let black = phrase(Track::Main, 1);
    let over = Phrase {
        behind: Behind::Number(2),
        ..phrase(Track::Main, 1)
    };
    let picture = drawn(&bench, &over, 0.2);
    close(corner(&picture), [255, 0, 128]);
    let text = drawn(&bench, &black, 0.2);
    // Where the text is, nothing of the background is seen.
    let light = |point: &&[u8; 4]| point.iter().map(|light| u32::from(*light)).sum::<u32>();
    let points = text
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(picture.rgba.as_chunks::<4>().0);
    let (alone, over_it) = points.max_by_key(|(alone, _)| light(alone)).unwrap();
    assert!(light(&alone) > 700, "{alone:?}");
    assert_eq!(alone, over_it);

    let loops = parse(&root.read("songs/900.toml")).unwrap().background;
    let from_page = Phrase {
        behind: Behind::Lights(loops[0].loops.clone()),
        ..black.clone()
    };
    let film = |phrase: &Phrase| {
        bench
            .film(phrase, None, false, bench.turn(false))
            .unwrap()
            .unwrap()
    };
    let (film, black) = (film(&from_page), film(&black));
    assert_eq!((film.count, black.count), (25, 25));
    close(corner(&picture_of(&film, 2)), [255, 0, 128]);
    close(corner(&picture_of(&film, 20)), [0, 255, 128]);
    close(corner(&picture_of(&black, 2)), [0; 3]);

    let unknown = Phrase {
        behind: Behind::Number(9),
        ..over
    };
    let refused = "song 900 has no background 9";
    assert_eq!(bench.picture(&unknown, 0.2).unwrap_err(), refused);
    assert_eq!(
        bench
            .film(&unknown, None, false, bench.turn(false))
            .unwrap_err(),
        refused
    );
}

/// Seen only while there is something deep to hear, from its second beat on, and not at all in
/// the passage.
const PLAYED: &str = r#"
number = 900
title = "Koleda"
bpm = 60
motion = []
[motions.dark]
about = "Nothing is seen."
[[motions.dark.whole]]
set = "opacity"
keys = [{ beat = 0, to = 0 }]
[[part]]
from = 100
to = 200
motion = "dark"
[[main]]
number = 1
text = "Radujme sa!"
[[main.whole]]
set = "opacity"
sound = "low"
quiet = 0
loud = 1
[[main.whole]]
set = "opacity"
keys = [{ beat = 0, to = 0 }, { beat = 1, to = 1, ease = "hold" }]
[[main]]
number = 2
text = "Haj"
"#;

#[test]
fn a_film_is_what_the_wall_would_have_shown_when_the_phrase_was_played() {
    let (root, bench) = with_loops("played");
    root.write("songs/900.toml", PLAYED);
    root.write("decks.toml", "6 = 900");
    // The song goes at 75 beats a minute instead of 60.
    let mut notes = String::from("2026-12-22T17:59:50Z 12 4 100\n");
    for tap in 0..8 {
        notes += &format!("2026-12-22T17:59:5{:.1}Z 1 69 100\n", f64::from(tap) * 0.8);
    }
    notes += "2026-12-22T18:00:01Z 14 0 100\n2026-12-22T18:00:03.4Z 14 1 100\n\
              2026-12-22T18:00:03.5Z at 900 110 75\n2026-12-22T18:00:04Z 14 0 100\n\
              2026-12-22T18:00:06Z 14 1 100";
    root.write("logs/notes.2026-12-22.txt", &notes);
    // It is quiet until 2.6 seconds, 1.6 seconds after the phrase began.
    let sound = |name: &str, samples: &[f32]| {
        let name = format!("recordings/2026-12-22T18-00-00.000000Z{name}");
        root.write(&name, "");
        crate::testing::sound(&root.0.join(name), samples);
    };
    sound(".wav", &[0.1; 48_000].repeat(8));
    sound(".motions.wav", &crate::testing::tone(2.6, 8.0));

    let library = bench.open().unwrap().1;
    let song = parse(PLAYED).unwrap();
    let places = bench.takes().list(&library, &song).phrases[0]
        .places
        .clone();
    let passages: Vec<_> = places.iter().map(|take| take.passage).collect();
    assert_eq!(passages, [false, true]);
    let its = Phrase {
        behind: Behind::Lights(parse(BEHIND).unwrap().background[0].loops.clone()),
        ..phrase(Track::Main, 1)
    };
    let hear = |place: usize| {
        let phrase = (Track::Main, &song.main[0]);
        let played = bench
            .takes()
            .hear(&library, &song, phrase, places[place].at, || true);
        played.unwrap().unwrap()
    };
    let film = |place: Option<usize>| {
        let played = place.map(hear);
        let film = bench.film(&its, played.as_ref(), false, bench.turn(false));
        film.unwrap().unwrap()
    };
    let nothing = Phrase {
        draft: Some(PLAYED.replace(
            "keys = [{ beat = 0, to = 0 }, { beat = 1, to = 1,",
            "keys = [{ beat = 0, to = 0 }, { beat = 1, to = 0,",
        )),
        ..its.clone()
    };
    let rings = Light {
        what: What::Live(Drawing::Rings),
        over: Over::Add,
        strength: 1.0,
        pulse: 0.0,
    };
    let over_rings = Phrase {
        behind: Behind::Lights(vec![rings.clone()]),
        ..nothing.clone()
    };
    let nothing = bench
        .film(&nothing, None, false, bench.turn(false))
        .unwrap()
        .unwrap();
    // How far a picture is from the background alone.
    let text =
        |film: &Film, place| difference(&picture_of(film, place), &picture_of(&nothing, place));

    // On until the next one came, 2.4 seconds.
    let first = film(Some(0));
    assert_eq!(first.count, 60);
    let seen = [10, 30, 38, 45, 55].map(|place| text(&first, place) > 1.0);
    assert_eq!(
        seen,
        [false, false, false, true, true],
        "it was quiet before"
    );
    close(corner(&picture_of(&first, 2)), [255, 0, 128]);
    close(corner(&picture_of(&first, 20)), [0, 255, 128]);
    // What is drawn live behind it follows the same sound, in the tempo of that time.
    let played = hear(0);
    let live = bench.film(&over_rings, Some(&played), false, bench.turn(false));
    let live = live.unwrap().unwrap();
    let (seconds, lights) = (times(live.count), [rings]);
    let [width, height] = live.size;
    let mixer = Mixer::new(width, height).unwrap();
    let expected = |bpm| {
        let known = crate::films::Known::default();
        let band = Band {
            bpm,
            ..band(&library, &song)
        };
        let mut cloth = Backcloth::new(&mixer, &known, hung(&lights), &seconds, band).unwrap();
        let mut sheet = Sheet::of_film(seconds.len(), live.size);
        for (i, at) in seconds.iter().enumerate() {
            let [now, _] = played.sounds(*at);
            sheet.put(i, &cloth.drawn(Some(now)).unwrap());
        }
        Film::of(&sheet, seconds.len()).unwrap()
    };
    assert!(live.jpeg == expected(75.0).jpeg);
    assert!(live.jpeg != expected(60.0).jpeg);
    // The same phrase in the passage.
    let second = film(Some(1));
    assert_eq!(second.count, 50);
    assert!([10, 30, 45].iter().all(|place| text(&second, *place) < 1.0));
    // The second beat comes sooner than in the file.
    let faster = PLAYED
        .replace("\"low\"", "\"mood\"")
        .replace("quiet = 0", "quiet = 1");
    root.write("songs/900.toml", &faster);
    let first = film(Some(0));
    assert_eq!(
        [18, 22].map(|place| text(&first, place) > 1.0),
        [false, true]
    );
    let made_up = film(None);
    assert_eq!(made_up.count, 200);
    assert_eq!(
        [22, 27].map(|place| text(&made_up, place) > 1.0),
        [false, true]
    );
}

#[test]
fn a_background_waits_for_the_folders_and_the_switch() {
    let root = Root::new("unseen");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", BEHIND);
    let bench = root.bench();
    assert_eq!(bench.background(900, None, 2).unwrap_err(), UNSEEN);

    let (_root, bench) = with_loops("ready");
    bench.get_ready().unwrap();
    let sizes: Vec<_> = bench.alone().mixers.keys().copied().collect();
    assert_eq!(sizes, [SMALL, [480, 72], [1280, 192]]);
    // The one for the row is the one that is there already.
    bench.background(900, None, 2).unwrap();
    assert_eq!(bench.alone().mixers.len(), 3);
    bench.switch(PowerState::Off);
    assert_eq!(bench.alone().mixers.len(), 0);
    assert_eq!(bench.background(900, None, 2).unwrap_err(), OFF);
}

#[test]
fn a_film_ends_when_a_newer_one_is_asked_for() {
    let root = Root::new("newer");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let third = phrase(Track::Main, 3);
    let [older, newer] = [bench.turn(false), bench.turn(false)];
    assert_eq!((older, newer), (1, 2));
    assert_eq!(bench.turn(true), newer, "who waits ends no film");
    assert_eq!(bench.film(&third, None, false, older), Ok(None));
    std::thread::scope(|scope| {
        // Eight seconds are 200 pictures.
        let film = scope.spawn(|| bench.film(&third, None, false, newer));
        while bench.cards.try_lock().is_ok() {
            assert!(!film.is_finished(), "it did not wait for the newer one");
            std::thread::yield_now();
        }
        bench.turn(false);
        assert_eq!(film.join().unwrap(), Ok(None));
    });
    // The card is still there for the next one.
    let first = phrase(Track::Second, 1);
    assert!(bench.row(&first, 0.0, None, 2).is_ok());
}

#[test]
fn a_film_that_cannot_be_drawn_is_told() {
    let root = Root::new("nofilm");
    root.write("config.toml", WALL);
    root.write("songs/900.toml", SHORT);
    let bench = root.bench();
    let refused = |phrase: &Phrase| {
        bench
            .film(phrase, None, false, bench.turn(false))
            .unwrap_err()
    };
    let missing = refused(&phrase(Track::Main, 4));
    assert_eq!(missing, "song 900 has no main phrase 4");
    let draft = Phrase {
        draft: Some(SHORT.replace("motion = []", "motion = \"nowhere\"")),
        ..phrase(Track::Main, 1)
    };
    assert!(refused(&draft).contains("nowhere"));
}

#[test]
fn a_film_has_a_picture_for_every_twenty_fifth_of_a_second() {
    let counts = [0.001, 0.04, 0.05, 1.0, 1.01, 9.99, 10.0, 10.5, 3600.0].map(pictures_in);
    assert_eq!(counts, [1, 1, 2, 25, 26, 250, 250, 250, 250]);
}

#[test]
fn a_picture_too_large_for_a_jpeg_is_told() {
    let picture = |width: u32, height: u32| Still {
        width,
        height,
        rgba: vec![0; width as usize * height as usize * 4],
    };
    assert!(jpeg(&picture(65_535, 1)).is_ok());
    let error = "65536 x 1 is too large";
    assert_eq!(jpeg(&picture(65_536, 1)).unwrap_err(), error);
    assert!(jpeg(&picture(1, 65_536)).is_err());
}

#[test]
fn a_phrase_alone_is_the_song_without_the_others() {
    let song = Song::from_toml(DAWN).unwrap();
    let texts = |song: &Song| {
        let texts = |phrases: &[ws_model::Phrase]| {
            let texts = phrases.iter().map(|phrase| phrase.text.clone());
            texts.collect::<Vec<_>>()
        };
        (texts(&song.main), texts(&song.second))
    };
    let main = alone(song.clone(), Track::Main, 0);
    assert_eq!(
        texts(&main),
        (vec!["Narodil sa Kristus Pán".into()], vec![])
    );
    let main = alone(song.clone(), Track::Main, 1);
    assert_eq!(texts(&main), (vec!["Radujme sa!".into()], vec![]));
    let second = alone(song.clone(), Track::Second, 0);
    assert_eq!(texts(&second), (vec![], vec!["Veseľme sa!".into()]));
    assert_eq!((second.bpm, &second.motion), (song.bpm, &song.motion));
}

#[test]
fn a_song_is_rewritten_from_what_is_there_now() {
    let root = Root::new("rewrite");
    root.write("songs/900.toml", DAWN);
    let bench = root.bench();
    let mut seen = String::new();
    let written = bench.rewrite(|library| {
        seen = bench.read_of(library, 900, 0)?;
        Ok::<_, String>(seen.replace("beats = 4", "beats = 5"))
    });
    let written = written.unwrap();
    assert_eq!(seen, DAWN);
    assert_eq!(root.read(&written.kept.unwrap()), DAWN);
    assert!(root.read("songs/900.toml").contains("beats = 5"));
    let refused = bench.rewrite(|_| Err::<String, _>("no".to_string()));
    assert_eq!(refused, Err("no".into()));
    let broken = bench.rewrite(|_| Ok::<_, String>("number = ".into()));
    assert!(broken.unwrap_err().contains("cannot be read"));
    assert_eq!(root.songs().len(), 2);
}
