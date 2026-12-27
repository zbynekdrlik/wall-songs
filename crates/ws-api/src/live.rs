//! The page `/live`: every message of `GET /api/live/ws` is a [`Live`], and a [`Tap`] goes back
//! with `POST /api/live/tap`.

use serde::{Deserialize, Serialize};

/// Where a song has its text from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The phrases of its file, started by Ableton or by a tap.
    Notes,
    /// The slides of Presenter.
    Presenter,
}

/// Who chose the type of animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChosenBy {
    /// Nobody: it is as the song file or the theme says.
    #[default]
    Nobody,
    /// The operator, for all songs.
    All,
    /// The operator, for this song.
    Song,
}

/// A phrase or a slide of a song.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// A phrase of the main track, by its number.
    Main(u16),
    /// A phrase of the second track.
    Second(u16),
    /// A slide, by its id in Presenter.
    Slide(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub place: Place,
    pub text: String,
}

/// Everything the page needs. It comes at once and then at every change.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Live {
    pub version: String,
    /// The song that is on, as the taps name it; `None` until somebody names one.
    pub song: Option<String>,
    pub title: Option<String>,
    pub source: Option<Source>,
    /// The song has its text from both sources, so the operator can choose.
    pub both: bool,
    /// Its phrases or slides in their order.
    pub lines: Vec<Line>,
    /// Which of them are on the wall.
    pub on: Vec<usize>,
    /// The one after the last that was asked for.
    pub next: Option<usize>,
    /// The text is turned off.
    pub hidden: bool,
    pub black: bool,
    /// The types of animation by their names.
    pub types: Vec<String>,
    /// That of the song that is on; of the songs of Presenter in general when this one has none.
    /// `None` when its file has a motion of its own.
    pub kind: Option<String>,
    pub chosen_by: ChosenBy,
    /// The event theme as its file says it, for showing the types.
    pub theme: String,
    /// Why there is no text, when something is wrong.
    pub problem: Option<String>,
    /// Width and height of the part of the picture that the wall shows.
    pub wall: [u32; 2],
}

/// What the operator did. What belongs to a song names it: another one can come between the look
/// and the tap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tap {
    Line {
        song: String,
        place: Place,
    },
    Source {
        song: String,
        source: Source,
    },
    /// Turns the text off, or on again.
    Hide(bool),
    Black(bool),
    /// The type for one song or for all; without a name it is again as it was prepared.
    Type {
        song: Option<String>,
        name: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_is_short_json() {
        let song = || "163".to_string();
        for (tap, json) in [
            (
                Tap::Line {
                    song: song(),
                    place: Place::Main(3),
                },
                r#"{"line":{"song":"163","place":{"main":3}}}"#,
            ),
            (
                Tap::Source {
                    song: song(),
                    source: Source::Presenter,
                },
                r#"{"source":{"song":"163","source":"presenter"}}"#,
            ),
            (Tap::Hide(true), r#"{"hide":true}"#),
            (
                Tap::Type {
                    song: None,
                    name: Some("Silno".into()),
                },
                r#"{"type":{"song":null,"name":"Silno"}}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&tap).unwrap(), json);
            assert_eq!(serde_json::from_str::<Tap>(json).unwrap(), tap);
        }
    }
}
