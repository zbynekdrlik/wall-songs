//! The pages `/prepare` and `/prepare/<number>`: the songs, one song with its phrases, and the
//! changes that a person makes by hand. A change is looked at first ([`Question`]) and saved later
//! ([`Draft`]). All times are in beats of the song.

pub mod takes;

use crate::{Event, Readiness};
use serde::{Deserialize, Serialize};

/// The most letters of one phrase. The time to place them grows much faster than their number,
/// so a mistake in a text could keep the PC of the wall busy for minutes. A song has 100.
pub const LETTERS: usize = 500;

/// The header of a refusal when a change is possible only in the song file itself. It carries
/// the [`Spot`].
pub const ELSEWHERE: &str = "x-only-in-the-file";

/// What cannot be changed on the page: `{"phrase":["main",3]}` or `"backgrounds"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spot {
    Phrase(Track, u16),
    Backgrounds,
}

/// `GET /api/prepare/songs`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Songs {
    /// wall-songs is off: nobody asks AbleSet and Presenter, and how ready the songs are is not
    /// known.
    #[serde(default)]
    pub off: bool,
    pub event: Event,
    /// Every song file, those of the event as well, by the number of the song.
    pub files: Vec<File>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub number: u16,
    /// `None` when the file cannot be read.
    pub title: Option<String>,
    pub readiness: Readiness,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    #[default]
    Main,
    Second,
}

/// `GET /api/prepare/songs/<number>`, and the answer to a saved change.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Song {
    pub number: u16,
    pub title: String,
    /// Beats a minute, as its file says.
    pub bpm: f64,
    /// Another text of the file is another version.
    pub version: String,
    /// An older version is kept.
    pub has_before: bool,
    /// In the order of the file, the main track first.
    pub phrases: Vec<Phrase>,
    /// What a phrase can use, by the alphabet.
    pub motions: Vec<Motion>,
    /// In the order of the file.
    pub backgrounds: Vec<Background>,
}

/// What is behind the texts from the note of Ableton with its number on.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Background {
    pub number: u16,
    /// From the lowest one up.
    pub loops: Vec<Lit>,
}

/// A loop in a background.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Lit {
    pub file: String,
    pub over: Over,
    /// From 0 to 1.
    pub strength: f32,
}

/// How the light of a loop comes to what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Over {
    #[default]
    Add,
    /// It fills only what is dark.
    Screen,
}

/// `GET /api/prepare/loops`: the files that a background can be made of.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Loops {
    /// By the alphabet.
    pub files: Vec<LoopFile>,
    /// So many of them nobody has looked at yet; more is known of them in a moment.
    pub unseen: usize,
    /// The folders that cannot be read, or why there are none.
    pub errors: Vec<String>,
}

/// A loop or a photo. Its small picture is at `GET /api/prepare/loops/<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LoopFile {
    pub name: String,
    /// Another file with the name has another one. `None` until somebody has looked at it, and
    /// so long it has no picture.
    pub version: Option<String>,
    /// What its name says about it.
    pub pace: Option<Pace>,
    pub shade: Option<Shade>,
    /// Why it cannot be used.
    pub trouble: Option<String>,
}

/// How much moves in a loop, as those who make them say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Subtle,
    Slow,
    Medium,
    Fast,
    Hyper,
}

/// The colour that most of the light has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shade {
    Red,
    Gold,
    Green,
    Blue,
    Violet,
    Pink,
    /// Several of them.
    Many,
    /// White or grey.
    None,
}

/// A motion with a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motion {
    pub name: String,
    /// What a person calls it.
    pub label: String,
    /// What it looks like.
    pub about: String,
    /// `None` when its file does not say it.
    pub feel: Option<Feel>,
    /// `None` when it does nothing.
    pub kind: Option<Kind>,
}

/// The feeling that a motion gives to the words, from the softest to the hardest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Feel {
    Calm,
    Joyful,
    Strong,
    Hard,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Phrase {
    pub track: Track,
    pub number: u16,
    pub text: String,
    /// How long it stays; without it the next phrase of its track ends it.
    pub beats: Option<f64>,
    /// Its motions are those of the song or of the event. A change here is for this phrase alone.
    pub usual: bool,
    pub motion: Vec<Used>,
    pub shape: Shape,
}

/// A named motion in the list of a phrase.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Used {
    /// Its place in the list as the file has it; `None` for a new one. What the page does not
    /// know about the use of a motion stays as it is there.
    pub was: Option<usize>,
    pub name: String,
    pub strength: f32,
    pub speed: f64,
    pub delay: f64,
}

/// A phrase on the timeline.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Shape {
    /// How long the phrase is on, also when nothing says it.
    pub length: f64,
    /// One for each motion, in their order. `None` when the motion does nothing in this phrase,
    /// as one that leaves when the phrase has no `beats`.
    pub blocks: Vec<Option<Block>>,
    /// The lanes that only this phrase has, all together.
    pub own: Option<Block>,
}

/// When a motion works, from the start of the phrase.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub from: f64,
    pub to: f64,
    pub kind: Kind,
    /// Its `delay` changes something.
    pub shifts: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// It does its work once and is done.
    Comes,
    /// It goes on to the end of the phrase.
    Lasts,
    /// It is counted from the end of the phrase.
    Leaves,
}

/// What is different in one phrase. What is not named stays as it is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    pub track: Track,
    pub number: u16,
    pub text: Option<String>,
    pub beats: Option<f64>,
    /// The whole list: those that were there in their order, then the new ones.
    pub motion: Option<Vec<Used>>,
}

/// Changes of a song. `PUT /api/prepare/songs/<number>` saves them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Draft {
    /// The version of the file that is on the page.
    pub version: String,
    /// The changes are for the version before that one.
    #[serde(default)]
    pub before: bool,
    #[serde(default)]
    pub changes: Vec<Change>,
    /// All backgrounds of the song when one of them is different.
    #[serde(default)]
    pub backgrounds: Option<Vec<Background>>,
}

/// How a phrase would be with changes that are not saved: `POST …/look`, `POST …/film` and
/// `POST …/sound`, which is what the film of the same question sounds like.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Question {
    #[serde(flatten)]
    pub draft: Draft,
    pub track: Track,
    pub number: u16,
    /// What is behind it in the film; nothing is black. The body of `POST /api/prepare/film`, the
    /// film of a background alone, is the same list.
    #[serde(default)]
    pub behind: Vec<Lit>,
    /// Where it was played, by [`takes::Take::at`]: the film is drawn with the real sound of that
    /// place. Without it a drum is made up.
    #[serde(default)]
    pub take: Option<u64>,
}

/// The answer to `POST …/look`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Looked {
    pub shape: Shape,
    /// What is done differently than the song asks.
    pub notes: Vec<String>,
}

/// The answer to `POST …/film` is one JPEG with all the pictures of the film in reading order.
/// These are the names of its headers.
pub mod film {
    /// How many pictures there are.
    pub const COUNT: &str = "x-film-count";
    /// How many stand next to each other.
    pub const COLUMNS: &str = "x-film-columns";
    pub const WIDTH: &str = "x-film-width";
    pub const HEIGHT: &str = "x-film-height";
    /// How many are shown in a second.
    pub const RATE: &str = "x-film-rate";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_person_changes_is_short_on_the_wire() {
        let change = r#"{"version":"a1","changes":[{"track":"second","number":3,"beats":6}],
                         "track":"second","number":3}"#;
        let question: Question = serde_json::from_str(change).unwrap();
        let expected = Question {
            draft: Draft {
                version: "a1".into(),
                before: false,
                changes: vec![Change {
                    track: Track::Second,
                    number: 3,
                    beats: Some(6.0),
                    ..Change::default()
                }],
                backgrounds: None,
            },
            track: Track::Second,
            number: 3,
            behind: Vec::new(),
            take: None,
        };
        assert_eq!(question, expected);
        let json = serde_json::to_string(&expected).unwrap();
        assert_eq!(serde_json::from_str::<Question>(&json).unwrap(), expected);
        let spots = [Spot::Phrase(Track::Main, 3), Spot::Backgrounds];
        let json = serde_json::to_string(&spots).unwrap();
        assert_eq!(json, r#"[{"phrase":["main",3]},"backgrounds"]"#);
        assert_eq!(serde_json::from_str::<[Spot; 2]>(&json).unwrap(), spots);
        // Without the version nobody knows what is changed.
        assert!(serde_json::from_str::<Draft>("{\"changes\":[]}").is_err());
    }
}
