//! Where the phrases of a song are in the recordings of the band. The film of a phrase is drawn
//! with the real sound of one of these places, and the page plays that sound with it.

use super::Track;
use serde::{Deserialize, Serialize};

/// The header of a film, and of a refusal of `POST …/sound`, when the place that the question
/// names cannot be heard. It carries the [`Lack`].
pub const LACK: &str = "x-sound-lack";

/// `GET /api/prepare/songs/<number>/takes`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Takes {
    /// Every phrase of the file, in its order, the main track first.
    pub phrases: Vec<Taken>,
}

/// Where one phrase is in the newest recording in which its song was played.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Taken {
    pub track: Track,
    pub number: u16,
    /// In the order in which they were played.
    pub places: Vec<Take>,
    /// Why there are none.
    pub lack: Option<Lack>,
}

/// A place at which a phrase began.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Take {
    /// When that was, in microseconds since 1970. A question names the place by it.
    pub at: u64,
    /// Seconds of the song up to there.
    pub second: f64,
    /// How much faster the song was played than its file says.
    pub faster: f64,
    /// It is in a passage of the song, which has motions of its own.
    pub passage: bool,
}

/// Why there is no real sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lack {
    /// The song is in no recording, or nobody knows it: its notes are gone.
    Song,
    /// The hall heard other music while the band played it in Ableton.
    Foreign,
    /// The song is in one, but this phrase of it is not.
    Phrase,
    /// The phrase had other words then.
    Words,
    /// Nothing was played.
    Silence,
    /// The recording does not go on for as long as the film, or not yet.
    End,
    /// The files cannot be used; the log of the service says why.
    Files,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_and_what_is_lacking_are_written_like_this() {
        let takes = Takes {
            phrases: vec![
                Taken {
                    track: Track::Main,
                    number: 3,
                    places: vec![Take {
                        at: 1_798_000_000_000_042,
                        second: 257.5,
                        faster: 1.0,
                        passage: true,
                    }],
                    lack: None,
                },
                Taken {
                    track: Track::Second,
                    number: 1,
                    places: Vec::new(),
                    lack: Some(Lack::Words),
                },
            ],
        };
        let json = serde_json::to_string(&takes).unwrap();
        let expected = concat!(
            r#"{"phrases":[{"track":"main","number":3,"places":[{"at":1798000000000042,"#,
            r#""second":257.5,"faster":1.0,"passage":true}],"lack":null},"#,
            r#"{"track":"second","number":1,"places":[],"lack":"words"}]}"#
        );
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<Takes>(&json).unwrap(), takes);
    }
}
