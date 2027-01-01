//! A song with its style made ready for drawing, and the picture at a moment.

use crate::CANVAS;
use crate::scene::{Colours, SHUTTER, Scene};
use lettering::{Area, Atlas, AtlasFull, Face, Fonts, Laid, Setting, lay, shape};
use ws_model::{
    Colour, Moment, Moves, Phrase, SecondPlace, Song, SongError, Sound, Stage, Style, Theme, Track,
};

/// The height of a capital letter of size 1, when the room is high enough for it.
const CAPITAL: f32 = 230.0;
/// How much of the area the main text keeps when the second one stands under it, and how much
/// that one gets. The rest is between them.
const ABOVE: f32 = 0.78;
const BELOW: f32 = 0.17;
/// The largest capital letter of the second text there, in parts of its room.
const SMALL: f32 = 0.7;

/// The rooms of the main and of the second text.
fn rooms(area: &ws_model::Area, second: SecondPlace) -> [Area; 2] {
    let height = area.bottom - area.top;
    // The canvas counts from its middle, and up.
    let room = |top: f32, height: f32, capital: f32| Area {
        centre: [
            (area.left + area.right - CANVAS[0]) / 2.0,
            CANVAS[1] / 2.0 - top - height / 2.0,
        ],
        size: [area.right - area.left, height],
        capital,
    };
    match second {
        SecondPlace::Centre => [room(area.top, height, CAPITAL); 2],
        SecondPlace::Below => {
            let below = BELOW * height;
            [
                room(area.top, ABOVE * height, CAPITAL),
                room(area.bottom - below, below, SMALL * below),
            ]
        }
    }
}

/// A song in the style of an event, measured and placed. It does not change; another song or
/// another style is another `Content`.
pub struct Content {
    song: Song,
    tracks: [Vec<Prepared>; 2],
    /// By track: how its phrases move, first in the whole song, then in each passage.
    moves: Vec<[Vec<Moves>; 2]>,
    atlas: Atlas,
    notes: Vec<String>,
}

struct Prepared {
    laid: Laid,
    colours: Colours,
}

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error(transparent)]
    Song(#[from] SongError),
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
    /// Resolves styles and motions, measures the letters and places every phrase.
    pub fn prepare(song: Song, theme: &Theme, fonts: &Fonts) -> Result<Content, PrepareError> {
        let parts = (0..song.part.len()).map(Some);
        let moves = [None].into_iter().chain(parts);
        let moves = moves.map(|part| song.moves(theme, part));
        let moves = moves.collect::<Result<Vec<_>, SongError>>()?;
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
                    let style = theme.style_of(&song.style, &phrase.lock);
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
        let areas = rooms(&theme.wall.room(), song.second_place);
        let tracks = [0, 1].map(|track: usize| {
            shaped[track]
                .iter()
                .map(|(style, face, lines)| Prepared {
                    laid: lay(
                        lines,
                        &faces[*face],
                        *face,
                        &atlas,
                        &areas[track],
                        &Setting {
                            size: style.size,
                            ..Setting::default()
                        },
                    ),
                    colours: Colours {
                        letters: linear(style.colour),
                        accent: linear(style.accent),
                        glow: linear(style.glow),
                        outline: linear(style.outline),
                        shadow: linear(style.shadow_colour),
                        shadow_strength: style.shadow.clamp(0.0, 1.0),
                    },
                })
                .collect()
        });
        Ok(Content {
            song,
            tracks,
            moves,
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
        self.scene_after(stage, sound, &sound.earlier(SHUTTER))
    }

    /// The same for whoever knows what the sound was one [`SHUTTER`] before: then also what
    /// follows the loudness is blurred along its way.
    pub fn scene_after(&self, stage: &Stage, sound: &Sound, before: &Sound) -> Scene {
        let mut scene = Scene::default();
        for (track, playing) in stage.iter().enumerate() {
            let Some(playing) = playing else { continue };
            let moves = &self.moves[playing.part.map_or(0, |part| part + 1)][track];
            let phrase = self.tracks[track].get(playing.phrase);
            if let Some((phrase, moves)) = phrase.zip(moves.get(playing.phrase)) {
                let moment = Moment {
                    seconds: playing.seconds,
                    sound: *sound,
                    leaving: playing.leaving,
                };
                scene.add(
                    &phrase.laid,
                    moves,
                    &phrase.colours,
                    &moment,
                    before,
                    playing.strength,
                );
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
    use crate::built_in_fonts;
    use crate::scene::Glyph;
    use glam::{Mat3, Vec2, Vec3};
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
        Content::prepare(song, &theme("Anton"), &built_in_fonts()).unwrap()
    }

    #[test]
    fn the_second_text_has_its_room_under_the_main_one() {
        // A wall 1000 high, whose middle is 40 under that of the canvas and 60 to its right.
        let (top, bottom, left, right) = (80.0, 1080.0, 420.0, 1620.0);
        let area = ws_model::Area {
            top,
            bottom,
            left,
            right,
        };
        let same = |room: &Area, centre: [f32; 2], size: [f32; 2], capital: f32| {
            let got = [room.centre, room.size, [room.capital, 0.0]].concat();
            let expected = [centre, size, [capital, 0.0]].concat();
            let near = got.iter().zip(&expected).all(|(a, b)| (a - b).abs() < 0.01);
            assert!(near, "{got:?} is not {expected:?}");
        };
        let [main, second] = rooms(&area, SecondPlace::Below);
        same(&main, [60.0, 70.0], [1200.0, 780.0], 230.0);
        same(&second, [60.0, -455.0], [1200.0, 170.0], 119.0);
        for room in rooms(&area, SecondPlace::Centre) {
            same(&room, [60.0, -40.0], [1200.0, 1000.0], 230.0);
        }
    }

    #[test]
    fn a_text_is_as_large_as_the_style_of_the_song_says() {
        let capital = |style: &str| {
            content(&format!("{style}{STILL}")).tracks[0][0]
                .laid
                .capital
        };
        let [whole, half] = ["", "[style]\nsize = 0.5\n"].map(capital);
        assert!((whole / half - 2.0).abs() < 0.001, "{whole} {half}");
    }

    fn main_at(phrase: usize, seconds: f64) -> Stage {
        [Some(Playing::new(phrase, seconds)), None]
    }

    /// Where the middle of a glyph is on the canvas and how large a pixel of its field is there.
    fn seen(glyph: &Glyph) -> ([f32; 2], f32) {
        let [x, y, z] = glyph.now.map(|[x, y, z, _]| Vec3::new(x, y, z));
        let there = Mat3::from_cols(x, y, z).inverse();
        let point = |x: f32, y: f32| {
            let at = there * Vec3::new(x, y, 1.0);
            at.truncate() / at.z
        };
        let middle = point(0.0, 0.0);
        (middle.into(), point(1.0, 0.0).distance(middle))
    }

    const STILL: &str = "[[main]]\nnumber = 1\ntext = \"sa Pán\"\n";

    #[test]
    fn a_phrase_moves_as_its_passage_says() {
        let phrase = "[[main]]\nnumber = 1\ntext = \"Haj\"";
        let song =
            |motion: &str, parts: &str| content(&format!("motion = {motion}\n{parts}{phrase}"));
        let part = |from: u32, motion: &str| {
            let to = from + 8;
            format!("[[part]]\nfrom = {from}\nto = {to}\nmotion = {motion}\n")
        };
        let motions = ["\"slam\"", "[]", "\"settle\""];
        let parts = part(0, motions[1]) + &part(8, motions[2]);
        let whole = song(motions[0], &parts);
        let scene = |song: &Content, part| {
            let playing = Playing {
                part,
                ..Playing::new(0, 0.05)
            };
            song.scene(&[Some(playing), None], &Sound::SILENCE)
        };
        let alone = motions.map(|motion| scene(&song(motion, ""), None));
        assert!(alone[0] != alone[1] && alone[1] != alone[2] && alone[0] != alone[2]);
        assert_eq!(
            [None, Some(0), Some(1)].map(|part| scene(&whole, part)),
            alone
        );
    }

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
        // On the second track below, whose middle is not the middle of the canvas.
        let text = "second_place = \"below\"\n[[second]]\nnumber = 1\ntext = \"sa Pán\"\n";
        let on = Some(Playing::new(0, 0.0));
        let glyphs = |content: &Content| content.scene(&[None, on], &Sound::SILENCE).glyphs;
        let still = content(text);
        let laid = &still.tracks[1][0].laid;
        let plain = glyphs(&still);
        assert_eq!(plain.len(), 5);
        for (glyph, placed) in plain.iter().zip(&laid.glyphs) {
            let moved = Vec2::from(seen(glyph).0).distance(placed.centre.into());
            assert!(moved < 0.01, "nothing moves it, but it is {moved} away");
        }

        // The level that is three times larger, which glyphs belong to it and its middle.
        let cases = [
            ("whole", "", 0..5, laid.centre),
            ("words", "only = 2", 2..5, laid.words[1].centre),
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
                let ((before, unit), (after, larger)) = (seen(before), seen(after));
                for axis in 0..2 {
                    let wanted = middle[axis] + 3.0 * (before[axis] - middle[axis]);
                    let centre = after[axis];
                    assert!(
                        (centre - wanted).abs() < 0.1,
                        "{group} {i}: {centre} {wanted}"
                    );
                }
                assert!(
                    (larger - 3.0 * unit).abs() < 0.001,
                    "{group}: {larger} {unit}"
                );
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
        assert_eq!(scene.glyphs[0].fill, [1.0; 4]);
        assert_eq!(scene.glyphs[0].view[0], 0.125);
        assert_eq!(scene.glyphs[0].glow, [1.0, 0.0, 0.0, 3.0]);
        // What cannot be seen is not drawn at all.
        for hidden in [lane("words", "opacity", 0.0), lane("letters", "scale", 0.0)] {
            let scene = content(&format!("{STILL}{hidden}"));
            let scene = scene.scene(&main_at(0, 0.0), &Sound::SILENCE);
            assert_eq!(scene, Scene::default());
        }
    }

    #[test]
    fn a_phrase_can_be_weaker_than_its_motions_say() {
        let lanes = "[[main.whole]]\nset = \"glow\"\nkeys = [{ second = 0, to = 1 }]\n\
                     [[main.letters]]\nset = \"sparkles\"\nkeys = [{ second = 0, to = 1 }]\n\
                     [[main.whole]]\nset = \"opacity\"\nkeys = [{ second = 0, to = 0.5 }]\n";
        let content = content(&format!("{STILL}{lanes}"));
        let at = |strength| {
            let playing = Playing {
                strength,
                ..Playing::new(0, 1.0)
            };
            content.scene(&[Some(playing), None], &Sound::SILENCE)
        };
        let (full, half) = (at(1.0), at(0.5));
        assert_eq!(full, content.scene(&main_at(0, 1.0), &Sound::SILENCE));
        let opacity = |glyphs: &[Glyph]| glyphs.iter().map(|g| g.view[0]).collect::<Vec<_>>();
        assert_eq!(opacity(&full.glyphs), [0.5; 5]);
        assert_eq!(opacity(&half.glyphs), [0.25; 5]);
        assert_eq!(half.shadows.len(), 5);
        assert_eq!(half.shadows[0].view[0], full.shadows[0].view[0] / 2.0);
        assert!(!half.sparks.is_empty());
        assert_eq!(half.sparks[0].strength, full.sparks[0].strength / 2.0);
        assert_eq!(at(0.0), Scene::default());
        assert_eq!(at(-1.0), Scene::default());
        assert_eq!(at(3.0), full);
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
    fn the_second_track_takes_turns_with_the_main_one_in_the_same_place() {
        let text = "number = 1\ntext = \"sa Pán\"\n";
        let content = content(&format!("[[main]]\n{text}[[second]]\n{text}"));
        let on = Some(Playing::new(0, 0.0));
        let [main, second] =
            [[on, None], [None, on]].map(|stage| content.scene(&stage, &Sound::SILENCE));
        assert_eq!(main.glyphs.len(), 5);
        assert_eq!(main, second);
    }

    #[test]
    fn both_tracks_are_on_at_once_when_the_second_one_is_below() {
        let content = content(&format!(
            "second_place = \"below\"\n{STILL}[[second]]\nnumber = 1\ntext = \"sa\""
        ));
        let on = Some(Playing::new(0, 0.0));
        let scene = content.scene(&[on, on], &Sound::SILENCE);
        assert_eq!(scene.glyphs.len(), 7);
        let main = scene.glyphs[..5].iter().map(|g| seen(g).0[1]);
        let second = scene.glyphs[5..].iter().map(|g| seen(g).0[1]);
        assert!(second.fold(f32::MIN, f32::max) < main.fold(f32::MAX, f32::min) - 100.0);
        assert_eq!(content.most_glyphs(), 7);
    }

    #[test]
    fn every_text_stands_inside_of_the_wall() {
        let fonts = built_in_fonts();
        // Low as the one of today, as wide as our picture, higher than it.
        for [width, height] in [[2560, 380], [1920, 1080], [500, 1000]] {
            let wall = ws_model::Wall { width, height };
            let room = wall.room();
            let theme = Theme {
                wall,
                ..theme("Anton")
            };
            // Left, top, right and bottom end of a text, in points of the picture.
            let ends = |head: &str, text: &str| {
                let phrase = format!("number = 1\ntext = \"{text}\"\n");
                let song = format!(
                    "number = 900\ntitle = \"x\"\nbpm = 60\n{head}[[main]]\n{phrase}[[second]]\n{phrase}"
                );
                let song = Song::from_toml(&song).unwrap();
                let content = Content::prepare(song, &theme, &fonts).unwrap();
                content.tracks.map(|track| {
                    let [left, bottom, right, top] = track[0].laid.ends;
                    [left + 960.0, 540.0 - top, right + 960.0, 540.0 - bottom]
                })
            };
            // An accent or a tail may go over the room by 7 % of it, which is still on the wall.
            let over = 0.07 * (room.bottom - room.top) + 0.1;
            assert!(room.top - over > wall.shown().top && room.bottom + over < wall.shown().bottom);
            let inside = |[left, top, right, bottom]: [f32; 4]| {
                left >= room.left - 0.1
                    && top >= room.top - over
                    && right <= room.right + 0.1
                    && bottom <= room.bottom + over
            };
            let height = |[_, top, _, bottom]: [f32; 4]| bottom - top;
            for text in [
                "Ó!",
                "Čas radosti, veselosti\\nsvetu nastal nyní,\\nlebo Boh večný, nekonečný\\nnarodil sa z panny",
            ] {
                let turns = ends("", text);
                assert_eq!(turns[0], turns[1]);
                assert!(inside(turns[0]), "{wall:?} {text}: {turns:?}");
                let [left, _, right, _] = turns[0];
                assert!((left + right - 1920.0).abs() < 10.0, "{turns:?}");
                let used = (right - left) / (room.right - room.left);
                let used = used.max(height(turns[0]) / (room.bottom - room.top));
                // A short text stops at the largest letters of the style.
                assert!(used > 0.9 || text.len() < 4, "it uses the room: {turns:?}");
            }
            let both = ends("second_place = \"below\"\n", "Radujme sa, veseľme sa!");
            assert!(both.into_iter().all(inside), "{both:?}");
            assert!(both[0][3] < both[1][1], "one under the other: {both:?}");
            assert!(height(both[0]) > height(both[1]), "{both:?}");
        }
    }

    #[test]
    fn what_a_text_does_while_it_is_on_stays_on_the_wall() {
        use ws_model::{Hit, Kind};
        let wall = ws_model::Wall {
            width: 2560,
            height: 380,
        };
        let theme = Theme {
            wall,
            ..theme("Anton")
        };
        let shown = wall.shown();
        let fonts = built_in_fonts();
        let library = Song::from_toml("number = 1\ntitle = \"x\"\nbpm = 60")
            .unwrap()
            .library(&theme);
        let hit = |seconds| {
            let hit = Hit {
                seconds,
                strength: 1.0,
            };
            ws_model::Hits([Some(hit), None, None, None])
        };
        for (name, _) in library.all() {
            if library.kind(name) != Some(Kind::Lasts) {
                continue;
            }
            for text in [
                "Radujme sa, veseľme sa!",
                "Čas radosti, veselosti\\nsvetu nastal nyní",
            ] {
                let song = format!(
                    "number = 1\ntitle = \"x\"\nbpm = 120\n[[main]]\nnumber = 1\n\
                     text = \"{text}\"\nbeats = 16\nmotion = [\"breathe\", \"{name}\"]"
                );
                let song = Song::from_toml(&song).unwrap();
                let content = Content::prepare(song, &theme, &fonts).unwrap();
                let mut most = 0.0f32;
                for step in 0..160 {
                    let seconds = f64::from(step) / 20.0;
                    let sound = Sound {
                        kick: hit(seconds % 0.5),
                        snare: hit(seconds % 0.5),
                        level: 1.0,
                        low: 1.0,
                        mid: 1.0,
                        high: 1.0,
                        ..Sound::SILENCE
                    };
                    let scene = content.scene(&[Some(Playing::new(0, seconds)), None], &sound);
                    for glyph in &scene.glyphs {
                        let [left, bottom, right, top] = glyph.area;
                        let over = [
                            shown.left - 960.0 - left,
                            right - (shown.right - 960.0),
                            540.0 - shown.bottom - bottom,
                            top - (540.0 - shown.top),
                        ];
                        most = over.into_iter().fold(most, f32::max);
                    }
                }
                // The line on the edge of a letter and its soft end belong to its area.
                assert!(most < 6.0, "{name} {text:?}: {most} over the edge");
            }
        }
    }

    #[test]
    fn a_style_change_keeps_the_motion() {
        let text = format!(
            "number = 1\ntitle = \"x\"\nbpm = 60\n{STILL}[[main.words]]\nset = \"opacity\"\n\
             each = {{ beat = 1 }}\nkeys = [{{ beat = 0, to = 0 }}, {{ beat = 2, to = 1 }}]"
        );
        let fonts = built_in_fonts();
        let scenes = ["Anton", "Big Shoulders"].map(|font| {
            let song = Song::from_toml(&text).unwrap();
            let content = Content::prepare(song, &theme(font), &fonts).unwrap();
            assert_eq!(content.notes(), Vec::<String>::new());
            content.scene(&main_at(0, 1.5), &Sound::SILENCE)
        });
        let opacity = |s: &Scene| s.glyphs.iter().map(|g| g.view[0]).collect::<Vec<_>>();
        assert_eq!(opacity(&scenes[0]), [0.75, 0.75, 0.25, 0.25, 0.25]);
        assert_eq!(opacity(&scenes[0]), opacity(&scenes[1]));
        assert_ne!(scenes[0].glyphs[0].cell, scenes[1].glyphs[0].cell);
    }

    #[test]
    fn a_missing_font_or_letter_is_noted_and_the_text_is_still_there() {
        let song = Song::from_toml(
            "number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 4\ntext = \"A中\"\n\
             [[main]]\nnumber = 5\ntext = \"B\"",
        );
        let content = Content::prepare(song.unwrap(), &theme("Nemám"), &built_in_fonts()).unwrap();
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
