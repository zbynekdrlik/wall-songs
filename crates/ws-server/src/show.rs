//! What is shown: today one song that plays by itself with a made-up sound. The notes from
//! Ableton (zbynekdrlik/wall-songs#5) will decide the stage and the real sound instead; nothing
//! behind [`Show::scene`] changes then.

use crate::config::Config;
use std::path::Path;
use ws_engine::{Content, Fonts, Scene};
use ws_model::{Score, Song, Sound, Theme, Track};

const SAMPLE_SONG: &str = include_str!("../../../assets/sample/song.toml");
const SAMPLE_THEME: &str = include_str!("../../../assets/sample/theme.toml");

pub struct Show {
    content: Content,
    score: Score,
    notes: Vec<String>,
}

impl Show {
    /// Reads the song, the theme and the fonts of the configuration and prepares them.
    pub fn load(config: &Config, root: &Path) -> Result<Show, String> {
        let read = |path: &Option<std::path::PathBuf>, sample: &str| match path {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) => Ok((path.display().to_string(), text)),
                Err(e) => Err(format!("{}: {e}", path.display())),
            },
            None => Ok(("the built-in sample".to_string(), sample.to_string())),
        };
        let (name, text) = read(&config.song, SAMPLE_SONG)?;
        let song = Song::from_toml(&text).map_err(|e| format!("{name}: {e}"))?;
        let (name, text) = read(&config.theme, SAMPLE_THEME)?;
        let theme = Theme::from_toml(&text).map_err(|e| format!("{name}: {e}"))?;

        let mut notes = Vec::new();
        let mut fonts = Fonts::built_in();
        let directory = root.join("fonts");
        if directory.is_dir() {
            let broken = fonts
                .add_directory(&directory)
                .map_err(|e| format!("{}: {e}", directory.display()))?;
            notes.extend(broken.iter().map(|file| format!("{file} is not a font")));
        }
        let score = Score::straight(&song);
        let content = Content::prepare(song, &theme, &fonts).map_err(|e| e.to_string())?;
        notes.extend_from_slice(content.notes());
        Ok(Show {
            content,
            score,
            notes,
        })
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The picture `seconds` after the start.
    pub fn scene(&self, seconds: f64) -> Scene {
        let song = self.content.song();
        self.content
            .scene(&self.score.stage_at(seconds), &pulse(seconds, song.bpm))
    }

    pub fn title(&self) -> String {
        let song = self.content.song();
        format!("{} {}", song.number, song.title)
    }

    /// The texts that are on, by track.
    pub fn showing(&self, seconds: f64) -> Vec<String> {
        let stage = self.score.stage_at(seconds);
        let song = self.content.song();
        Track::ALL
            .iter()
            .zip(stage)
            .filter_map(|(track, playing)| song.track(*track).get(playing?.phrase))
            .map(|phrase| phrase.text.clone())
            .collect()
    }
}

/// A drum on every beat, for a song without a band.
pub(crate) fn pulse(seconds: f64, bpm: f64) -> Sound {
    let beat = (seconds * bpm / 60.0).rem_euclid(1.0) as f32;
    let strength = (-4.0 * beat).exp();
    Sound {
        low: strength,
        mid: strength * 0.5,
        high: strength * 0.25,
        level: strength * 0.6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_shown_with_nothing_to_note() {
        let show = Show::load(&Config::default(), Path::new("/nowhere")).unwrap();
        assert_eq!(show.notes(), Vec::<String>::new());
        assert_eq!(show.title(), "900 Narodil sa Kristus Pán (ukážka)");
        assert_eq!(
            show.showing(1.0),
            ["Narodil sa Kristus Pán", "Nám, nám narodil sa"]
        );
        assert_eq!(
            show.showing(9.0),
            ["Veseľme sa!"],
            "the second track is over"
        );
        assert!(
            show.scene(0.0).glyphs.is_empty(),
            "the first word fades in from nothing"
        );
        assert!(show.scene(1.0).glyphs.len() > 5);
        assert_eq!(show.scene(1.3), show.scene(1.3));
    }

    #[test]
    fn a_file_that_cannot_be_used_is_named() {
        let mut config = Config {
            song: Some("/nowhere/song.toml".into()),
            ..Config::default()
        };
        let error = |config: &Config| Show::load(config, Path::new("/nowhere")).err().unwrap();
        assert!(error(&config).contains("song.toml"), "{}", error(&config));
        let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        (config.song, config.theme) = (None, Some(manifest.into()));
        assert!(error(&config).contains("Cargo.toml"), "{}", error(&config));
    }

    #[test]
    fn fonts_of_the_root_are_used_and_a_broken_one_is_noted() {
        let root = std::env::temp_dir().join(format!("ws-show-{}", std::process::id()));
        std::fs::create_dir_all(root.join("fonts")).unwrap();
        std::fs::write(root.join("fonts/broken.otf"), "x").unwrap();
        let show = Show::load(&Config::default(), &root);
        std::fs::remove_dir_all(&root).unwrap();
        let notes = show.unwrap().notes().to_vec();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].ends_with("broken.otf is not a font"), "{notes:?}");
    }

    #[test]
    fn the_made_up_sound_strikes_on_the_beat_and_fades_before_the_next() {
        let strike = Sound {
            low: 1.0,
            mid: 0.5,
            high: 0.25,
            level: 0.6,
        };
        assert_eq!(pulse(0.0, 120.0), strike);
        assert_eq!(pulse(1.5, 120.0), pulse(0.0, 120.0));
        assert!(pulse(0.49, 120.0).low < 0.05);
        assert!(pulse(0.1, 120.0).low > pulse(0.2, 120.0).low);
    }
}
