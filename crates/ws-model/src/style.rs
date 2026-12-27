//! How letters look, in three levels: event theme -> song style -> lock on one phrase.
//!
//! Every field is taken from the nearest level that sets it, so a change of the theme reaches
//! every phrase that does not override that one field. What the theme names in `everywhere`, it
//! has the last word in: an event can so have one colour without a change of any song. Motion is not here on purpose: it is in
//! the lanes, and a change of style cannot touch it.

use crate::background::Calm;
use crate::motion::{Lanes, Library, Motions, Uses};
use crate::moves::{Frame, Moves};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fmt;

/// A colour written as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(try_from = "String")]
pub struct Colour {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a colour is written as #rrggbb, not {0:?}")]
pub struct BadColour(String);

impl TryFrom<String> for Colour {
    type Error = BadColour;

    fn try_from(text: String) -> Result<Self, BadColour> {
        let digits = text
            .strip_prefix('#')
            .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
        match digits.map(|d| u32::from_str_radix(d, 16)) {
            Some(Ok(n)) => Ok(Colour {
                r: (n >> 16) as u8,
                g: (n >> 8) as u8,
                b: n as u8,
            }),
            _ => Err(BadColour(text)),
        }
    }
}

impl fmt::Display for Colour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// What a person calls one property of a style. The weight belongs to its font, and the colour of
/// the shadow to the shadow: one without the other is not what somebody chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Property {
    /// `font` and `weight`.
    Font,
    Size,
    Capitals,
    Colour,
    Glow,
    Accent,
    Outline,
    /// `shadow` and `shadow_colour`.
    Shadow,
}

/// The complete look of the letters of one phrase.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// Family name of the font, as the font itself says it.
    pub font: String,
    /// 100 (thin) to 900 (black).
    pub weight: f32,
    /// 1 = the usual size; a long phrase is made smaller so that it fits.
    pub size: f32,
    /// Write everything in capital letters.
    pub capitals: bool,
    pub colour: Colour,
    /// The colour of the light around the letters. How strong it is, is up to the motion.
    pub glow: Colour,
    /// The second colour; the motion goes to it with `accent`.
    #[serde(default = "white")]
    pub accent: Colour,
    /// The colour of the line along the edge, which the motion turns on with `outline`.
    #[serde(default = "white")]
    pub outline: Colour,
    /// How strong the shadow is, from 0 to 1.
    #[serde(default = "usual_shadow")]
    pub shadow: f32,
    #[serde(default = "black")]
    pub shadow_colour: Colour,
}

fn white() -> Colour {
    Colour {
        r: 255,
        g: 255,
        b: 255,
    }
}

fn black() -> Colour {
    Colour { r: 0, g: 0, b: 0 }
}

/// Every text of today's songs has a shadow: it keeps the letters readable on any background.
fn usual_shadow() -> f32 {
    0.6
}

/// What one level says; a field that is not set comes from the level above.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StylePatch {
    pub font: Option<String>,
    pub weight: Option<f32>,
    pub size: Option<f32>,
    pub capitals: Option<bool>,
    pub colour: Option<Colour>,
    pub glow: Option<Colour>,
    pub accent: Option<Colour>,
    pub outline: Option<Colour>,
    pub shadow: Option<f32>,
    pub shadow_colour: Option<Colour>,
}

/// A part of the picture of 1920 x 1080, in its points from the upper left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// The LED wall, in points of its own, as people say its size. It shows the middle of the
/// picture, as wide or as high as that goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    pub width: u32,
    pub height: u32,
}

/// A wall that shows the whole picture.
impl Default for Wall {
    fn default() -> Wall {
        Wall {
            width: 1920,
            height: 1080,
        }
    }
}

impl Wall {
    const PICTURE: [f32; 2] = [1920.0, 1080.0];
    /// The room between a text that stands and the edge, as a part of the wall. So much that a
    /// text stays on the wall also while it jumps with the band.
    const EDGE: f32 = 0.09;

    /// What the wall shows of the picture.
    pub fn shown(&self) -> Area {
        self.middle(1.0)
    }

    /// Where every text stands. What moves and shines may go over it.
    pub fn room(&self) -> Area {
        self.middle(1.0 - 2.0 * Wall::EDGE)
    }

    /// The same in the points of a picture with this width and height: where it begins, and how
    /// large it is.
    pub fn part_of(&self, picture: [u32; 2]) -> ([u32; 2], [u32; 2]) {
        let shown = self.shown();
        let sides = [[shown.left, shown.right], [shown.top, shown.bottom]];
        let (mut from, mut size) = ([0; 2], [0; 2]);
        for (side, ends) in sides.into_iter().enumerate() {
            let points = |end| f64::from(end) / f64::from(Wall::PICTURE[side]);
            let points = |end| (points(end) * f64::from(picture[side])).round() as u32;
            let [begin, end] = ends.map(points);
            (from[side], size[side]) = (begin, (end - begin).max(1));
        }
        (from, size)
    }

    fn middle(&self, part: f32) -> Area {
        let size = [self.width as f32, self.height as f32];
        let [width, height] = Wall::PICTURE;
        let scale = (width / size[0]).min(height / size[1]) * part;
        let half = size.map(|side| side * scale / 2.0);
        Area {
            top: height / 2.0 - half[1],
            bottom: height / 2.0 + half[1],
            left: width / 2.0 - half[0],
            right: width / 2.0 + half[0],
        }
    }

    /// Letters need some room.
    pub fn is_possible(&self) -> bool {
        /// Points from one end to the other.
        const LEAST: f32 = 40.0;
        let room = self.room();
        room.bottom - room.top >= LEAST && room.right - room.left >= LEAST
    }
}

/// The style of one event or wall.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    #[serde(default)]
    pub wall: Wall,
    pub style: Style,
    /// These are the same in every phrase of every song, also where a song or a phrase says
    /// something else.
    #[serde(default)]
    pub everywhere: BTreeSet<Property>,
    /// The motion of every phrase for which neither the phrase nor the song names one.
    pub motion: Option<Uses>,
    /// Motions made for this event; they replace shipped ones of the same name.
    #[serde(default)]
    pub motions: Motions,
    /// The types of animation for the texts of Presenter; the first one is the usual one.
    #[serde(default = "shipped_types")]
    pub types: Vec<Type>,
    /// How many beats a background needs to take the place of the one before.
    #[serde(default = "two")]
    pub background_fade: f64,
    /// How a background is after its song.
    #[serde(default)]
    pub calm: Calm,
}

fn two() -> f64 {
    2.0
}

/// One type of animation for a whole text.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Type {
    /// What the operator reads on the page.
    pub name: String,
    /// What it looks like and what it is good for, for the one who chooses.
    #[serde(default)]
    pub about: String,
    /// How a text comes, what it does while it is on, and how it leaves.
    pub motion: Uses,
}

/// The types that come with wall-songs.
const SHIPPED_TYPES: &str = include_str!("../../../assets/types.toml");

fn shipped_types() -> Vec<Type> {
    #[derive(Deserialize)]
    struct File {
        types: Vec<Type>,
    }
    let file: File =
        toml::from_str(SHIPPED_TYPES).expect("a test reads the types that are shipped");
    file.types
}

#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("the theme cannot be read: {0}")]
    Unreadable(#[from] toml::de::Error),
    #[error("type {name:?}: {problem}")]
    Type { name: String, problem: String },
    #[error(
        "`wall` is the size of the LED wall, and one of {} x {} has no room for a text",
        .0.width, .0.height
    )]
    Wall(Wall),
    #[error("`{0}` in `[style]` is out of its range: {1}")]
    Range(&'static str, f32),
    #[error("`background_fade` is not a number of beats: {0}")]
    Fade(f64),
    #[error("`[calm]`: {0}")]
    Calm(&'static str),
    #[error("`types` is empty: without a type no text of Presenter can be shown")]
    NoType,
}

impl StylePatch {
    /// The properties that this level sets.
    pub fn sets(&self) -> BTreeSet<Property> {
        let all = [
            (Property::Font, self.font.is_some() || self.weight.is_some()),
            (Property::Size, self.size.is_some()),
            (Property::Capitals, self.capitals.is_some()),
            (Property::Colour, self.colour.is_some()),
            (Property::Glow, self.glow.is_some()),
            (Property::Accent, self.accent.is_some()),
            (Property::Outline, self.outline.is_some()),
            (
                Property::Shadow,
                self.shadow.is_some() || self.shadow_colour.is_some(),
            ),
        ];
        let set = all.into_iter().filter(|(_, is_set)| *is_set);
        set.map(|(property, _)| property).collect()
    }

    /// This level when it has no say in some of the properties.
    fn without(&self, properties: &BTreeSet<Property>) -> StylePatch {
        let mut left = self.clone();
        for property in properties {
            match property {
                Property::Font => (left.font, left.weight) = (None, None),
                Property::Size => left.size = None,
                Property::Capitals => left.capitals = None,
                Property::Colour => left.colour = None,
                Property::Glow => left.glow = None,
                Property::Accent => left.accent = None,
                Property::Outline => left.outline = None,
                Property::Shadow => (left.shadow, left.shadow_colour) = (None, None),
            }
        }
        left
    }
}

impl Theme {
    pub fn from_toml(text: &str) -> Result<Theme, ThemeError> {
        let theme: Theme = toml::from_str(text)?;
        theme.check()?;
        Ok(theme)
    }

    /// The style of a phrase: its lock wins over the song, the song over the event. What the event
    /// wants everywhere, it has everywhere.
    pub fn style_of(&self, song: &StylePatch, lock: &StylePatch) -> Style {
        let [song, lock] = [song, lock].map(|level| level.without(&self.everywhere));
        self.style.with(&song).with(&lock)
    }

    pub fn type_of(&self, name: &str) -> Option<&Type> {
        self.types.iter().find(|one| one.name == name)
    }

    /// The motion of a text of any size with this type, for showing what it looks like.
    pub fn moves(&self, one: &Type, frame: &Frame) -> Result<Moves, String> {
        let library = Library::shipped().with(&self.motions);
        Moves::new(&one.motion, &library, &Lanes::default(), frame)
    }

    /// A mistake in a type would otherwise show only when the operator chooses it.
    pub fn check(&self) -> Result<(), ThemeError> {
        if !self.wall.is_possible() {
            return Err(ThemeError::Wall(self.wall));
        }
        let Style {
            weight,
            size,
            shadow,
            ..
        } = self.style;
        for (name, value, range) in [
            ("weight", weight, 1.0..=1000.0),
            ("size", size, 0.1..=4.0),
            ("shadow", shadow, 0.0..=1.0),
        ] {
            if !range.contains(&value) {
                return Err(ThemeError::Range(name, value));
            }
        }
        if self.types.is_empty() {
            return Err(ThemeError::NoType);
        }
        if !(self.background_fade.is_finite() && self.background_fade >= 0.0) {
            return Err(ThemeError::Fade(self.background_fade));
        }
        if let Some(problem) = self.calm.problem() {
            return Err(ThemeError::Calm(problem));
        }
        for (i, one) in self.types.iter().enumerate() {
            let frame = Frame {
                words: 2,
                letters: 9,
                bpm: 120.0,
                seconds: None,
                sung: None,
            };
            let problem = if one.name.trim() != one.name || one.name.is_empty() {
                Some("a type needs a name without spaces around it".to_string())
            } else if self.types[..i].iter().any(|other| other.name == one.name) {
                Some("this name is used twice".to_string())
            } else {
                self.moves(one, &frame).err()
            };
            if let Some(problem) = problem {
                let name = one.name.clone();
                return Err(ThemeError::Type { name, problem });
            }
        }
        Ok(())
    }
}

impl Style {
    /// A level that says these properties as they are here, and nothing else.
    pub fn only(self, properties: &BTreeSet<Property>) -> StylePatch {
        let all = StylePatch {
            font: Some(self.font),
            weight: Some(self.weight),
            size: Some(self.size),
            capitals: Some(self.capitals),
            colour: Some(self.colour),
            glow: Some(self.glow),
            accent: Some(self.accent),
            outline: Some(self.outline),
            shadow: Some(self.shadow),
            shadow_colour: Some(self.shadow_colour),
        };
        let others = all.sets().difference(properties).copied().collect();
        all.without(&others)
    }

    /// This style with everything the patch sets.
    pub fn with(&self, patch: &StylePatch) -> Style {
        Style {
            font: patch.font.clone().unwrap_or_else(|| self.font.clone()),
            weight: patch.weight.unwrap_or(self.weight),
            size: patch.size.unwrap_or(self.size),
            capitals: patch.capitals.unwrap_or(self.capitals),
            colour: patch.colour.unwrap_or(self.colour),
            glow: patch.glow.unwrap_or(self.glow),
            accent: patch.accent.unwrap_or(self.accent),
            outline: patch.outline.unwrap_or(self.outline),
            shadow: patch.shadow.unwrap_or(self.shadow),
            shadow_colour: patch.shadow_colour.unwrap_or(self.shadow_colour),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Colour = Colour { r: 255, g: 0, b: 0 };
    const BLUE: Colour = Colour { r: 0, g: 0, b: 255 };
    const GREEN: Colour = Colour { r: 0, g: 255, b: 0 };

    fn style() -> Style {
        Style {
            font: "Theme".into(),
            weight: 400.0,
            size: 1.0,
            capitals: true,
            colour: RED,
            glow: BLUE,
            accent: GREEN,
            outline: GREEN,
            shadow: 0.5,
            shadow_colour: BLUE,
        }
    }

    fn theme(style: Style) -> Theme {
        let theme = Theme::from_toml(HEAD).unwrap();
        Theme { style, ..theme }
    }

    #[test]
    fn without_song_style_and_lock_the_theme_holds() {
        let none = StylePatch::default();
        assert_eq!(theme(style()).style_of(&none, &none), style());
    }

    #[test]
    fn a_patch_can_set_every_field() {
        let expected = Style {
            font: "Other".into(),
            weight: 900.0,
            size: 0.5,
            capitals: false,
            colour: GREEN,
            glow: RED,
            accent: RED,
            outline: BLUE,
            shadow: 0.25,
            shadow_colour: GREEN,
        };
        assert_eq!(style().with(&other()), expected);
    }

    #[test]
    fn the_nearest_level_that_sets_a_field_wins() {
        let song = StylePatch {
            font: Some("Song".into()),
            colour: Some(GREEN),
            ..Default::default()
        };
        let lock = StylePatch {
            colour: Some(BLUE),
            ..Default::default()
        };
        let style = theme(style()).style_of(&song, &lock);
        assert_eq!(style.colour, BLUE, "the lock");
        assert_eq!(style.font, "Song", "the song");
        assert_eq!(style.glow, BLUE, "the theme");
    }

    #[test]
    fn a_change_of_the_theme_reaches_only_what_is_not_overridden() {
        let song = StylePatch {
            font: Some("Song".into()),
            ..Default::default()
        };
        let lock = StylePatch {
            colour: Some(GREEN),
            ..Default::default()
        };
        let new_theme = Style {
            font: "New".into(),
            colour: BLUE,
            glow: RED,
            size: 0.7,
            ..style()
        };
        let style = theme(new_theme).style_of(&song, &lock);
        assert_eq!((style.font.as_str(), style.colour), ("Song", GREEN));
        assert_eq!((style.glow, style.size), (RED, 0.7));
    }

    /// A level that says something else than [`style`] in every field.
    fn other() -> StylePatch {
        StylePatch {
            font: Some("Other".into()),
            weight: Some(900.0),
            size: Some(0.5),
            capitals: Some(false),
            colour: Some(GREEN),
            glow: Some(RED),
            accent: Some(RED),
            outline: Some(BLUE),
            shadow: Some(0.25),
            shadow_colour: Some(GREEN),
        }
    }

    #[test]
    fn a_style_can_say_only_some_of_its_properties() {
        let all = other().sets();
        assert_eq!(style().with(&other()).only(&all), other());
        let expected = StylePatch {
            font: Some("Theme".into()),
            weight: Some(400.0),
            glow: Some(BLUE),
            ..StylePatch::default()
        };
        assert_eq!(
            style().only(&[Property::Font, Property::Glow].into()),
            expected
        );
        assert_eq!(style().only(&BTreeSet::new()), StylePatch::default());
    }

    #[test]
    fn what_the_event_wants_everywhere_no_song_and_no_phrase_changes() {
        let none = StylePatch::default();
        let all = other().sets();
        assert_eq!(all.len(), 8, "every property");
        assert_eq!(none.sets(), BTreeSet::new());
        let event = |everywhere: &[Property]| Theme {
            everywhere: everywhere.iter().copied().collect(),
            ..theme(style())
        };
        for (song, lock) in [(&other(), &none), (&none, &other())] {
            assert_eq!(event(&[]).style_of(song, lock), style().with(&other()));
            let held: Vec<Property> = all.iter().copied().collect();
            assert_eq!(event(&held).style_of(song, lock), style());
            // Each of them holds what belongs to it and nothing else.
            for property in &held {
                let given = event(&[*property]).style_of(song, lock);
                let (mine, theirs) = (style(), style().with(&other()));
                let expected = match property {
                    Property::Font => Style {
                        font: mine.font,
                        weight: mine.weight,
                        ..theirs
                    },
                    Property::Size => Style {
                        size: mine.size,
                        ..theirs
                    },
                    Property::Capitals => Style {
                        capitals: mine.capitals,
                        ..theirs
                    },
                    Property::Colour => Style {
                        colour: mine.colour,
                        ..theirs
                    },
                    Property::Glow => Style {
                        glow: mine.glow,
                        ..theirs
                    },
                    Property::Accent => Style {
                        accent: mine.accent,
                        ..theirs
                    },
                    Property::Outline => Style {
                        outline: mine.outline,
                        ..theirs
                    },
                    Property::Shadow => Style {
                        shadow: mine.shadow,
                        shadow_colour: mine.shadow_colour,
                        ..theirs
                    },
                };
                assert_eq!(given, expected, "{property:?}");
            }
        }
    }

    #[test]
    fn a_property_is_set_by_each_of_its_fields() {
        let sets = |text: &str| toml::from_str::<StylePatch>(text).unwrap().sets();
        for text in ["font = \"A\"", "weight = 700"] {
            assert_eq!(sets(text), BTreeSet::from([Property::Font]), "{text}");
        }
        for text in ["shadow = 0", "shadow_colour = \"#000000\""] {
            assert_eq!(sets(text), BTreeSet::from([Property::Shadow]), "{text}");
        }
    }

    #[test]
    fn the_theme_names_what_holds_everywhere() {
        let theme = Theme::from_toml(&format!("everywhere = [\"font\", \"glow\"]\n{HEAD}"));
        let both = BTreeSet::from([Property::Font, Property::Glow]);
        assert_eq!(theme.unwrap().everywhere, both);
        assert_eq!(Theme::from_toml(HEAD).unwrap().everywhere, BTreeSet::new());
        let wrong = Theme::from_toml(&format!("everywhere = [\"weight\"]\n{HEAD}"));
        assert!(wrong.unwrap_err().to_string().contains("weight"));
    }

    #[test]
    fn a_style_that_nobody_can_read_is_refused() {
        let with = |old: &str, new: &str| Theme::from_toml(&HEAD.replace(old, new));
        let shadow = |value: &str| with("size = 1", &format!("size = 1\nshadow = {value}"));
        for good in [
            with("size = 1", "size = 0.1"),
            with("size = 1", "size = 4"),
            with("weight = 400", "weight = 1"),
            with("weight = 400", "weight = 1000"),
            shadow("0"),
            shadow("1"),
        ] {
            assert!(good.is_ok(), "{good:?}");
        }
        for (wrong, name) in [
            (with("size = 1", "size = 0.09"), "size"),
            (with("size = 1", "size = 4.1"), "size"),
            (with("size = 1", "size = nan"), "size"),
            (with("weight = 400", "weight = 0"), "weight"),
            (with("weight = 400", "weight = 1001"), "weight"),
            (shadow("-0.1"), "shadow"),
            (shadow("1.1"), "shadow"),
        ] {
            let told = wrong.unwrap_err().to_string();
            let start = format!("`{name}` in `[style]` is out of its range: ");
            assert!(told.starts_with(&start), "{told}");
        }
    }

    #[test]
    fn a_colour_is_read_channel_by_channel() {
        assert_eq!(RED.to_string(), "#ff0000");
        assert_eq!(
            Colour {
                r: 0x0a,
                g: 0xbc,
                b: 9
            }
            .to_string(),
            "#0abc09"
        );
        assert_eq!(
            Colour::try_from("#12ab0F".to_string()),
            Ok(Colour {
                r: 0x12,
                g: 0xab,
                b: 0x0f
            })
        );
    }

    #[test]
    fn a_wrong_colour_is_refused_with_its_text() {
        for bad in [
            "12ab0f", "#12ab0", "#12ab0ff", "#12ab0g", "#+2ab0f", "red", "",
        ] {
            let error = Colour::try_from(bad.to_string()).unwrap_err();
            assert!(error.to_string().contains(&format!("{bad:?}")), "{error}");
        }
    }

    #[test]
    fn a_theme_is_a_short_file() {
        let theme = Theme::from_toml(
            r##"
            name = "Ukážka"
            [style]
            font = "Anton"
            weight = 400
            size = 1
            capitals = true
            colour = "#ff0000"
            glow = "#0000ff"
            "##,
        )
        .unwrap();
        assert_eq!(theme.name, "Ukážka");
        assert_eq!(theme.style.colour, RED);
        assert_eq!(theme.style.weight, 400.0);
        // What is not written: white, a black shadow, no motion.
        let Style {
            accent,
            outline,
            shadow,
            shadow_colour,
            ..
        } = theme.style;
        assert_eq!((accent, outline), (white(), white()));
        assert_eq!(
            [white(), black()].map(|c| (c.r, c.g, c.b)),
            [(255, 255, 255), (0, 0, 0)]
        );
        assert_eq!((shadow, shadow_colour), (0.6, black()));
        assert_eq!((theme.motion, theme.motions.len()), (None, 0));
    }

    const HEAD: &str = "name = \"t\"\n[style]\nfont = \"Anton\"\nweight = 400\nsize = 1\n\
                        capitals = true\ncolour = \"#ff0000\"\nglow = \"#0000ff\"\n";

    #[test]
    fn a_theme_without_types_has_the_six_that_are_shipped() {
        let theme = Theme::from_toml(HEAD).unwrap();
        let names: Vec<&str> = theme.types.iter().map(|one| one.name.as_str()).collect();
        let six = [
            "Pokojne",
            "Zdola",
            "Slovo po slove",
            "Silno",
            "Zľahka",
            "Hravo",
        ];
        assert_eq!(names, six);
        assert_eq!(theme.type_of("Silno"), Some(&theme.types[3]));
        assert_eq!(theme.type_of("silno"), None);
        let frame = Frame {
            words: 3,
            letters: 12,
            bpm: 120.0,
            seconds: None,
            sung: None,
        };
        let moment = |seconds, leaving| crate::Moment {
            seconds,
            sound: crate::Sound::SILENCE,
            leaving,
        };
        for one in &theme.types {
            let Type { name, about, .. } = one;
            assert!(!about.is_empty(), "{name}");
            let moves = theme.moves(one, &frame).unwrap();
            // The last letter: whoever reads it can read the whole text.
            let seen = |moment: crate::Moment| {
                let looks = [
                    moves.whole(&moment),
                    moves.word(2, &moment),
                    moves.letter(11, &moment),
                ];
                let open = |[left, bottom, right, top]: [f32; 4]| {
                    (1.0 - left - right).max(0.0) * (1.0 - bottom - top).max(0.0)
                };
                let seen = looks
                    .iter()
                    .map(|look| look.paint.opacity * open(look.covered));
                seen.product::<f32>()
            };
            assert_eq!(seen(moment(0.0, None)), 0.0, "{name} comes");
            assert!(seen(moment(1.5, None)) > 0.99, "{name} can be read soon");
            assert!(seen(moment(600.0, None)) > 0.99, "{name} stays");
            assert_eq!(seen(moment(9.0, Some(1.0))), 0.0, "{name} leaves");
        }
    }

    #[test]
    fn an_event_can_have_its_own_types_and_a_mistake_in_them_is_named() {
        let types = |types: &str| Theme::from_toml(&format!("{HEAD}{types}"));
        let knock = "[[motions.knock.whole]]\nset = \"z\"\nkeys = [{ beat = 0, to = 1 }]\n";
        let own = "[[types]]\nname = \"Klop\"\nmotion = [\"knock\", \"leave\"]\n";
        let theme = types(&format!("{knock}{own}")).unwrap();
        assert_eq!(theme.types.len(), 1, "they take the place of those shipped");
        let refused = |text: &str| types(text).unwrap_err().to_string();
        let unknown = refused(own);
        assert!(
            unknown.starts_with("type \"Klop\": there is no motion \"knock\""),
            "{unknown}"
        );
        let twice = refused(&format!("{knock}{own}{own}"));
        assert_eq!(twice, "type \"Klop\": this name is used twice");
        for name in ["", " x"] {
            let error = refused(&format!("[[types]]\nname = \"{name}\"\nmotion = []"));
            assert!(error.contains("needs a name"), "{error}");
        }
        let none = Theme::from_toml(&format!("types = []\n{HEAD}")).unwrap_err();
        assert!(matches!(none, ThemeError::NoType), "{none}");
        let fade = |text: &str| Theme::from_toml(&format!("{text}\n{HEAD}"));
        assert_eq!(fade("").unwrap().background_fade, 2.0);
        assert_eq!(fade("background_fade = 0").unwrap().background_fade, 0.0);
        for wrong in ["-1", "inf", "nan"] {
            let told = fade(&format!("background_fade = {wrong}")).unwrap_err();
            assert!(
                told.to_string()
                    .contains("`background_fade` is not a number of beats")
            );
        }
    }

    #[test]
    fn the_theme_says_how_calm_a_background_gets() {
        let calm = |text: &str| Theme::from_toml(&format!("{HEAD}[calm]\n{text}")).map(|t| t.calm);
        assert_eq!(calm("").unwrap(), Theme::from_toml(HEAD).unwrap().calm);
        let its = calm("strength = 0\nspeed = 1\nseconds = 60").unwrap();
        assert_eq!((its.strength, its.speed, its.seconds), (0.0, 1.0, 60.0));
        assert_eq!(
            calm("speed = 0").unwrap().strength,
            Calm::default().strength
        );
        for (wrong, told) in [
            ("strength = 1.1", "`[calm]`: `strength` is from 0 to 1"),
            ("speed = -0.1", "`[calm]`: `speed` is from 0 to 1"),
            ("seconds = 61", "`[calm]`: `seconds` is from 0 to 60"),
            ("seconds = nan", "`[calm]`: `seconds` is from 0 to 60"),
        ] {
            assert_eq!(calm(wrong).unwrap_err().to_string(), told);
        }
    }

    #[test]
    fn the_theme_says_how_large_the_wall_is() {
        let wall = |wall: &str| Theme::from_toml(&format!("{HEAD}[wall]\n{wall}"));
        let usual = Theme::from_toml(HEAD).unwrap().wall;
        assert_eq!([usual.width, usual.height], [1920, 1080]);
        let near = |area: Area, expected: [f32; 4]| {
            let got = [area.top, area.bottom, area.left, area.right];
            let near = got.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.05);
            assert!(near, "{got:?} is not {expected:?}");
        };
        near(usual.shown(), [0.0, 1080.0, 0.0, 1920.0]);
        near(usual.room(), [97.2, 982.8, 172.8, 1747.2]);
        // The low one of the owner: 285 rows of our picture.
        let low = wall("width = 2560\nheight = 380").unwrap().wall;
        near(low.shown(), [397.5, 682.5, 0.0, 1920.0]);
        near(low.room(), [423.15, 656.85, 172.8, 1747.2]);
        // Higher than our picture is: all of its rows, and 540 columns in the middle.
        let high = wall("width = 500\nheight = 1000").unwrap().wall;
        near(high.shown(), [0.0, 1080.0, 690.0, 1230.0]);
        near(high.room(), [97.2, 982.8, 738.6, 1181.4]);
        for wrong in [
            "width = 0\nheight = 0",
            "width = 0\nheight = 380",
            "width = 2560\nheight = 0",
            "width = 2560\nheight = 65",
            "width = 48\nheight = 1080",
        ] {
            let error = wall(wrong).unwrap_err();
            assert!(matches!(error, ThemeError::Wall(_)), "{wrong}: {error}");
        }
        assert!(wall("width = 2560\nheight = 66").is_ok());
        assert!(wall("width = 49\nheight = 1080").is_ok());
        let error = wall("width = 2560\nheight = 10").unwrap_err().to_string();
        let wanted =
            "`wall` is the size of the LED wall, and one of 2560 x 10 has no room for a text";
        assert_eq!(error, wanted);
        // One half of the size is a mistake, not a guess.
        assert!(wall("width = 2560").is_err());
    }

    #[test]
    fn the_part_of_a_picture_is_counted_in_its_points() {
        let part = |width, height, picture| Wall { width, height }.part_of(picture);
        assert_eq!(part(1920, 1080, [640, 360]), ([0, 0], [640, 360]));
        assert_eq!(part(2560, 380, [1920, 1080]), ([0, 398], [1920, 285]));
        assert_eq!(part(1080, 1920, [1920, 1080]), ([656, 0], [608, 1080]));
        assert_eq!(part(1_000_000, 1, [640, 360]).1, [640, 1], "never nothing");
    }

    #[test]
    fn an_unknown_field_is_an_error_not_silence() {
        let error = Theme::from_toml("name = \"x\"\n[style]\nfonts = \"Anton\"").unwrap_err();
        assert!(error.to_string().contains("fonts"), "{error}");
        let patch: Result<StylePatch, _> = toml::from_str("color = \"#ffffff\"");
        assert!(patch.is_err());
    }
}
