//! How letters look, in three levels: event theme -> song style -> lock on one phrase.
//!
//! Every field is taken from the nearest level that sets it, so a change of the theme reaches
//! every phrase that does not override that one field. Motion is not here on purpose: it is in
//! the lanes, and a change of style cannot touch it.

use crate::motion::{Lanes, Library, Motions, Uses};
use crate::moves::{Frame, Moves};
use serde::Deserialize;

/// A colour written as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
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

/// Where all text stands, in points of a picture of 1920 x 1080 from its upper left corner, as
/// one reads them from a picture of the wall. A wall may show only a part of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Area {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl Default for Area {
    fn default() -> Area {
        Area {
            top: 205.0,
            bottom: 875.0,
            left: 154.0,
            right: 1766.0,
        }
    }
}

impl Area {
    /// Letters need some room, and what is outside of the picture is on no wall.
    fn is_possible(&self) -> bool {
        /// Points from one end to the other.
        const LEAST: f32 = 40.0;
        let fits = |from: f32, to: f32, all: f32| from >= 0.0 && to <= all && to - from >= LEAST;
        fits(self.top, self.bottom, 1080.0) && fits(self.left, self.right, 1920.0)
    }
}

/// The style of one event or wall.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    #[serde(default)]
    pub area: Area,
    pub style: Style,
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
        "`area` needs room inside of 1920 x 1080, not rows {} to {} and columns {} to {}",
        .0.top, .0.bottom, .0.left, .0.right
    )]
    Area(Area),
    #[error("`background_fade` is not a number of beats: {0}")]
    Fade(f64),
    #[error("`types` is empty: without a type no text of Presenter can be shown")]
    NoType,
}

impl Theme {
    pub fn from_toml(text: &str) -> Result<Theme, ThemeError> {
        let theme: Theme = toml::from_str(text)?;
        theme.check()?;
        Ok(theme)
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
    fn check(&self) -> Result<(), ThemeError> {
        if !self.area.is_possible() {
            return Err(ThemeError::Area(self.area));
        }
        if self.types.is_empty() {
            return Err(ThemeError::NoType);
        }
        if !(self.background_fade.is_finite() && self.background_fade >= 0.0) {
            return Err(ThemeError::Fade(self.background_fade));
        }
        for (i, one) in self.types.iter().enumerate() {
            let frame = Frame {
                words: 2,
                letters: 9,
                bpm: 120.0,
                seconds: None,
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

    /// The style of a phrase: the lock on the phrase wins over the song, the song over the theme.
    pub fn resolve(theme: &Style, song: &StylePatch, lock: &StylePatch) -> Style {
        theme.with(song).with(lock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Colour = Colour { r: 255, g: 0, b: 0 };
    const BLUE: Colour = Colour { r: 0, g: 0, b: 255 };
    const GREEN: Colour = Colour { r: 0, g: 255, b: 0 };

    fn theme() -> Style {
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

    #[test]
    fn without_song_style_and_lock_the_theme_holds() {
        let none = StylePatch::default();
        assert_eq!(Style::resolve(&theme(), &none, &none), theme());
    }

    #[test]
    fn a_patch_can_set_every_field() {
        let patch = StylePatch {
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
        };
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
        assert_eq!(theme().with(&patch), expected);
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
        let style = Style::resolve(&theme(), &song, &lock);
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
            ..theme()
        };
        let style = Style::resolve(&new_theme, &song, &lock);
        assert_eq!((style.font.as_str(), style.colour), ("Song", GREEN));
        assert_eq!((style.glow, style.size), (RED, 0.7));
    }

    #[test]
    fn a_colour_is_read_channel_by_channel() {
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
    fn the_theme_says_where_the_text_stands() {
        let area = |area: &str| Theme::from_toml(&format!("{HEAD}[area]\n{area}"));
        let usual = Theme::from_toml(HEAD).unwrap().area;
        assert_eq!(usual, Area::default());
        let low = area("top = 406\nbottom = 634").unwrap().area;
        let wanted = Area {
            top: 406.0,
            bottom: 634.0,
            ..usual
        };
        assert_eq!(low, wanted);
        for edge in [
            "top = 0\nbottom = 40",
            "top = 1040\nbottom = 1080",
            "left = 0\nright = 1920",
        ] {
            assert!(area(edge).is_ok(), "{edge}");
        }
        for wrong in [
            "top = -1",
            "bottom = 1081",
            "left = -1",
            "right = 1921",
            "top = 634\nbottom = 406",
            "top = 406\nbottom = 445",
            "left = 1000\nright = 1039",
            "top = nan",
        ] {
            let error = area(wrong).unwrap_err();
            assert!(matches!(error, ThemeError::Area(_)), "{wrong}: {error}");
        }
        let error = area("top = 634\nbottom = 406").unwrap_err().to_string();
        let wanted =
            "`area` needs room inside of 1920 x 1080, not rows 634 to 406 and columns 154 to 1766";
        assert_eq!(error, wanted);
    }

    #[test]
    fn an_unknown_field_is_an_error_not_silence() {
        let error = Theme::from_toml("name = \"x\"\n[style]\nfonts = \"Anton\"").unwrap_err();
        assert!(error.to_string().contains("fonts"), "{error}");
        let patch: Result<StylePatch, _> = toml::from_str("color = \"#ffffff\"");
        assert!(patch.is_err());
    }
}
