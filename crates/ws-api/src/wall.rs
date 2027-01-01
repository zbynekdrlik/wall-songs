//! Which program the wall shows. A program beside the service (`wall-songs-switch`) makes two NDI
//! sources without a picture of their own and points them to the streams of one or of the other.

use serde::{Deserialize, Serialize};

/// Whose streams are on the wall, the texts and what is behind them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Show {
    /// Also whenever wall-songs has nothing to show.
    #[default]
    Resolume,
    WallSongs,
}

/// How Resolume begins when somebody wants it and it is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Start {
    /// Somebody has to open it at the computer.
    #[default]
    ByHand,
    /// Whoever chooses it starts it.
    ByTap,
    /// Somebody has just done so.
    Now,
    /// The songs have none on this computer, so the wall is only for wall-songs.
    Never,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Wall {
    /// What somebody chose. It lasts over a restart.
    pub wish: Show,
    /// The wall does not have what somebody chose: wall-songs, whose streams have not gone out for
    /// long enough without a break, or a Resolume that sends nothing.
    pub waits: bool,
    /// Where the two sources point now. `None` while the program that makes them does not run or
    /// cannot make them.
    pub shows: Option<Show>,
    /// Whether pictures of both streams of each program come, so that nobody taps a dark wall or a
    /// picture that stands still; `None` when nobody can say.
    pub resolume: Option<bool>,
    pub ours: Option<bool>,
    pub start: Start,
    /// The wall takes another program and not the switch, because that one has a name that the
    /// switch needs. Where the songs have a Resolume, it is that.
    pub direct: bool,
    /// How many programs take the texts and what is behind them from there.
    pub receivers: [u32; 2],
    /// Why there are no sources.
    pub error: Option<String>,
    /// Resolume runs and Presenter does not write its texts into it, and why.
    pub textless: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_programs_have_their_names() {
        for (show, name) in [
            (Show::Resolume, "\"resolume\""),
            (Show::WallSongs, "\"wall-songs\""),
        ] {
            assert_eq!(serde_json::to_string(&show).unwrap(), name);
            assert_eq!(serde_json::from_str::<Show>(name).unwrap(), show);
        }
        assert_eq!(Show::default(), Show::Resolume, "nobody chose anything");
    }
}
