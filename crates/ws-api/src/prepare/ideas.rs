//! `POST /api/prepare/songs/<number>/ideas`: a person says how something in a song should feel, and
//! an AI makes drafts of it. A draft is only an offer: it is looked at and saved like a change by
//! hand.

use super::course::Step;
use super::{Background, Change, Draft, Lit, OwnLook, Part, Track};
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
    #[serde(default)]
    pub about: About,
    /// How it should feel, in the words of the person.
    pub words: String,
}

/// What a wish is about: `{"phrases":[["main",3]]}`, `"look"`, `{"background":2}` or `"dynamics"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum About {
    /// The motions of these phrases; without any those of the whole song.
    Phrases(Vec<(Track, u16)>),
    /// The look of the letters in the whole song.
    Look,
    /// The background with this number, or a new one.
    Background(Option<u16>),
    /// How the backgrounds go with the whole song, from its beginning to its end. That is one
    /// draft, not three.
    Dynamics,
}

impl Default for About {
    fn default() -> About {
        About::Phrases(Vec::new())
    }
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
    pub made: Made,
}

/// What a draft puts into the song, as the page would save it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Made {
    /// Only motions.
    Motions(Vec<Change>),
    Look(OwnLook),
    /// All lights of the background.
    Background(Vec<Lit>),
    Dynamics(Dynamics),
}

/// All backgrounds of a song and when each of them begins, and the passages in which its texts
/// move otherwise.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Dynamics {
    pub backgrounds: Vec<Background>,
    pub steps: Vec<Step>,
    pub parts: Vec<Part>,
}

impl Default for Made {
    fn default() -> Made {
        Made::Motions(Vec::new())
    }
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
