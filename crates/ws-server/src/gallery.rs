//! What a person chooses a loop by: a small picture, how fast it is, and its colour.

use crate::films::CANVAS;
use film_source::{Film, Picture, Small};
use jpeg_encoder::ColorType;
use std::path::Path;
use ws_api::prepare::{Pace, Shade};

/// Points of a small picture.
const SIZE: [u32; 2] = [320, 180];
const QUALITY: u8 = 78;

/// What somebody has seen of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub jpeg: Vec<u8>,
    pub shade: Shade,
}

/// Looks at a picture from the first half of a loop: many of them begin in the dark.
pub fn look(path: &Path) -> Result<Seen, String> {
    let mut film = Film::open(path, CANVAS)?;
    let facts = film.facts();
    let mut picture = Picture::default();
    film.read(facts.count as u64 / 3, &mut picture)?;
    let small = picture.small(facts, SIZE);
    let mut jpeg = Vec::new();
    let [width, height] = SIZE.map(|side| side as u16);
    jpeg_encoder::Encoder::new(&mut jpeg, QUALITY)
        .encode(&small.rgb, width, height, ColorType::Rgb)
        .map_err(|e| e.to_string())?;
    let shade = shade(&small);
    Ok(Seen { jpeg, shade })
}

/// Those who sell loops write into the name how fast it is: `Gradient Clouds 13 - Medium - HD`.
/// The last such word counts, the ones before it may be the name of a series.
pub fn pace(name: &str) -> Option<Pace> {
    let words = name.rsplit(|c: char| !c.is_alphanumeric());
    words.map(str::to_lowercase).find_map(|word| match &*word {
        "subtle" => Some(Pace::Subtle),
        "slow" => Some(Pace::Slow),
        "medium" => Some(Pace::Medium),
        "fast" => Some(Pace::Fast),
        "hyper" => Some(Pace::Hyper),
        _ => None,
    })
}

/// So much of the light has a colour, or the picture is grey.
const COLOURED: f32 = 0.18;
/// So much of the colour is one, or there are many.
const MAIN: f32 = 0.55;

/// The colour of most of the light. A dark point counts little, as for an eye.
pub fn shade(small: &Small) -> Shade {
    let all = [
        Shade::Red,
        Shade::Gold,
        Shade::Green,
        Shade::Blue,
        Shade::Violet,
        Shade::Pink,
    ];
    let mut sums = [0.0_f32; 6];
    let mut light = 0.0;
    for point in small.rgb.as_chunks::<3>().0 {
        let [red, green, blue] = point.map(f32::from);
        let (most, least) = (red.max(green).max(blue), red.min(green).min(blue));
        light += most;
        let chroma = most - least;
        if chroma == 0.0 {
            continue;
        }
        sums[place(hue(red, green, blue, most, chroma))] += chroma;
    }
    let colour: f32 = sums.iter().sum();
    if colour <= light * COLOURED {
        return Shade::None;
    }
    let (place, most) = sums
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .expect("there are six");
    if *most < colour * MAIN {
        return Shade::Many;
    }
    all[place]
}

/// On the circle of colours, in degrees from red over green and blue.
fn hue(red: f32, green: f32, blue: f32, most: f32, chroma: f32) -> f32 {
    let sixth = if most == red {
        (green - blue) / chroma
    } else if most == green {
        (blue - red) / chroma + 2.0
    } else {
        (red - green) / chroma + 4.0
    };
    (sixth * 60.0).rem_euclid(360.0)
}

/// Red, gold, green, blue, violet, pink. Red is on both sides of the start.
fn place(hue: f32) -> usize {
    match hue {
        14.0..68.0 => 1,
        68.0..165.0 => 2,
        165.0..252.0 => 3,
        252.0..292.0 => 4,
        292.0..345.0 => 5,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, film};

    #[test]
    fn the_pace_stands_in_the_name() {
        for (name, expected) in [
            (
                "Gradient Clouds 13 - Medium - HD 1080.mov",
                Some(Pace::Medium),
            ),
            (
                "Gentle Glows White - Subtle - HD 1080.mov",
                Some(Pace::Subtle),
            ),
            (
                "Neon Spin 16 - Hyper - 4K.mp4_Custom.mov",
                Some(Pace::Hyper),
            ),
            ("Fast Lane 02 - SLOW - 4K.mov", Some(Pace::Slow)),
            ("Dot Blast 20 - Fast - 4K.mov", Some(Pace::Fast)),
            ("Breakfast 04.mov", None),
            ("011.mov", None),
        ] {
            assert_eq!(pace(name), expected, "{name}");
        }
    }

    fn of(points: &[[u8; 3]]) -> Shade {
        shade(&Small {
            size: [points.len() as u32, 1],
            rgb: points.concat(),
        })
    }

    #[test]
    fn the_colour_is_that_of_most_of_the_light() {
        for (point, expected) in [
            ([200, 10, 10], Shade::Red),
            ([200, 10, 30], Shade::Red),
            ([250, 160, 20], Shade::Gold),
            ([240, 240, 10], Shade::Gold),
            ([30, 200, 60], Shade::Green),
            ([150, 200, 0], Shade::Green),
            ([140, 200, 0], Shade::Green),
            ([20, 200, 220], Shade::Blue),
            ([10, 20, 200], Shade::Blue),
            ([120, 20, 220], Shade::Violet),
            ([230, 30, 180], Shade::Pink),
            ([200, 10, 60], Shade::Pink),
            ([200, 200, 200], Shade::None),
            ([210, 200, 190], Shade::None),
            ([0, 0, 0], Shade::None),
        ] {
            assert_eq!(of(&[point]), expected, "{point:?}");
        }
        // The dark red has less light than the blue, though there is more of it.
        let (red, blue) = ([40, 0, 0], [0, 0, 250]);
        assert_eq!(of(&[red, red, blue]), Shade::Blue);
        assert_eq!(of(&[[250, 0, 0], [0, 250, 0], blue]), Shade::Many);
        // Exactly so much of the colour as one of them needs.
        assert_eq!(of(&[[11, 0, 0], [0, 0, 9]]), Shade::Red);
        // White light and a little of a colour.
        assert_eq!(of(&[[250; 3], [250; 3], [250; 3], [90, 0, 0]]), Shade::None);
    }

    #[test]
    fn a_loop_is_seen_as_a_small_picture_with_its_colour() {
        let folder = Folder::new("gallery");
        let path = folder.0.join("blue.mov");
        // It begins in the dark.
        film(&path, [64, 32], &[0, 0, 0x001f, 0xf800, 0xf800, 0xf800]);
        let seen = look(&path).unwrap();
        assert_eq!(seen.shade, Shade::Blue);
        let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(&seen.jpeg));
        let points = decoder.decode().unwrap();
        assert_eq!(decoder.dimensions(), Some((320, 180)));
        let [red, green, blue] = *points.first_chunk().unwrap();
        assert!(red < 8 && green < 8 && blue > 245, "{red} {green} {blue}");
        let nothing = folder.write("nothing.mov", "nothing");
        assert!(look(&nothing).is_err());
    }
}
