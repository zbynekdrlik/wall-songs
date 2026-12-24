//! `POST /api/prepare/songs/<number>/ideas`: a person says how some phrases should feel, and an AI
//! makes drafts of their motions. A draft is only an offer: it is looked at and saved like a change
//! by hand.

use super::{Change, Draft, Track};
use serde::{Deserialize, Serialize};

/// The most letters of a wish.
pub const WORDS: usize = 500;

/// The header of an answer without drafts. It carries [`Silent`].
pub const SILENT: &str = "x-ai-silent";

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Wish {
    /// What is changed on the page and not saved: the drafts go on from there.
    #[serde(flatten)]
    pub draft: Draft,
    /// The phrases it is about; without any the whole song.
    #[serde(default)]
    pub phrases: Vec<(Track, u16)>,
    /// How it should feel, in the words of the person.
    pub words: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ideas {
    pub ideas: Vec<Idea>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Idea {
    /// Two or three words.
    pub name: String,
    /// One sentence on what it does and why.
    pub why: String,
    /// Only motions, and each of them as the service would save it.
    pub changes: Vec<Change>,
}

/// Why there are no drafts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Silent {
    /// There is no key, or it does not count any more.
    Key,
    /// What was paid is used up.
    Credit,
    /// There are too many questions, or somebody else waits for drafts just now.
    Busy,
    /// The AI cannot be reached or does not work.
    Away,
    /// It has answered with nothing that this song can use.
    Nothing,
}
