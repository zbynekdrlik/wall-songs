//! The texts of a song timed by the singing in its recording. It takes minutes, and there is one
//! such work at a time: whoever asked comes back for the answer.

use super::Track;
use super::course::Course;
use serde::{Deserialize, Serialize};

/// `POST /api/prepare/songs/<number>/sung` begins it and answers with a [`Sung`], `GET` says how
/// far it is, `null` when nobody asked about this song, and `DELETE` ends it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ask {
    /// Which time that the song was played, by the moment of its beat 0.
    pub zero: u64,
    /// What is on the timeline now: which text comes after which, and about when.
    pub course: Course,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sung {
    /// So much of the song was listened to, from 0 to 1.
    Heard(f64),
    Timed(Timed),
    Failed(Why),
}

/// The course with its texts where they are sung.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Timed {
    pub course: Course,
    /// The texts that were not heard well enough, by their beats in this course. They stayed
    /// where they were, or as near as the others let them.
    pub unsure: Vec<(Track, f64)>,
    /// The phrases of which it is known now when each word is sung.
    #[serde(default)]
    pub words: Vec<Words>,
}

/// When the words of a phrase are sung.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Words {
    pub track: Track,
    pub number: u16,
    /// In beats from the start of the phrase.
    pub sung: Vec<f64>,
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    /// The files of the network are not on this computer.
    Network,
    /// The band plays, and then the whole computer is there for the wall.
    Playing,
    /// There is nothing to listen for: no text of the course is in the recording.
    Texts,
    /// No text was heard well enough: there is hardly any singing in the recording.
    Silent,
    /// The texts do not fit into the recording in this order.
    Order,
    /// The log of the service says it.
    Broken,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_are_written_like_this() {
        let timed = Timed {
            course: Course {
                main: vec![(1.5, 2)],
                ..Course::default()
            },
            unsure: vec![(Track::Main, 1.5)],
            words: vec![Words {
                sung: vec![0.5],
                ..Words::default()
            }],
        };
        for (answer, json) in [
            (Sung::Heard(0.25), r#"{"heard":0.25}"#),
            (
                Sung::Timed(timed),
                concat!(
                    r#"{"timed":{"course":{"main":[[1.5,2]],"second":[],"background":[]},"#,
                    r#""unsure":[["main",1.5]],"words":[{"track":"main","number":0,"sung":[0.5]}]}}"#
                ),
            ),
            (Sung::Failed(Why::Playing), r#"{"failed":"playing"}"#),
        ] {
            assert_eq!(serde_json::to_string(&answer).unwrap(), json);
            assert_eq!(serde_json::from_str::<Sung>(json).unwrap(), answer);
        }
    }
}
