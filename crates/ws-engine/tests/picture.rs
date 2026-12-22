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

fn theme(colour: &str, glow: &str) -> Theme {
    Theme::from_toml(&format!(
        "name = \"t\"\n[style]\nfont = \"Anton\"\nweight = 400\nsize = 1\ncapitals = true\n\
         colour = \"{colour}\"\nglow = \"{glow}\""
    ))
    .unwrap()
}

fn content(theme: &Theme, phrases: &str) -> Content {
    let song = format!("number = 900\ntitle = \"x\"\nbpm = 120\n{phrases}");
    Content::prepare(Song::from_toml(&song).unwrap(), theme, &Fonts::built_in()).unwrap()
}

fn on(phrase: usize, seconds: f64) -> Stage {
    [Some(Playing { phrase, seconds }), None]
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
        panic!("no glyphs");
    };
    let (x, y) = (last.centre[0] + 960.0, 540.0 - last.centre[1]);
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
    let (first, falling, landed) = (at(0.3), at(0.45), at(0.5));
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
    // The letters stay as they were, and the light ends before the edge of the picture.
    let [left, top, right, bottom] = opaque_box(&quiet).unwrap();
    let middle = (left + 12, (top + bottom) / 2);
    assert_eq!(loud.pixel(middle.0, middle.1), [255; 4]);
    assert_eq!(quiet.pixel(middle.0, middle.1), [255; 4]);
    assert_eq!(loud.pixel(left - 80, top), [0; 4]);
    assert_eq!(loud.pixel(right + 80, bottom), [0; 4]);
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
