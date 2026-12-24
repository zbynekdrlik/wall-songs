//! Backgrounds that are drawn anew for every picture: which there are, and what they follow.

use crate::sound::Sound;
use crate::style::{Colour, Style, StylePatch, Theme};
use serde::Deserialize;

/// A background that the engine draws. It has the colours of the song and moves with the band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Drawing {
    Aurora,
    Waves,
    Stars,
    Rings,
    Rays,
    Flight,
}

impl Drawing {
    /// The calm ones first.
    pub const ALL: [Drawing; 6] = [
        Drawing::Aurora,
        Drawing::Waves,
        Drawing::Stars,
        Drawing::Rings,
        Drawing::Rays,
        Drawing::Flight,
    ];

    /// As a song file names it.
    pub fn name(self) -> &'static str {
        match self {
            Drawing::Aurora => "aurora",
            Drawing::Waves => "waves",
            Drawing::Stars => "stars",
            Drawing::Rings => "rings",
            Drawing::Rays => "rays",
            Drawing::Flight => "flight",
        }
    }

    pub fn named(name: &str) -> Option<Drawing> {
        Drawing::ALL.into_iter().find(|one| one.name() == name)
    }

    /// What a person calls it.
    pub fn label(self) -> &'static str {
        match self {
            Drawing::Aurora => "Polárna žiara",
            Drawing::Waves => "Hodváb",
            Drawing::Stars => "Hviezdny prach",
            Drawing::Rings => "Vlny v bodoch",
            Drawing::Rays => "Lúče",
            Drawing::Flight => "Let hviezdami",
        }
    }

    /// What it does with the music.
    pub fn about(self) -> &'static str {
        match self {
            Drawing::Aurora => "Pokojné závesy svetla. S plnším zvukom sú vyššie a jasnejšie.",
            Drawing::Waves => "Pomalé vlny látky. S plnším zvukom sa dvíhajú viac.",
            Drawing::Stars => "Vznášajúce sa body svetla. Na činely sa zablysnú.",
            Drawing::Rings => "Stena bodov, cez ktorú z každého kopáku prebehne vlna.",
            Drawing::Rays => "Lúče zhora v dyme. Na bubny sa rozžiaria.",
            Drawing::Flight => "Let dopredu cez hviezdy, tým rýchlejší, čím je zvuk plnší.",
        }
    }
}

/// The colours of a drawing. They are those of the letters, so that both belong together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Colours {
    /// The light around the letters.
    pub light: Colour,
    pub second: Colour,
    pub letters: Colour,
}

impl Colours {
    /// Those of a song in this theme. What one of its phrases says for itself does not count.
    pub fn of(theme: &Theme, song: &StylePatch) -> Colours {
        (&theme.style_of(song, &StylePatch::default())).into()
    }
}

impl From<&Style> for Colours {
    fn from(style: &Style) -> Colours {
        Colours {
            light: style.glow,
            second: style.accent,
            letters: style.colour,
        }
    }
}

/// How far a drawing has come. It is summed up from picture to picture: when the band gets louder
/// or another tempo comes, everything goes on from where it is, only faster.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flow {
    way: f64,
}

/// In silence a beat brings a drawing so far, and so much farther when the band sounds full.
const CALM: f64 = 0.45;
const FULL: f64 = 0.9;

impl Flow {
    /// Goes on by so many seconds at so many beats a minute.
    pub fn go_on(&mut self, seconds: f64, bpm: f64, sound: &Sound) {
        let full = f64::from(sound.mood.clamp(0.0, 1.0));
        self.way += seconds * bpm / 60.0 * (CALM + FULL * full);
    }

    /// In beats, more of them when the band sounds full.
    pub fn way(self) -> f64 {
        self.way
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_file_names_a_drawing_as_it_is_called_here() {
        for one in Drawing::ALL {
            assert_eq!(Drawing::named(one.name()), Some(one));
            let value = toml::Value::String(one.name().into());
            assert_eq!(value.try_into::<Drawing>().unwrap(), one);
            assert!(!one.label().is_empty() && one.about().ends_with('.'));
        }
        assert_eq!(Drawing::named("Aurora"), None);
    }

    #[test]
    fn a_drawing_has_the_colours_of_the_letters() {
        let colour = |text: &str| Colour::try_from(text.to_string()).unwrap();
        let theme = include_str!("../../../assets/sample/theme.toml");
        let mut theme = Theme::from_toml(theme).unwrap();
        theme.style.glow = colour("#ff0000");
        theme.style.accent = colour("#00ff00");
        theme.style.colour = colour("#0000ff");
        let event = Colours {
            light: colour("#ff0000"),
            second: colour("#00ff00"),
            letters: colour("#0000ff"),
        };
        assert_eq!(Colours::from(&theme.style), event);
        let song = StylePatch {
            accent: Some(colour("#ffffff")),
            ..StylePatch::default()
        };
        let own = Colours {
            second: colour("#ffffff"),
            ..event
        };
        assert_eq!(Colours::of(&theme, &song), own);
    }

    #[test]
    fn a_full_sound_and_a_quick_song_go_faster_and_nothing_jumps() {
        let full = Sound {
            mood: 1.0,
            ..Sound::SILENCE
        };
        let mut flow = Flow::default();
        flow.go_on(2.0, 60.0, &Sound::SILENCE);
        assert!((flow.way() - 0.9).abs() < 1e-9, "{flow:?}");
        flow.go_on(2.0, 120.0, &Sound::SILENCE);
        assert!((flow.way() - 2.7).abs() < 1e-9, "{flow:?}");
        flow.go_on(2.0, 60.0, &full);
        assert!((flow.way() - 5.4).abs() < 1e-9, "{flow:?}");
    }
}
