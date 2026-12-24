//! Which phrase is on at a time. The engine draws a [`Stage`]; who fills it is not its business:
//! today a [`Score`] that plays the song from start to end, later the notes from Ableton.

use crate::song::{Song, Track};

/// A phrase that is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    /// Position in the list of its track (not the phrase's number).
    pub phrase: usize,
    /// Since it began.
    pub seconds: f64,
    /// How much of it is there, from 0 to 1, on top of what its own motions say: less than 1
    /// while it makes room for another one.
    pub strength: f32,
    /// How much of its way out is done, from 0 to 1, when its motions that leave run now.
    pub leaving: Option<f64>,
    /// The passage of the song it began in, by its place in the list.
    pub part: Option<usize>,
}

impl Playing {
    /// Fully there.
    pub fn new(phrase: usize, seconds: f64) -> Playing {
        Playing {
            phrase,
            seconds,
            strength: 1.0,
            leaving: None,
            part: None,
        }
    }
}

/// What is on, by track: `[main, second]`.
pub type Stage = [Option<Playing>; 2];

/// The song played by itself: the phrases of each track one after another, over and over.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// The end of each phrase in seconds, by track.
    ends: [Vec<f64>; 2],
    length: f64,
}

impl Score {
    pub fn straight(song: &Song) -> Score {
        let ends = Track::ALL.map(|track| {
            song.track(track)
                .iter()
                .scan(0.0, |end, phrase| {
                    *end += phrase.seconds_alone(song.bpm);
                    Some(*end)
                })
                .collect::<Vec<f64>>()
        });
        let length = ends
            .iter()
            .filter_map(|track| track.last())
            .fold(0.0, |a: f64, b| a.max(*b));
        Score { ends, length }
    }

    /// Seconds until it starts again; 0 for a song without phrases.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// What is on `seconds` after the start.
    pub fn stage_at(&self, seconds: f64) -> Stage {
        if self.length <= 0.0 {
            return [None, None];
        }
        let now = seconds.rem_euclid(self.length);
        [0, 1].map(|track: usize| {
            let ends = &self.ends[track];
            let phrase = ends.iter().position(|end| now < *end)?;
            let start = if phrase == 0 { 0.0 } else { ends[phrase - 1] };
            Some(Playing::new(phrase, now - start))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(phrases: &str) -> Score {
        let song = Song::from_toml(&format!("number = 1\ntitle = \"x\"\nbpm = 60\n{phrases}"));
        Score::straight(&song.unwrap())
    }

    const TWO_AND_ONE: &str = r#"
        [[main]]
        number = 3
        text = "a"
        beats = 2
        [[main]]
        number = 4
        text = "b"
        [[second]]
        number = 1
        text = "c"
        beats = 5
    "#;

    #[test]
    fn phrases_follow_each_other_on_each_track() {
        let score = score(TWO_AND_ONE);
        assert_eq!(score.length(), 10.0, "2 beats and the default 8");
        let on = |phrase, seconds| Some(Playing::new(phrase, seconds));
        assert_eq!(score.stage_at(0.0), [on(0, 0.0), on(0, 0.0)]);
        assert_eq!(score.stage_at(1.5), [on(0, 1.5), on(0, 1.5)]);
        assert_eq!(score.stage_at(2.0), [on(1, 0.0), on(0, 2.0)]);
        assert_eq!(
            score.stage_at(5.0),
            [on(1, 3.0), None],
            "the second track is over"
        );
    }

    #[test]
    fn the_song_starts_again_after_its_end() {
        let score = score(TWO_AND_ONE);
        assert_eq!(score.stage_at(10.0), score.stage_at(0.0));
        assert_eq!(score.stage_at(23.0), score.stage_at(3.0));
    }

    #[test]
    fn a_song_without_phrases_shows_nothing() {
        let score = score("");
        assert_eq!(score.length(), 0.0);
        assert_eq!(score.stage_at(5.0), [None, None]);
    }
}
