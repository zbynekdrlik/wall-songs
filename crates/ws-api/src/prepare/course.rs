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
    /// This computer can find in a recording when the texts are sung ([`super::sung`]).
    #[serde(default)]
    pub listens: bool,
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
    /// The moment of beat 0, in microseconds since 1970. It names this time for
    /// `GET /api/prepare/songs/<number>/heard?zero=<zero>`: what the hall heard from `from` to
    /// `to`, as a WAV file in which a player can jump.
    pub zero: u64,
    /// Beats a minute, as it was played.
    pub bpm: f64,
    /// From this beat to that one.
    pub from: f64,
    pub to: f64,
    /// What the notes of Ableton began. The band stops and jumps while it tries a song: what it
    /// did not play this time is from the newest time before.
    pub course: Course,
    /// The beats of which the notes are known, from one to the other.
    pub parts: Vec<(f64, f64)>,
    /// How loud the hall was from `from` to `to`, in equal parts from 0 to 255. Empty without a
    /// recording of the band.
    pub wave: Vec<u8>,
    /// There is a recording, but the hall heard other music then.
    #[serde(default)]
    pub foreign: bool,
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
    fn a_hall_with_other_music_is_told() {
        let heard = Heard {
            foreign: true,
            ..Heard::default()
        };
        let json = serde_json::to_string(&heard).unwrap();
        assert!(json.ends_with(r#""wave":[],"foreign":true}"#), "{json}");
        assert_eq!(serde_json::from_str::<Heard>(&json).unwrap(), heard);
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
