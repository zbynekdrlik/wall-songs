//! The sung words of the songs: clips on a track of the band's set, one for each word, exactly as
//! long as it is sung. AbleSet gives the clips of every track that has `+LYRICS` in its name.
//!
//! When somebody changes the set, AbleSet gets there in steps. New clips have no text for half a
//! minute, and after time was inserted all of them ended at their new places and began at the old
//! ones for 67 seconds (28.12.2026). So an answer counts only when it can be true.

use super::place::Starts;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The name of the track, without `+LYRICS`.
pub(super) const TRACK: &str = "Slova";
/// Clips of one track never lie over each other. Less than that is only rounding, in beats.
const TOUCHING: f64 = 0.001;

/// A word of a song.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub text: String,
    /// When it is sung, in beats since the start of the song.
    pub beat: f64,
    pub to: f64,
}

/// The words of each song that has some, in the order in which they are sung.
pub type Words = BTreeMap<u16, Vec<Word>>;

/// One of `GET /api/lyrics`.
#[derive(Debug, Deserialize)]
pub(super) struct Track {
    pub name: String,
    /// Its name in the address of its clips.
    pub slug: String,
}

/// `GET /api/lyrics/<slug>`.
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct Clips {
    lines: Vec<Clip>,
}

/// On the line of beats on which all songs stand.
#[derive(Debug, Clone, Deserialize)]
struct Clip {
    text: String,
    start: f64,
    end: f64,
}

impl Clips {
    /// The words of each song, or why this answer cannot be true.
    pub fn words(&self, starts: &Starts) -> Result<Words, &'static str> {
        let mut clips: Vec<&Clip> = self.lines.iter().collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        if clips.iter().any(|clip| clip.text.trim().is_empty()) {
            return Err("a word has no text");
        }
        let is_whole = clips.iter().all(|clip| clip.start < clip.end);
        let is_apart = |two: &[&Clip]| two[0].end <= two[1].start + TOUCHING;
        if !is_whole || !clips.windows(2).all(is_apart) {
            return Err("the words lie over each other");
        }
        let mut words = Words::new();
        for clip in clips {
            if let Some((song, start)) = starts.song_at(clip.start) {
                words.entry(song).or_default().push(Word {
                    text: clip.text.trim().into(),
                    beat: clip.start - start,
                    to: clip.end - start,
                });
            }
        }
        Ok(words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clips(list: &[(&str, f64, f64)]) -> Clips {
        let clip = |&(text, start, end): &(&str, f64, f64)| Clip {
            text: text.into(),
            start,
            end,
        };
        Clips {
            lines: list.iter().map(clip).collect(),
        }
    }

    fn starts() -> Starts {
        let entries = [("902 b", 200.0), ("MODE a", 100.0), ("901 a", 40.0)];
        Starts::new(entries.into_iter())
    }

    #[test]
    fn each_song_has_its_words_in_its_own_beats() {
        let list = [
            ("druhá", 201.0, 202.5),
            ("Prvé", 40.0, 41.0),
            // Before all songs, and in something that is no song.
            ("nič", 2.0, 3.0),
            ("nič", 120.0, 121.0),
            (" slovo ", 41.0, 41.5),
        ];
        let word = |text: &str, beat, to| Word {
            text: text.into(),
            beat,
            to,
        };
        let expected = [
            (901, vec![word("Prvé", 0.0, 1.0), word("slovo", 1.0, 1.5)]),
            (902, vec![word("druhá", 1.0, 2.5)]),
        ];
        assert_eq!(clips(&list).words(&starts()), Ok(expected.into()));
        assert_eq!(clips(&[]).words(&starts()), Ok(Words::new()));
    }

    #[test]
    fn an_answer_that_cannot_be_true_does_not_count() {
        let why = |list: &[(&str, f64, f64)]| clips(list).words(&starts()).err();
        let over = Some("the words lie over each other");
        assert_eq!(why(&[("a", 41.0, 42.0), ("b", 42.0, 43.0)]), None);
        assert_eq!(why(&[("a", 41.0, 42.0005), ("b", 42.0, 43.0)]), None);
        let made = [("a", 41.0, 42.0), (" ", 42.0, 43.0)];
        assert_eq!(why(&made), Some("a word has no text"));
        // Sixteen beats were put in before them, or taken away.
        let later = [("a", 41.0, 58.0), ("b", 42.0, 59.0)];
        assert_eq!(why(&later), over);
        assert_eq!(why(&[("a", 61.0, 46.0)]), over);
        assert_eq!(why(&[("a", 41.0, 41.0)]), over);
    }
}
