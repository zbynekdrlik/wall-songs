//! What is really in a rendered picture. The tests need a graphics card or a software one
//! (lavapipe on Linux, WARP on Windows).

use std::sync::{Mutex, MutexGuard, PoisonError};
use ws_engine::{Content, Fonts, GpuError, RING, Renderer, Scene, Still};
use ws_model::{Playing, Song, Sound, Stage, Theme};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;

/// One picture at a time: a software card uses every core.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A theme without a shadow, so that everything in a picture is a letter or its light.
fn theme(colour: &str, glow: &str) -> Theme {
    Theme::from_toml(&format!(
        "name = \"t\"\n[style]\nfont = \"Anton\"\nweight = 400\nsize = 1\ncapitals = true\n\
         colour = \"{colour}\"\nglow = \"{glow}\"\nshadow = 0"
    ))
    .unwrap()
}

fn content(theme: &Theme, phrases: &str) -> Content {
    let song = format!("number = 900\ntitle = \"x\"\nbpm = 120\n{phrases}");
    Content::prepare(Song::from_toml(&song).unwrap(), theme, &Fonts::built_in()).unwrap()
}

fn on(phrase: usize, seconds: f64) -> Stage {
    [Some(Playing::new(phrase, seconds)), None]
}

fn render(content: &Content, stage: &Stage, sound: &Sound) -> Still {
    let mut renderer = Renderer::new(content, WIDTH, HEIGHT).unwrap();
    renderer.still(&content.scene(stage, sound)).unwrap()
}

/// Left, top, right and bottom end of the pixels that are at least half opaque.
fn opaque_box(still: &Still) -> Option<[u32; 4]> {
    let mut found: Option<[u32; 4]> = None;
    for y in 0..still.height {
        for x in 0..still.width {
            if still.pixel(x, y)[3] >= 128 {
                let [l, t, r, b] = found.unwrap_or([x, y, x, y]);
                found = Some([l.min(x), t.min(y), r.max(x), b.max(y)]);
            }
        }
    }
    found
}

fn share(still: &Still, wanted: impl Fn([u8; 4]) -> bool) -> f64 {
    let (pixels, _) = still.rgba.as_chunks::<4>();
    let hits = pixels.iter().filter(|pixel| wanted(**pixel)).count();
    hits as f64 / pixels.len() as f64
}

fn sum_of_alpha(still: &Still) -> f64 {
    still
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f64::from(p[3]))
        .sum()
}

#[test]
fn the_text_is_there_in_its_colour_and_everything_else_is_transparent() {
    let _turn = turn();
    let content = content(
        &theme("#20c040", "#ff0000"),
        "[[main]]\nnumber = 1\ntext = \"HIH\"",
    );
    let still = render(&content, &on(0, 0.0), &Sound::SILENCE);
    let [left, top, right, bottom] = opaque_box(&still).expect("there is text");

    // Size 1 is a capital 230 units high, in the middle of the picture.
    assert!((226..=236).contains(&(bottom - top + 1)), "{top} {bottom}");
    assert!((left + right).abs_diff(WIDTH) <= 12, "{left} {right}");
    assert!((top + bottom).abs_diff(HEIGHT) <= 6, "{top} {bottom}");

    // Around the text there is nothing at all, not even a colour.
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let outside = x + 2 < left || x > right + 2 || y + 2 < top || y > bottom + 2;
            if outside {
                assert_eq!(still.pixel(x, y), [0; 4], "at {x} {y}");
            }
        }
    }
    // Inside the letters the colour of the style, exactly, and full.
    let full = share(&still, |p| p[3] == 255);
    let coloured = share(&still, |p| p[3] == 255 && p[..3] == [0x20, 0xc0, 0x40]);
    assert_eq!(full, coloured);
    let text = f64::from((right - left) * (bottom - top)) / f64::from(WIDTH * HEIGHT);
    assert!((0.4..0.9).contains(&(full / text)), "{full} of {text}");

    // The letters themselves, not only a block: H, I, H along the middle are five strokes with a
    // bar in each H, and a quarter above it five strokes.
    let strokes = |y: u32| {
        let opaque: Vec<bool> = (0..WIDTH).map(|x| still.pixel(x, y)[3] >= 128).collect();
        opaque.windows(2).filter(|pair| !pair[0] && pair[1]).count()
    };
    assert_eq!(strokes(top + (bottom - top) / 6), 5);
    let bars = (top..bottom).filter(|y| strokes(*y) == 3).count();
    assert!((20..80).contains(&bars), "{bars} rows cross the bars");
}

#[test]
fn a_long_text_and_a_song_without_a_text_are_drawn_too() {
    let _turn = turn();
    let theme = theme("#ffffff", "#ffffff");
    let long = content(
        &theme,
        &format!("[[main]]\nnumber = 1\ntext = \"{}\"", "HI ".repeat(200)),
    );
    let still = render(&long, &on(0, 0.0), &Sound::SILENCE);
    let [left, _, right, _] = opaque_box(&still).unwrap();
    assert!(right - left > 1500 && share(&still, |p| p[3] > 128) > 0.02);
    // The last letters as well as the first ones.
    let [.., last] = &long.scene(&on(0, 0.0), &Sound::SILENCE).glyphs[..] else {
        panic!("no letters");
    };
    let [left, bottom, right, top] = last.area;
    let (x, y) = (960.0 + (left + right) / 2.0, 540.0 - (bottom + top) / 2.0);
    assert!(
        still.pixel(x as u32, y as u32)[3] > 128,
        "the last I at {x} {y}"
    );

    let none = render(&content(&theme, ""), &[None, None], &Sound::SILENCE);
    assert!(none.rgba.iter().all(|byte| *byte == 0));
}

#[test]
fn an_empty_stage_is_a_fully_transparent_picture() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"A\"",
    );
    let still = render(&content, &[None, None], &Sound::SILENCE);
    assert_eq!(still.rgba.len(), (WIDTH * HEIGHT * 4) as usize);
    assert!(still.rgba.iter().all(|byte| *byte == 0));
}

#[test]
fn black_covers_the_whole_wall_and_only_while_it_is_asked_for() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"A\"",
    );
    let mut renderer = Renderer::new(&content, 320, 180).unwrap();
    let mut each = |scene: &Scene, colour: [u8; 4]| {
        let still = renderer.still(scene).unwrap();
        share(&still, |pixel| pixel == colour) == 1.0
    };
    assert!(each(&Scene::black(), [0, 0, 0, 255]));
    assert!(each(&Scene::default(), [0, 0, 0, 0]));
}

#[test]
fn a_fade_is_in_the_alpha_and_leaves_the_colour_alone() {
    let _turn = turn();
    let content = content(
        &theme("#e08020", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"HIH\"\n[[main.whole]]\nset = \"opacity\"\n\
         keys = [{ beat = 0, to = 0 }, { beat = 2, to = 1 }]",
    );
    let half = render(&content, &on(0, 0.5), &Sound::SILENCE);
    let brightest = half
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .max_by_key(|p| p[3])
        .unwrap();
    assert!((126..=129).contains(&brightest[3]), "{brightest:?}");
    for (channel, wanted) in [0xe0u8, 0x80, 0x20].into_iter().enumerate() {
        assert!(brightest[channel].abs_diff(wanted) <= 1, "{brightest:?}");
    }
    let start = render(&content, &on(0, 0.0), &Sound::SILENCE);
    assert!(start.rgba.iter().all(|byte| *byte == 0));
}

#[test]
fn a_phrase_at_half_strength_has_half_the_alpha_and_the_same_colour() {
    let _turn = turn();
    let theme = theme("#e08020", "#40ff20");
    let at = |lane: &str, strength| {
        let song = format!("[[main]]\nnumber = 1\ntext = \"HI\"\n{lane}");
        let content = content(&theme, &song);
        let playing = Playing {
            strength,
            ..Playing::new(0, 1.0)
        };
        render(&content, &[Some(playing), None], &Sound::SILENCE)
    };
    let (full, half) = (at("", 1.0), at("", 0.5));
    let [left, top, _, bottom] = opaque_box(&full).unwrap();
    let row = (top + bottom) / 2;
    assert_eq!(full.pixel(left + 12, row), [0xe0, 0x80, 0x20, 255]);
    let [r, g, b, alpha] = half.pixel(left + 12, row);
    assert!(alpha.abs_diff(128) <= 1, "{alpha}");
    for (channel, wanted) in [(r, 0xe0), (g, 0x80), (b, 0x20)] {
        assert!(channel.abs_diff(wanted) <= 1, "{r} {g} {b}");
    }
    // The light around it is weaker too. Where it is dense it loses less.
    let glow = constant("whole", "glow", 1.0);
    let light = |strength| at(&glow, strength).pixel(left - 15, row);
    let (a, b) = (light(1.0), light(0.5));
    assert!(
        a[3] > 60 && (40..75).contains(&(u32::from(b[3]) * 100 / u32::from(a[3]))),
        "{a:?} {b:?}"
    );
    for channel in 0..3 {
        assert!(a[channel].abs_diff(b[channel]) <= 3, "{a:?} {b:?}");
    }
    assert!(at(&glow, 0.0).rgba.iter().all(|byte| *byte == 0));
}

#[test]
fn a_word_lands_on_its_beat() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"HI HI\"\n[[main.words]]\nset = \"opacity\"\n\
         each = { beat = 1 }\nkeys = [{ beat = -0.25, to = 0 }, { beat = 0, to = 1 }]\n\
         [[main.words]]\nset = \"scale\"\neach = { beat = 1 }\n\
         keys = [{ beat = -0.25, to = 1.5 }, { beat = 0, to = 1, ease = \"in\" }]",
    );
    // 120 beats a minute: the second word starts to fall at 0.375 s and is down at 0.5 s.
    let at = |seconds| render(&content, &on(0, seconds), &Sound::SILENCE);
    // One picture after it hit the wall, because the shutter was still open while it fell.
    let (first, falling, landed) = (at(0.3), at(0.45), at(0.52));
    let middle = WIDTH / 2;
    assert!(
        opaque_box(&first).unwrap()[2] < middle,
        "only the first word"
    );
    let [_, top, right, bottom] = opaque_box(&landed).unwrap();
    assert!(right > middle && bottom - top < 240);
    let right_half = |still: &Still| {
        let rows = (0..HEIGHT).filter(|y| (middle + 20..WIDTH).any(|x| still.pixel(x, *y)[3] > 20));
        rows.count()
    };
    assert!(
        right_half(&falling) > right_half(&landed) + 20,
        "it is larger while it falls"
    );
    assert_eq!(at(3.0), landed, "then nothing moves");
}

#[test]
fn a_loud_sound_lights_the_room_around_the_letters() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ff4000"),
        "[[main]]\nnumber = 1\ntext = \"HI\"\n[[main.whole]]\nset = \"glow\"\n\
         sound = \"low\"\nquiet = 0\nloud = 1",
    );
    let quiet = render(&content, &on(0, 0.0), &Sound::SILENCE);
    let sound = Sound {
        low: 1.0,
        ..Sound::SILENCE
    };
    let loud = render(&content, &on(0, 0.0), &sound);
    let light = |p: [u8; 4]| (1..255).contains(&p[3]) && p[0] == 255 && p[1] < 200 && p[2] < 120;
    assert!(share(&quiet, light) < 0.001);
    assert!(share(&loud, light) > 0.02, "{}", share(&loud, light));
    // The letters stay as they were.
    let [left, top, right, bottom] = opaque_box(&quiet).unwrap();
    let middle = (left + 12, (top + bottom) / 2);
    assert_eq!(loud.pixel(middle.0, middle.1), [255; 4]);
    assert_eq!(quiet.pixel(middle.0, middle.1), [255; 4]);
    // The light gets weaker and weaker without an end one could see.
    let away = |far| loud.pixel(left - far, middle.1)[3];
    let row = [5, 20, 60, 120, 200, 300].map(away);
    assert!(row.windows(2).all(|pair| pair[0] > pair[1]), "{row:?}");
    assert!(row[0] > 120 && (2..60).contains(&row[3]), "{row:?}");
    let steps = (1..600).map(|far| away(far).abs_diff(away(far + 1)));
    assert!(steps.max().unwrap() < 16);
    // It is the same on both sides.
    let other = loud.pixel(right + 60, middle.1)[3];
    assert!(other.abs_diff(row[2]) <= 3, "{other} {row:?}");
}

/// A white text a second after it came, with these lanes or this lock.
fn with_lane(text: &str, lane: &str) -> Still {
    let content = content(
        &theme("#ffffff", "#ff4000"),
        &format!("[[main]]\nnumber = 1\ntext = \"{text}\"\n{lane}"),
    );
    render(&content, &on(0, 1.0), &Sound::SILENCE)
}

fn constant(level: &str, property: &str, to: f32) -> String {
    format!("[[main.{level}]]\nset = \"{property}\"\nkeys = [{{ second = 0, to = {to} }}]\n")
}

fn close(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}

#[test]
fn an_outline_is_a_line_around_an_empty_letter() {
    let _turn = turn();
    let full = with_lane("I", "");
    let lanes = constant("whole", "fill", 0.0) + &constant("whole", "outline", 1.0);
    let line = with_lane("I", &lanes);
    let [left, top, right, bottom] = opaque_box(&full).unwrap();
    let [l, t, r, b] = opaque_box(&line).unwrap();
    // The line is on the edge, half of it outside.
    for (a, b) in [(left, l), (top, t), (r, right), (b, bottom)] {
        assert!((1..=6).contains(&(a - b)), "{a} {b}");
    }
    let row = (top + bottom) / 2;
    assert_eq!(line.pixel((left + right) / 2, row), [0; 4], "empty inside");
    let on_line = (l..=r).filter(|x| line.pixel(*x, row)[3] >= 128).count();
    assert!((8..=18).contains(&on_line), "two lines: {on_line}");
}

#[test]
fn a_shadow_is_dark_and_beside_the_letter() {
    let _turn = turn();
    let shadow = "lock = { shadow = 1, shadow_colour = \"#400000\" }\n";
    let still = with_lane("I", shadow);
    let letter = opaque_box(&with_lane("I", "")).unwrap();
    let [left, top, right, bottom] = letter;
    let row = (top + bottom) / 2;
    let [beside, before] = [still.pixel(right + 4, row), still.pixel(left - 4, row)];
    assert!(
        beside[3] > 60 && beside[3] > before[3] + 40,
        "{beside:?} {before:?}"
    );
    assert!(beside[0] < 90 && beside[1] < 25, "dark red: {beside:?}");
    assert_eq!(still.pixel((left + right) / 2, row), [255; 4]);
}

#[test]
fn a_turned_text_is_seen_in_perspective() {
    let _turn = turn();
    let turned = with_lane("HIIIIH", &constant("whole", "turn", 50.0));
    let [left, _, right, _] = opaque_box(&turned).unwrap();
    let flat = opaque_box(&with_lane("HIIIIH", "")).unwrap();
    assert!(right - left < (flat[2] - flat[0]) * 3 / 4, "narrower");
    let height = |x: u32| {
        (0..HEIGHT)
            .filter(|y| turned.pixel(x, *y)[3] >= 128)
            .count()
    };
    let (near, far) = (height(left + 12), height(right - 8));
    assert!(
        near > far + 40,
        "the right side is further away: {near} {far}"
    );
    let above = |x: u32| {
        (0..HEIGHT / 2)
            .filter(|y| turned.pixel(x, *y)[3] >= 128)
            .count()
    };
    assert!(above(left + 12).abs_diff(near / 2) <= 6, "even up and down");
}

#[test]
fn a_blur_spreads_a_letter_and_keeps_its_amount() {
    let _turn = turn();
    let sharp = with_lane("H", "");
    for (blur, edge) in [(0.04, 9.0), (0.2, 46.0)] {
        let soft = with_lane("H", &constant("whole", "blur", blur));
        let (a, b) = (sum_of_alpha(&sharp), sum_of_alpha(&soft));
        assert!((b / a - 1.0).abs() < 0.06, "{blur}: {a} {b}");
        // The width of the soft edge, on a row above the bar of the H.
        let [left, top, _, bottom] = opaque_box(&sharp).unwrap();
        let row = top + (bottom - top) / 4;
        let soft_part = (left - 100..left + 24)
            .filter(|x| (3..252).contains(&soft.pixel(*x, row)[3]))
            .count() as f32;
        assert!(soft_part > edge, "{blur}: {soft_part}");
        assert_eq!(soft.pixel(left - 100, row), [0; 4]);
    }
}

#[test]
fn a_moving_letter_leaves_a_trail_along_its_way_only() {
    let _turn = turn();
    let lane = "[[main.whole]]\nset = \"x\"\n\
                keys = [{ second = 0.5, to = -10 }, { second = 1.5, to = 10 }]\n";
    let (moving, still) = (with_lane("I", lane), with_lane("I", ""));
    let ([l, t, r, b], [left, top, right, bottom]) =
        (opaque_box(&moving).unwrap(), opaque_box(&still).unwrap());
    assert!(
        t.abs_diff(top) <= 2 && b.abs_diff(bottom) <= 2,
        "{t} {top} {b} {bottom}"
    );
    let row = (top + bottom) / 2;
    let any = |still: &Still| (0..WIDTH).filter(|x| still.pixel(*x, row)[3] > 4).count();
    // 20 capitals a second are 77 units in one picture.
    let longer = any(&moving) - any(&still);
    assert!((66..=84).contains(&longer), "{longer}");
    // It is behind the letter, which moves to the right.
    assert!(l < left && r <= right + 2, "{l} {left} {r} {right}");
    // No steps are seen in it.
    let alphas: Vec<u8> = (0..WIDTH).map(|x| moving.pixel(x, row)[3]).collect();
    let step = alphas.windows(2).map(|p| p[0].abs_diff(p[1])).max();
    assert!(step.unwrap() < 24, "{step:?}");
}

#[test]
fn a_cover_hides_one_part_exactly() {
    let _turn = turn();
    let open = opaque_box(&with_lane("HHHH", "")).unwrap();
    let middle = (open[0] + open[2]) / 2;
    let lane = |from: &str| {
        let lane = constant("whole", "reveal", 0.5);
        with_lane("HHHH", &format!("{lane}from = \"{from}\"\n"))
    };
    let from_left = opaque_box(&lane("left")).unwrap();
    assert_eq!(from_left[0], open[0]);
    assert!(
        from_left[2].abs_diff(middle) <= 60,
        "{from_left:?} {middle}"
    );
    let from_bottom = opaque_box(&lane("bottom")).unwrap();
    assert_eq!((from_bottom[0], from_bottom[3]), (open[0], open[3]));
    assert!(from_bottom[1].abs_diff(HEIGHT / 2) <= 6, "{from_bottom:?}");
    let from_middle = opaque_box(&lane("middle")).unwrap();
    let quarter = (open[2] - open[0]) / 4;
    assert!(
        from_middle[0].abs_diff(open[0] + quarter) <= 60,
        "{from_middle:?}"
    );
    assert!(
        from_middle[2].abs_diff(open[2] - quarter) <= 60,
        "{from_middle:?}"
    );
}

#[test]
fn the_light_comes_with_the_cover_and_does_not_jump_at_its_end() {
    let _turn = turn();
    let at = |reveal| {
        let lanes = constant("whole", "glow", 1.0) + &constant("whole", "reveal", reveal);
        with_lane("HI", &(lanes + "from = \"top\"\n"))
    };
    let (half, almost, open) = (at(0.5), at(0.9999), at(1.0));
    let pairs = almost.rgba.iter().zip(&open.rgba);
    assert!(pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap() < 12);
    // Half open there is light above the letters and much less below the cover.
    let [left, top, right, bottom] = opaque_box(&with_lane("HI", "")).unwrap();
    let light = |y: u32| half.pixel((left + right) / 2, y)[3];
    assert!(light(top - 15) > 100 && light(bottom + 15) < light(top - 15) / 2);
}

#[test]
fn a_split_takes_the_colours_apart() {
    let _turn = turn();
    let still = with_lane("I", &constant("whole", "split", 0.05));
    let [left, top, right, bottom] = opaque_box(&still).unwrap();
    let row = (top + bottom) / 2;
    // Red goes to one side and blue to the other, 11 pixels each; in the middle all are together.
    assert_eq!(still.pixel(left + 5, row), [255, 0, 0, 255]);
    assert_eq!(still.pixel(right - 5, row), [0, 0, 255, 255]);
    assert_eq!(still.pixel((left + right) / 2, row), [255; 4]);
}

#[test]
fn strips_cut_a_letter_into_rows() {
    let _turn = turn();
    let rows = |strips: f32| {
        let still = with_lane("I", &constant("whole", "strips", strips));
        let column: Vec<bool> = (0..HEIGHT)
            .map(|y| still.pixel(WIDTH / 2, y)[3] >= 128)
            .collect();
        let strips = column.windows(2).filter(|p| !p[0] && p[1]).count();
        (strips, column.iter().filter(|on| **on).count() as f32)
    };
    let (_, whole) = rows(0.0);
    let (count, half) = rows(0.5);
    assert!((7..=10).contains(&count), "{count}");
    assert!(close(half / whole, 0.5, 0.08), "{half} of {whole}");
    assert_eq!(rows(1.0), (0, 0.0));
}

#[test]
fn a_glitch_tears_some_slices_aside_and_keeps_the_others() {
    let _turn = turn();
    let still = with_lane("I", "");
    let torn = with_lane("I", &constant("whole", "glitch", 0.5));
    let [_, top, _, bottom] = opaque_box(&still).unwrap();
    let start = |still: &Still, y: u32| (0..WIDTH).find(|x| still.pixel(*x, y)[3] >= 128);
    let rows: Vec<i64> = (top + 2..bottom - 2)
        .map(|y| i64::from(start(&torn, y).unwrap()) - i64::from(start(&still, y).unwrap()))
        .collect();
    let aside = rows.iter().filter(|by| by.abs() > 2).count();
    assert!((20..180).contains(&aside), "{aside} of {} rows", rows.len());
    assert!(
        rows.iter().all(|by| by.abs() <= 116),
        "at most half a capital"
    );
}

#[test]
fn sparks_light_up_over_the_edge_of_a_letter() {
    let _turn = turn();
    let plain = with_lane("O", "");
    let sparkling = with_lane("O", &constant("letters", "sparkles", 1.0));
    let [left, top, right, bottom] = opaque_box(&plain).unwrap();
    let mut lit = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (a, b) = (plain.pixel(x, y), sparkling.pixel(x, y));
            if b[3] > a[3].saturating_add(20) {
                lit += 1;
                assert!(x + 60 > left && x < right + 60 && y + 60 > top && y < bottom + 60);
                assert!(b[0] > 200, "bright: {b:?}");
            }
        }
    }
    assert!((50..5000).contains(&lit), "{lit}");
}

#[test]
fn there_is_room_for_the_sparks_of_every_letter() {
    let _turn = turn();
    let content = content(
        &theme("#fff4dc", "#ff9a2e"),
        &format!(
            "[[main]]\nnumber = 1\ntext = \"Narodil sa Kristus Pán\"\n{}",
            constant("letters", "sparkles", 1.0)
        ),
    );
    let mut renderer = Renderer::new(&content, WIDTH, HEIGHT).unwrap();
    let scenes = (0..20).map(|i| content.scene(&on(0, f64::from(i) / 7.0), &Sound::SILENCE));
    let richest = scenes.max_by_key(|scene| scene.sparks.len()).unwrap();
    assert!(richest.sparks.len() > 20, "{}", richest.sparks.len());
    renderer.still(&richest).unwrap();
}

#[test]
fn the_same_moment_is_the_same_bytes_whatever_was_drawn_before() {
    let _turn = turn();
    let content = content(
        &theme("#fff4dc", "#ff9a2e"),
        "[[main]]\nnumber = 1\ntext = \"Narodil sa\"\n[[main.letters]]\nset = \"opacity\"\n\
         each = { second = 0.05 }\nkeys = [{ second = 0, to = 0 }, { second = 0.4, to = 1 }]",
    );
    let mut renderer = Renderer::new(&content, WIDTH, HEIGHT).unwrap();
    let adapter = renderer.adapter();
    assert!(
        adapter.ends_with("(Vulkan)") || adapter.ends_with("(Dx12)"),
        "{adapter}"
    );
    let scene = |seconds| content.scene(&on(0, seconds), &Sound::SILENCE);
    let first = renderer.still(&scene(0.3)).unwrap();
    let other = renderer.still(&scene(2.0)).unwrap();
    let again = renderer.still(&scene(0.3)).unwrap();
    assert!(first == again);
    assert!(sum_of_alpha(&other) > sum_of_alpha(&first) * 1.5);
}

/// How far the slanted left side of a V is from a straight line, in pixels of the output.
fn unevenness(scale: f32, width: u32, height: u32) -> f64 {
    let content = content(
        &theme("#ffffff", "#ffffff"),
        &format!(
            "[[main]]\nnumber = 1\ntext = \"V\"\n[[main.whole]]\nset = \"scale\"\n\
             keys = [{{ beat = 0, to = {scale} }}]"
        ),
    );
    let mut renderer = Renderer::new(&content, width, height).unwrap();
    let still = renderer
        .still(&content.scene(&on(0, 0.0), &Sound::SILENCE))
        .unwrap();
    let [_, top, _, bottom] = opaque_box(&still).unwrap();
    // Where the side crosses half of the alpha, between two pixels.
    let edge = |y: u32| {
        let alpha = |x: u32| f64::from(still.pixel(x, y)[3]);
        let x = (1..width).find(|x| alpha(*x) >= 127.5).unwrap();
        f64::from(x) - (alpha(x) - 127.5) / (alpha(x) - alpha(x - 1))
    };
    let (from, to) = (top + (bottom - top) / 5, bottom - (bottom - top) / 5);
    let (first, last) = (edge(from), edge(to));
    assert!(last > first + 2.0, "the side is slanted: {first} {last}");
    let off = |y: u32| {
        let straight = first + (last - first) * f64::from(y - from) / f64::from(to - from);
        (edge(y) - straight).abs()
    };
    (from..=to).map(off).fold(0.0, f64::max)
}

#[test]
fn an_edge_stays_straight_in_every_size() {
    let _turn = turn();
    let larger = unevenness(3.5, WIDTH, HEIGHT);
    let smaller = unevenness(1.0, WIDTH / 3, HEIGHT / 3);
    assert!(larger < 1.0, "larger than in the texture: {larger}");
    assert!(smaller < 0.2, "smaller than in the texture: {smaller}");
}

#[test]
fn another_song_gets_ready_while_one_is_drawn_and_takes_over_exactly() {
    let _turn = turn();
    let theme = theme("#fff4dc", "#ff9a2e");
    let phrase = |text| format!("[[main]]\nnumber = 1\ntext = \"{text}\"");
    // The second song has more letters than the first one, and other ones.
    let first = content(&theme, &phrase("Pán"));
    let second = content(&theme, &phrase("Veseľme sa, z ruže kvitne kvet nám"));
    let scene = |content: &Content| content.scene(&on(0, 0.0), &Sound::SILENCE);
    let alone = |content: &Content| render(content, &on(0, 0.0), &Sound::SILENCE);
    let (first_alone, second_alone) = (alone(&first), alone(&second));

    let mut renderer = Renderer::new(&first, WIDTH, HEIGHT).unwrap();
    let loader = renderer.loader();
    let letters = std::thread::scope(|scope| {
        let loading = scope.spawn(|| loader.load(&second).unwrap());
        loop {
            // Asked before the picture, so one is drawn in any case.
            let loaded = loading.is_finished();
            assert!(renderer.still(&scene(&first)).unwrap() == first_alone);
            if loaded {
                break loading.join().unwrap();
            }
        }
    });
    let before = renderer.change(letters);
    assert!(renderer.still(&scene(&second)).unwrap() == second_alone);
    let after = renderer.change(before);
    assert!(renderer.still(&scene(&first)).unwrap() == first_alone);

    // A picture on its way keeps the letters it was drawn with, also when nobody else does.
    renderer.change(after);
    let drawn = renderer.draw(&scene(&second)).unwrap().unwrap();
    drop(renderer.change(loader.load(&first).unwrap()));
    let picture = drawn.wait().unwrap();
    assert!(!picture.solid, "the background is seen between letters");
    let row = WIDTH as usize * 4;
    let lines = picture.rgba().chunks_exact(picture.stride());
    assert!(lines.flat_map(|line| &line[..row]).eq(&second_alone.rgba));
}

#[test]
fn a_smaller_output_is_the_same_picture_smaller() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"HI HI\"",
    );
    let scene = content.scene(&on(0, 0.0), &Sound::SILENCE);
    let [large, small] = [1u32, 3].map(|part| {
        // 640 pixels are 2560 bytes, 256 times ten; 1366 pixels would not be. Both are tried.
        let mut renderer = Renderer::new(&content, WIDTH / part, HEIGHT / part).unwrap();
        opaque_box(&renderer.still(&scene).unwrap()).unwrap()
    });
    for (large, small) in large.into_iter().zip(small) {
        assert!((large / 3).abs_diff(small) <= 2, "{large} {small}");
    }
    let mut odd = Renderer::new(&content, 1366, 768).unwrap();
    let still = odd.still(&scene).unwrap();
    assert_eq!(still.rgba.len(), 1366 * 768 * 4);
    let [left, _, right, _] = opaque_box(&still).unwrap();
    assert!(
        (left + right).abs_diff(1366) <= 12,
        "rows are not shifted: {left} {right}"
    );
}

#[test]
fn pictures_overlap_and_a_full_ring_refuses_instead_of_waiting() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"A\"\n[[main]]\nnumber = 2\ntext = \"WWWWW\"",
    );
    let mut renderer = Renderer::new(&content, WIDTH, HEIGHT).unwrap();
    let narrow = content.scene(&on(0, 0.0), &Sound::SILENCE);
    let wide = content.scene(&on(1, 0.0), &Sound::SILENCE);
    let scenes = [&narrow, &wide, &narrow, &wide];
    assert_eq!(scenes.len(), RING);
    let mut drawn: Vec<_> = scenes
        .iter()
        .map(|scene| renderer.draw(scene).unwrap().expect("a free buffer"))
        .collect();
    assert!(
        renderer.draw(&narrow).unwrap().is_none(),
        "the ring is full"
    );

    // Each picture is its own, also when they are collected on another thread and late.
    let sums: Vec<u64> = std::thread::scope(|scope| {
        let collect = || {
            drawn
                .drain(..)
                .map(|drawn| {
                    let picture = drawn.wait().unwrap();
                    assert_eq!(picture.rgba().len(), picture.stride() * HEIGHT as usize);
                    picture.rgba().iter().map(|b| u64::from(*b)).sum()
                })
                .collect()
        };
        scope.spawn(collect).join().unwrap()
    });
    assert_eq!((sums[0], sums[1]), (sums[2], sums[3]));
    assert!(sums[1] > sums[0] * 2, "{sums:?}");
    // The buffers are back.
    assert!(renderer.draw(&Scene::default()).unwrap().is_some());
}

#[test]
fn a_picture_the_card_cannot_make_is_an_error_not_a_crash() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#ffffff"),
        "[[main]]\nnumber = 1\ntext = \"A\"",
    );
    let error = Renderer::new(&content, 100_000, 1080)
        .err()
        .expect("too wide");
    assert!(matches!(error, GpuError::Failed(_)), "{error}");
}

#[test]
fn a_still_is_written_as_a_png_with_its_alpha() {
    let still = Still {
        width: 2,
        height: 1,
        rgba: vec![255, 128, 0, 255, 0, 0, 0, 0],
    };
    let mut file = Vec::new();
    still.write_png(&mut file).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(file))
        .read_info()
        .unwrap();
    let mut read = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut read).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (2, 1, png::ColorType::Rgba)
    );
    assert_eq!(read, still.rgba);
    assert_eq!(still.pixel(1, 0), [0; 4]);
}

/// The page gets a card of its own while the wall is drawn, and a changed setting closes the card
/// of the wall and opens another one. Neither the Vulkan loader 1.4.341 nor the software card of
/// Windows bears that at the same moment: the program ends with a memory fault.
#[test]
fn cards_are_opened_and_closed_while_others_draw() {
    let _turn = turn();
    let content = content(
        &theme("#ffffff", "#000000"),
        "[[main]]\nnumber = 1\ntext = \"Haj\"",
    );
    let scene = content.scene(&on(0, 1.0), &Sound::default());
    let again = |pictures| {
        for _ in 0..15 {
            let mut card = Renderer::new(&content, WIDTH / 4, HEIGHT / 4).unwrap();
            let first = card.still(&scene).unwrap();
            for _ in 1..pictures {
                assert!(card.still(&scene).unwrap() == first);
            }
        }
    };
    std::thread::scope(|scope| {
        for pictures in [1, 1, 20] {
            scope.spawn(move || again(pictures));
        }
    });
}
