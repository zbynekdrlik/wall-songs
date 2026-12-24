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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Wall {
    /// What somebody chose. It lasts over a restart.
    pub wish: Show,
    /// Wished for wall-songs, but its streams have not gone out for long enough without a break.
    pub waits: bool,
    /// Where the two sources point now. `None` while the program that makes them does not run or
    /// cannot make them.
    pub shows: Option<Show>,
    /// Whether pictures of both streams of each program come, so that nobody taps a dark wall or a
    /// picture that stands still; `None` when nobody can say.
    pub resolume: Option<bool>,
    pub ours: Option<bool>,
    /// The wall takes Resolume itself and not the switch, because Resolume has a name that the
    /// switch needs.
    pub direct: bool,
    /// How many programs take the texts and what is behind them from there.
    pub receivers: [u32; 2],
    /// Why there are no sources.
    pub error: Option<String>,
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
