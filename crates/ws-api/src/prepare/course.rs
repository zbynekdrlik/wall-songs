//! The course of a song: at which beat each phrase and each background begins, and what is known
//! of the song from AbleSet and from the last time it was played.

use serde::{Deserialize, Serialize};

/// The beat and the number of what begins there. The number 0 takes a phrase away.
pub type Step = (f64, u16);

/// Each list goes up. An empty course means that the notes of Ableton lead the song.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Course {
    pub main: Vec<Step>,
    pub second: Vec<Step>,
    pub background: Vec<Step>,
}

impl Course {
    pub fn is_empty(&self) -> bool {
        self.main.is_empty() && self.second.is_empty() && self.background.is_empty()
    }
}

/// `GET /api/prepare/songs/<number>/course`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Known {
    /// The verses and choruses, as AbleSet has them; none when the song is not in the event.
    pub passages: Vec<Passage>,
    /// `None` when the song was not played in the last 30 days.
    pub heard: Option<Heard>,
}

/// A part of the song. It goes up to the next one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Passage {
    pub name: String,
    pub beat: f64,
}

/// The newest time that the song was played as a whole, or as much of it as there is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Heard {
    /// The moment of beat 0, in microseconds since 1970.
    pub zero: u64,
    /// Beats a minute, as it was played.
    pub bpm: f64,
    /// From this beat to that one.
    pub from: f64,
    pub to: f64,
    /// What the notes of Ableton began.
    pub course: Course,
    /// How loud the hall was from `from` to `to`, in equal parts from 0 to 255. Empty without a
    /// recording.
    pub wave: Vec<u8>,
}

/// The most seconds of one [`Listen`].
pub const PIECE: f64 = 20.0;

/// `POST /api/prepare/songs/<number>/listen`: what the hall heard from a beat of [`Heard`] on, as
/// a WAV file like that of a film.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Listen {
    /// The [`Heard::zero`] that the page knows: the song may have been played again since.
    pub zero: u64,
    pub beat: f64,
    /// At most [`PIECE`].
    pub seconds: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_is_written_like_this() {
        let course = Course {
            main: vec![(0.0, 1), (12.5, 0)],
            second: Vec::new(),
            background: vec![(0.25, 2)],
        };
        let json = serde_json::to_string(&course).unwrap();
        let expected = r#"{"main":[[0.0,1],[12.5,0]],"second":[],"background":[[0.25,2]]}"#;
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<Course>(&json).unwrap(), course);
        assert_eq!(
            serde_json::from_str::<Course>("{}").unwrap(),
            Course::default()
        );
    }

    #[test]
    fn a_course_with_anything_in_it_is_not_empty() {
        assert!(Course::default().is_empty());
        let step = vec![(1.0, 1)];
        let with = |main: &[Step], second: &[Step], background: &[Step]| Course {
            main: main.to_vec(),
            second: second.to_vec(),
            background: background.to_vec(),
        };
        assert!(!with(&step, &[], &[]).is_empty());
        assert!(!with(&[], &step, &[]).is_empty());
        assert!(!with(&[], &[], &step).is_empty());
    }
}
