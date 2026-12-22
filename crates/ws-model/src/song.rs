//! A song: two text tracks, each a list of phrases. This is the file a person and an AI write.

use crate::style::StylePatch;
use crate::timeline::{Lane, Part};
use serde::Deserialize;
use unicode_segmentation::UnicodeSegmentation;

/// A song has two texts that can be on the wall at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Main,
    Second,
}

impl Track {
    pub const ALL: [Track; 2] = [Track::Main, Track::Second];

    pub fn name(self) -> &'static str {
        match self {
            Track::Main => "main",
            Track::Second => "second",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Song {
    /// The number the song has everywhere (Presenter, AbleSet, Ableton).
    pub number: u16,
    pub title: String,
    pub bpm: f64,
    /// What this song changes on the theme.
    #[serde(default)]
    pub style: StylePatch,
    #[serde(default)]
    pub main: Vec<Phrase>,
    #[serde(default)]
    pub second: Vec<Phrase>,
}

/// One text shown at once, with its motion.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phrase {
    /// The number it is called by from outside; numbers may have holes.
    pub number: u16,
    /// A line break in the text is a line break on the wall; without one the engine breaks it.
    pub text: String,
    /// How long it stays. Without it the phrase stays until the next one of its track.
    pub beats: Option<f64>,
    /// Style that holds for this phrase whatever the song and the theme say.
    #[serde(default)]
    pub lock: StylePatch,
    /// Lanes that move the phrase as one piece.
    #[serde(default)]
    pub whole: Vec<Lane>,
    /// Lanes that move each word around its own middle.
    #[serde(default)]
    pub words: Vec<Lane>,
    /// Lanes that move each letter around its own middle.
    #[serde(default)]
    pub letters: Vec<Lane>,
}

#[derive(Debug, thiserror::Error)]
pub enum SongError {
    #[error("the song file cannot be read: {0}")]
    Unreadable(#[from] toml::de::Error),
    #[error("song {song}: {problem}")]
    Song { song: u16, problem: String },
    #[error("song {song}, {track} track, phrase {phrase}: {problem}")]
    Phrase {
        song: u16,
        track: &'static str,
        phrase: u16,
        problem: String,
    },
}

impl Song {
    pub fn from_toml(text: &str) -> Result<Song, SongError> {
        let song: Song = toml::from_str(text)?;
        song.check()?;
        Ok(song)
    }

    pub fn track(&self, track: Track) -> &[Phrase] {
        match track {
            Track::Main => &self.main,
            Track::Second => &self.second,
        }
    }

    /// Everything that would only show on the wall as a missing or frozen text.
    fn check(&self) -> Result<(), SongError> {
        if !(self.bpm.is_finite() && self.bpm > 0.0) {
            return Err(SongError::Song {
                song: self.number,
                problem: format!("the tempo is {} beats a minute", self.bpm),
            });
        }
        for track in Track::ALL {
            let phrases = self.track(track);
            for (i, phrase) in phrases.iter().enumerate() {
                let twice = phrases[..i].iter().any(|p| p.number == phrase.number);
                let problem = if twice {
                    Some("this number is used twice".into())
                } else {
                    phrase.problem(self.bpm)
                };
                if let Some(problem) = problem {
                    return Err(SongError::Phrase {
                        song: self.number,
                        track: track.name(),
                        phrase: phrase.number,
                        problem,
                    });
                }
            }
        }
        Ok(())
    }
}

impl Phrase {
    /// The text by lines and words, as it is written.
    pub fn lines(&self) -> impl Iterator<Item = Vec<&str>> {
        self.text
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .filter(|words| !words.is_empty())
    }

    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }

    pub fn letter_count(&self) -> usize {
        self.text.split_whitespace().map(letter_count).sum()
    }

    fn problem(&self, bpm: f64) -> Option<String> {
        if self.word_count() == 0 {
            return Some("the text is empty".into());
        }
        if self.beats.is_some_and(|b| !(b.is_finite() && b > 0.0)) {
            return Some("`beats` must be more than zero".into());
        }
        if self.whole.iter().any(|lane| lane.part != Part::TOGETHER) {
            return Some("`whole`: `only` and `each` are for words and letters".into());
        }
        let groups = [
            ("whole", &self.whole, 1),
            ("words", &self.words, self.word_count()),
            ("letters", &self.letters, self.letter_count()),
        ];
        groups.iter().find_map(|(name, lanes, parts)| {
            lanes.iter().enumerate().find_map(|(i, lane)| {
                let problem = lane.problem(*parts, bpm)?;
                Some(format!("`{name}` lane {}: {problem}", i + 1))
            })
        })
    }
}

/// Letters as a reader counts them: a letter with its accent is one.
pub fn letter_count(word: &str) -> usize {
    word.graphemes(true).count()
}

/// Which letter of `word` the byte `at` belongs to.
pub fn letter_at(word: &str, at: usize) -> usize {
    word.grapheme_indices(true)
        .take_while(|(start, _)| *start <= at)
        .count()
        .saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(phrases: &str) -> Result<Song, SongError> {
        Song::from_toml(&format!(
            "number = 900\ntitle = \"Ukážka\"\nbpm = 120\n{phrases}"
        ))
    }

    fn refused(phrases: &str) -> String {
        song(phrases).unwrap_err().to_string()
    }

    #[test]
    fn a_song_file_has_two_tracks_with_styles_and_lanes() {
        let song = song(
            r##"
            [style]
            font = "Big Shoulders"

            [[main]]
            number = 1
            text = "Narodil sa Kristus Pán"
            beats = 8
            [[main.whole]]
            set = "opacity"
            keys = [{ beat = 0, to = 0 }, { beat = 1, to = 1 }]
            [[main.words]]
            set = "scale"
            each = { beat = 1 }
            keys = [{ beat = 0, to = 3 }, { beat = 1, to = 1, ease = "in" }]

            [[main]]
            number = 5
            text = "Radujme sa!"
            lock = { colour = "#ff0000" }

            [[second]]
            number = 1
            text = "Veseľme sa!"
            [[second.letters]]
            set = "glow"
            only = 9
            keys = [{ second = 0.5, to = 1 }]
            "##,
        )
        .unwrap();
        assert_eq!(song.style.font.as_deref(), Some("Big Shoulders"));
        let numbers = |t: Track| song.track(t).iter().map(|p| p.number).collect::<Vec<_>>();
        assert_eq!(numbers(Track::Main), [1, 5]);
        assert_eq!(numbers(Track::Second), [1]);
        assert_eq!(song.main[0].words.len(), 1);
        assert!(song.main[1].lock.colour.is_some());
        assert_eq!(song.main[1].beats, None);
    }

    #[test]
    fn a_problem_says_where_it_is() {
        let text = refused("[[second]]\nnumber = 7\ntext = \" \"");
        assert_eq!(text, "song 900, second track, phrase 7: the text is empty");
    }

    #[test]
    fn a_number_is_unique_only_within_its_track() {
        let twice = "[[main]]\nnumber = 1\ntext = \"a\"\n[[main]]\nnumber = 1\ntext = \"b\"";
        assert!(refused(twice).contains("twice"));
        assert!(
            song("[[main]]\nnumber = 1\ntext = \"a\"\n[[second]]\nnumber = 1\ntext = \"b\"")
                .is_ok()
        );
    }

    #[test]
    fn a_tempo_that_stops_the_time_is_refused() {
        for bpm in ["0", "-120", "nan", "inf"] {
            let text = format!("number = 1\ntitle = \"x\"\nbpm = {bpm}");
            let error = Song::from_toml(&text).unwrap_err().to_string();
            assert!(error.contains("tempo"), "{bpm}: {error}");
        }
    }

    #[test]
    fn a_length_must_be_positive() {
        for beats in ["0", "-1", "nan", "inf"] {
            let text = format!("[[main]]\nnumber = 1\ntext = \"a\"\nbeats = {beats}");
            assert!(refused(&text).contains("beats"), "{beats}");
        }
    }

    #[test]
    fn lanes_are_checked_against_the_words_and_letters_of_the_text() {
        let phrase = |group: &str, only: usize| {
            format!(
                "[[main]]\nnumber = 1\ntext = \"Radujme sa!\"\n[[main.{group}]]\nset = \"glow\"\n\
                 only = {only}\nkeys = [{{ beat = 0, to = 1 }}]"
            )
        };
        assert!(song(&phrase("words", 2)).is_ok());
        assert!(refused(&phrase("words", 3)).contains("`words` lane 1: `only = 3`"));
        assert!(song(&phrase("letters", 10)).is_ok());
        assert!(refused(&phrase("letters", 11)).contains("there are 10"));
        assert!(refused(&phrase("whole", 1)).contains("for words and letters"));
    }

    #[test]
    fn a_misspelt_field_is_refused() {
        assert!(refused("[[main]]\nnumber = 1\ntxt = \"a\"").contains("txt"));
    }

    #[test]
    fn lines_and_words_come_from_the_text() {
        let song = song("[[main]]\nnumber = 1\ntext = \" Narodil  sa\\n\\nKristus Pán \"").unwrap();
        let lines: Vec<_> = song.main[0].lines().collect();
        assert_eq!(lines, [vec!["Narodil", "sa"], vec!["Kristus", "Pán"]]);
        assert_eq!(song.main[0].word_count(), 4);
        assert_eq!(song.main[0].letter_count(), 19);
    }

    #[test]
    fn a_letter_with_a_separate_accent_is_one_letter() {
        let word = "Pa\u{301}n"; // P, a + accent, n
        assert_eq!(letter_count(word), 3);
        assert_eq!(letter_at(word, 0), 0);
        assert_eq!(letter_at(word, 1), 1);
        assert_eq!(letter_at(word, 2), 1, "the accent belongs to the a");
        assert_eq!(letter_at(word, 4), 2);
        assert_eq!(letter_at("ľúbi", 2), 1, "ľ takes two bytes");
    }
}
