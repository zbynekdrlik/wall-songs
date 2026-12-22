//! How letters look, in three levels: event theme -> song style -> lock on one phrase.
//!
//! Every field is taken from the nearest level that sets it, so a change of the theme reaches
//! every phrase that does not override that one field. Motion is not here on purpose: it is in
//! the lanes, and a change of style cannot touch it.

use crate::motion::{Motions, Uses};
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

/// The style of one event or wall.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    pub name: String,
    pub style: Style,
    /// The motion of every phrase for which neither the phrase nor the song names one.
    pub motion: Option<Uses>,
    /// Motions made for this event; they replace shipped ones of the same name.
    #[serde(default)]
    pub motions: Motions,
}

impl Theme {
    pub fn from_toml(text: &str) -> Result<Theme, toml::de::Error> {
        toml::from_str(text)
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

    #[test]
    fn an_unknown_field_is_an_error_not_silence() {
        let error = Theme::from_toml("name = \"x\"\n[style]\nfonts = \"Anton\"").unwrap_err();
        assert!(error.to_string().contains("fonts"), "{error}");
        let patch: Result<StylePatch, _> = toml::from_str("color = \"#ffffff\"");
        assert!(patch.is_err());
    }
}
