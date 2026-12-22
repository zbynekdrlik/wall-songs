//! A song with its style made ready for drawing, and the picture at a moment.

use crate::atlas::{Atlas, AtlasFull};
use crate::fonts::{Face, Fonts};
use crate::layout::{Area, Laid, lay, shape};
use bytemuck::{Pod, Zeroable};
use ws_model::{Colour, Look, Moment, Phrase, Song, Sound, Stage, Style, Theme, Track};

/// The room of the main text and of the second text under it.
const AREAS: [Area; 2] = [
    Area {
        centre: [0.0, 0.0],
        size: [1612.0, 670.0],
        capital: 230.0,
    },
    Area {
        centre: [0.0, -430.0],
        size: [1612.0, 130.0],
        capital: 80.0,
    },
];

/// One glyph of a picture: everything the graphics card needs to draw it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Glyph {
    /// Middle and half size in canvas units.
    pub centre: [f32; 2],
    pub half: [f32; 2],
    /// Left, top, right, bottom in the atlas.
    pub uv: [f32; 4],
    /// Linear colour and opacity.
    pub colour: [f32; 4],
    /// Linear colour and strength of the light around it.
    pub glow: [f32; 4],
}

/// A picture before it is drawn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub glyphs: Vec<Glyph>,
}

/// A song in the style of an event, measured and placed. It does not change; another song or
/// another style is another `Content`.
pub struct Content {
    song: Song,
    tracks: [Vec<Prepared>; 2],
    atlas: Atlas,
    notes: Vec<String>,
}

struct Prepared {
    laid: Laid,
    colour: [f32; 3],
    glow: [f32; 3],
}

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error("song {song}: {source}")]
    Atlas { song: u16, source: AtlasFull },
}

/// The faces the phrases use, each once.
struct Faces<'a> {
    fonts: &'a Fonts,
    names: Vec<(String, f32)>,
    faces: Vec<Face>,
    notes: Vec<String>,
}

impl Faces<'_> {
    fn index_of(&mut self, style: &Style) -> usize {
        let name = (style.font.clone(), style.weight);
        if let Some(index) = self.names.iter().position(|n| *n == name) {
            return index;
        }
        let face = self.fonts.find(&style.font, style.weight);
        self.faces.push(face.unwrap_or_else(|| {
            self.notes.push(format!(
                "font {:?} is not installed, {} is used",
                style.font,
                self.fonts.fallback_family()
            ));
            self.fonts.fallback()
        }));
        self.names.push(name);
        self.names.len() - 1
    }
}

impl Content {
    /// Resolves the styles, measures the letters and places every phrase.
    pub fn prepare(song: Song, theme: &Theme, fonts: &Fonts) -> Result<Content, PrepareError> {
        let mut faces = Faces {
            fonts,
            names: Vec::new(),
            faces: Vec::new(),
            notes: Vec::new(),
        };
        let shaped = Track::ALL.map(|track| {
            song.track(track)
                .iter()
                .map(|phrase| {
                    let style = Style::resolve(&theme.style, &song.style, &phrase.lock);
                    let index = faces.index_of(&style);
                    let face = &faces.faces[index];
                    let missing = face.missing(&phrase.text);
                    if !missing.is_empty() {
                        faces.notes.push(format!(
                            "{} track, phrase {}: font {:?} cannot write {}",
                            track.name(),
                            phrase.number,
                            style.font,
                            missing
                                .iter()
                                .map(char::to_string)
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                    let words = shape(face, &written(phrase, style.capitals));
                    (style, index, words)
                })
                .collect::<Vec<_>>()
        });
        let Faces {
            faces, mut notes, ..
        } = faces;
        notes.dedup();

        let keys = shaped.iter().flatten().flat_map(|(_, face, lines)| {
            let glyphs = lines.iter().flatten().flat_map(|word| &word.glyphs);
            glyphs.map(|glyph| (*face, glyph.glyph))
        });
        let atlas = Atlas::new(&faces, keys.collect()).map_err(|source| PrepareError::Atlas {
            song: song.number,
            source,
        })?;
        let tracks = [0, 1].map(|track: usize| {
            shaped[track]
                .iter()
                .map(|(style, face, lines)| Prepared {
                    laid: lay(
                        lines,
                        &faces[*face],
                        *face,
                        &atlas,
                        &AREAS[track],
                        style.size,
                    ),
                    colour: linear(style.colour),
                    glow: linear(style.glow),
                })
                .collect()
        });
        Ok(Content {
            song,
            tracks,
            atlas,
            notes,
        })
    }

    pub fn song(&self) -> &Song {
        &self.song
    }

    /// What had to be done differently than the song and the theme ask.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub(crate) fn atlas(&self) -> &Atlas {
        &self.atlas
    }

    /// The most glyphs a picture of this song can have: the longest phrase of each track.
    pub(crate) fn most_glyphs(&self) -> usize {
        let longest = |track: &Vec<Prepared>| track.iter().map(|p| p.laid.glyphs.len()).max();
        self.tracks.iter().filter_map(longest).sum()
    }

    /// The picture with these phrases on and this sound. The same input gives the same picture.
    pub fn scene(&self, stage: &Stage, sound: &Sound) -> Scene {
        let mut scene = Scene::default();
        for (track, playing) in stage.iter().enumerate() {
            let Some(playing) = playing else { continue };
            let phrases = self.song.track(Track::ALL[track]);
            let prepared = self.tracks[track].get(playing.phrase);
            if let (Some(phrase), Some(prepared)) = (phrases.get(playing.phrase), prepared) {
                let moment = Moment {
                    seconds: playing.seconds,
                    bpm: self.song.bpm,
                    sound: *sound,
                };
                draw(&mut scene, phrase, prepared, &moment);
            }
        }
        scene
    }
}

/// The text by lines and words as it is written on the wall.
fn written(phrase: &Phrase, capitals: bool) -> Vec<Vec<String>> {
    let word = |word: &str| {
        if capitals {
            word.to_uppercase()
        } else {
            word.to_string()
        }
    };
    phrase
        .lines()
        .map(|line| line.into_iter().map(word).collect())
        .collect()
}

fn draw(scene: &mut Scene, phrase: &Phrase, prepared: &Prepared, moment: &Moment) {
    let laid = &prepared.laid;
    let whole = Look::of(&phrase.whole, 0, moment);
    let words: Vec<Look> = (0..laid.words.len())
        .map(|i| Look::of(&phrase.words, i, moment))
        .collect();
    let letters: Vec<Look> = (0..laid.letters.len())
        .map(|i| Look::of(&phrase.letters, i, moment))
        .collect();
    for glyph in &laid.glyphs {
        let place = &laid.letters[glyph.letter];
        let (word, letter) = (words[place.word], letters[glyph.letter]);
        let opacity = whole.opacity * word.opacity * letter.opacity;
        let scale = whole.scale * word.scale * letter.scale;
        if opacity <= 0.0 || scale <= 0.0 {
            continue;
        }
        // Each level grows around its own middle and carries the levels inside it along.
        let centre = [0, 1].map(|axis: usize| {
            let word_centre = laid.words[place.word][axis];
            let in_letter = (glyph.centre[axis] - place.centre[axis]) * letter.scale;
            let in_word = (place.centre[axis] - word_centre + in_letter) * word.scale;
            let in_phrase = (word_centre - laid.centre[axis] + in_word) * whole.scale;
            laid.centre[axis] + in_phrase
        });
        let [r, g, b] = prepared.colour;
        let [glow_r, glow_g, glow_b] = prepared.glow;
        scene.glyphs.push(Glyph {
            centre,
            half: glyph.half.map(|half| half * scale),
            uv: glyph.uv,
            colour: [r, g, b, opacity],
            glow: [
                glow_r,
                glow_g,
                glow_b,
                (whole.glow + word.glow + letter.glow) * opacity,
            ],
        });
    }
}

/// Light has to be added in linear values; a colour is written in sRGB.
fn linear(colour: Colour) -> [f32; 3] {
    [colour.r, colour.g, colour.b].map(|channel| {
        let c = f32::from(channel) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_model::Playing;

    fn theme(font: &str) -> Theme {
        Theme::from_toml(&format!(
            "name = \"t\"\n[style]\nfont = \"{font}\"\nweight = 400\nsize = 1\ncapitals = true\n\
             colour = \"#ffffff\"\nglow = \"#ff0000\""
        ))
        .unwrap()
    }

    fn content(song: &str) -> Content {
        let song = format!("number = 900\ntitle = \"x\"\nbpm = 60\n{song}");
        let song = Song::from_toml(&song).unwrap();
        Content::prepare(song, &theme("Anton"), &Fonts::built_in()).unwrap()
    }

    fn main_at(phrase: usize, seconds: f64) -> Stage {
        [Some(Playing { phrase, seconds }), None]
    }

    const STILL: &str = "[[main]]\nnumber = 1\ntext = \"sa Pán\"\n";

    #[test]
    fn nothing_on_the_stage_is_an_empty_picture() {
        let content = content(STILL);
        assert_eq!(
            content.scene(&[None, None], &Sound::SILENCE),
            Scene::default()
        );
        let beyond = content.scene(&main_at(9, 0.0), &Sound::SILENCE);
        assert_eq!(beyond, Scene::default(), "a phrase that does not exist");
    }

    #[test]
    fn the_same_moment_is_the_same_picture() {
        let song = format!(
            "{STILL}[[main.letters]]\nset = \"scale\"\neach = {{ second = 0.1 }}\n\
             keys = [{{ second = 0, to = 2 }}, {{ second = 1, to = 1 }}]"
        );
        let (a, b) = (content(&song), content(&song));
        let at = |c: &Content, s: f64| c.scene(&main_at(0, s), &Sound::SILENCE);
        assert_eq!(at(&a, 0.7), at(&b, 0.7));
        at(&a, 5.0);
        assert_eq!(
            at(&a, 0.7),
            at(&b, 0.7),
            "what was drawn before does not matter"
        );
        assert_ne!(at(&a, 0.7), at(&a, 0.6));
    }

    #[test]
    fn each_level_grows_around_its_own_middle() {
        // On the second track, whose middle is not the middle of the canvas.
        let text = "[[second]]\nnumber = 1\ntext = \"sa Pán\"\n";
        let on = Some(Playing {
            phrase: 0,
            seconds: 0.0,
        });
        let glyphs = |content: &Content| content.scene(&[None, on], &Sound::SILENCE).glyphs;
        let still = content(text);
        let laid = &still.tracks[1][0].laid;
        let plain = glyphs(&still);
        assert_eq!(plain.len(), 5);
        for (glyph, placed) in plain.iter().zip(&laid.glyphs) {
            for axis in 0..2 {
                let moved = glyph.centre[axis] - placed.centre[axis];
                assert!(
                    moved.abs() < 0.01,
                    "nothing moves it, but it is {moved} away"
                );
            }
        }

        // The level that is three times larger, which glyphs belong to it and its middle.
        let cases = [
            ("whole", "", 0..5, laid.centre),
            ("words", "only = 2", 2..5, laid.words[1]),
            ("letters", "only = 4", 3..4, laid.letters[3].centre),
        ];
        for (group, only, grown, middle) in cases {
            let lane = format!(
                "[[second.{group}]]\nset = \"scale\"\n{only}\nkeys = [{{ second = 0, to = 3 }}]"
            );
            let changed = glyphs(&content(&format!("{text}{lane}")));
            for (i, (before, after)) in plain.iter().zip(&changed).enumerate() {
                if !grown.contains(&i) {
                    assert_eq!(before, after, "{group}: glyph {i} is not part of it");
                    continue;
                }
                for axis in 0..2 {
                    let from_middle = before.centre[axis] - middle[axis];
                    let wanted = middle[axis] + 3.0 * from_middle;
                    let centre = after.centre[axis];
                    assert!(
                        (centre - wanted).abs() < 0.01,
                        "{group} {i}: {centre} {wanted}"
                    );
                    assert!((after.half[axis] - 3.0 * before.half[axis]).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn opacity_and_glow_go_through_all_levels() {
        let lane = |group: &str, set: &str, to: f32| {
            format!("[[main.{group}]]\nset = \"{set}\"\nkeys = [{{ second = 0, to = {to} }}]\n")
        };
        let mut song = STILL.to_string();
        for group in ["whole", "words", "letters"] {
            song += &lane(group, "opacity", 0.5);
            song += &lane(group, "glow", 1.0);
        }
        let scene = content(&song).scene(&main_at(0, 0.0), &Sound::SILENCE);
        assert_eq!(scene.glyphs[0].colour, [1.0, 1.0, 1.0, 0.125]);
        assert_eq!(scene.glyphs[0].glow, [1.0, 0.0, 0.0, 3.0 * 0.125]);
        // What cannot be seen is not drawn at all.
        for hidden in [lane("words", "opacity", 0.0), lane("letters", "scale", 0.0)] {
            let scene = content(&format!("{STILL}{hidden}"));
            let scene = scene.scene(&main_at(0, 0.0), &Sound::SILENCE);
            assert_eq!(scene, Scene::default());
        }
    }

    #[test]
    fn the_glow_follows_the_sound() {
        let song = format!(
            "{STILL}[[main.whole]]\nset = \"glow\"\nsound = \"low\"\nquiet = 0.1\nloud = 0.9"
        );
        let content = content(&song);
        let glow = |low| {
            let sound = Sound {
                low,
                ..Sound::SILENCE
            };
            content.scene(&main_at(0, 0.0), &sound).glyphs[0].glow[3]
        };
        assert!((glow(0.0) - 0.1).abs() < 1e-6);
        assert!((glow(1.0) - 0.9).abs() < 1e-6);
    }

    #[test]
    fn both_tracks_are_on_at_once_the_second_one_below() {
        let content = content(&format!("{STILL}[[second]]\nnumber = 1\ntext = \"sa\""));
        let on = Some(Playing {
            phrase: 0,
            seconds: 0.0,
        });
        let scene = content.scene(&[on, on], &Sound::SILENCE);
        assert_eq!(scene.glyphs.len(), 7);
        let main = scene.glyphs[..5].iter().map(|g| g.centre[1]);
        let second = scene.glyphs[5..].iter().map(|g| g.centre[1]);
        assert!(second.fold(f32::MIN, f32::max) < main.fold(f32::MAX, f32::min) - 100.0);
        assert_eq!(content.most_glyphs(), 7);
    }

    #[test]
    fn a_style_change_keeps_the_motion() {
        let text = format!(
            "number = 1\ntitle = \"x\"\nbpm = 60\n{STILL}[[main.words]]\nset = \"opacity\"\n\
             each = {{ beat = 1 }}\nkeys = [{{ beat = 0, to = 0 }}, {{ beat = 2, to = 1 }}]"
        );
        let fonts = Fonts::built_in();
        let scenes = ["Anton", "Big Shoulders"].map(|font| {
            let song = Song::from_toml(&text).unwrap();
            let content = Content::prepare(song, &theme(font), &fonts).unwrap();
            assert_eq!(content.notes(), Vec::<String>::new());
            content.scene(&main_at(0, 1.5), &Sound::SILENCE)
        });
        let opacity = |s: &Scene| s.glyphs.iter().map(|g| g.colour[3]).collect::<Vec<_>>();
        assert_eq!(opacity(&scenes[0]), [0.75, 0.75, 0.25, 0.25, 0.25]);
        assert_eq!(opacity(&scenes[0]), opacity(&scenes[1]));
        assert_ne!(scenes[0].glyphs[0].half, scenes[1].glyphs[0].half);
    }

    #[test]
    fn a_missing_font_or_letter_is_noted_and_the_text_is_still_there() {
        let song = Song::from_toml(
            "number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 4\ntext = \"A中\"\n\
             [[main]]\nnumber = 5\ntext = \"B\"",
        );
        let content = Content::prepare(song.unwrap(), &theme("Nemám"), &Fonts::built_in()).unwrap();
        assert_eq!(
            content.notes(),
            [
                "font \"Nemám\" is not installed, Anton is used",
                "main track, phrase 4: font \"Nemám\" cannot write 中",
            ]
        );
        assert!(
            !content
                .scene(&main_at(1, 0.0), &Sound::SILENCE)
                .glyphs
                .is_empty()
        );
    }

    #[test]
    fn capitals_come_from_the_style() {
        let song = Song::from_toml(
            "number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"ľa\\nb\"",
        );
        let phrase = &song.unwrap().main[0];
        assert_eq!(written(phrase, true), [vec!["ĽA"], vec!["B"]]);
        assert_eq!(written(phrase, false), [vec!["ľa"], vec!["b"]]);
    }

    #[test]
    fn colours_become_linear_light() {
        let grey = |v: u8| linear(Colour { r: v, g: v, b: v })[0];
        assert_eq!(grey(0), 0.0);
        assert_eq!(grey(255), 1.0);
        assert!((grey(128) - 0.2159).abs() < 1e-3);
        assert!((grey(10) - 0.003_035).abs() < 1e-5);
    }
}
