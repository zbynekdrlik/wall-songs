//! What the service and `wall-songs-switch` tell each other. The switch opens one WebSocket to
//! the service at [`PATH`]. When either program dies the other one learns it at once from the
//! connection; one that only hangs is found by its silence.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use ws_api::Show;

pub const PATH: &str = "/api/wall/ws";
/// Both say everything again after this time, and at every change.
pub const EVERY: Duration = Duration::from_millis(500);
/// Who says nothing for so long is not there.
pub const SILENCE: Duration = Duration::from_secs(2);

/// `[wall]` of `config.toml`: the names of the sources, each as its program calls it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Sources {
    /// The two that the wall takes, whichever program is on it. They have the names that Resolume
    /// had before, so nothing that receives them has to be changed.
    pub texts: String,
    pub background: String,
    /// Whether the songs have a Resolume on this computer too. Only one Arena runs there, so not
    /// when it belongs to somebody else. Then the wall is only for wall-songs.
    pub resolume: bool,
    /// Its two: `Arena - ` and the name of the screen in its Advanced Output.
    pub resolume_texts: String,
    pub resolume_background: String,
    /// The program that opens Resolume, and what it is told. Without it somebody has to do that at
    /// the computer.
    pub start: Vec<String>,
}

impl Default for Sources {
    fn default() -> Sources {
        Sources {
            texts: "Arena - TXT".into(),
            background: "Arena - BG".into(),
            resolume: true,
            resolume_texts: "Arena - Resolume TXT".into(),
            resolume_background: "Arena - Resolume BG".into(),
            start: Vec::new(),
        }
    }
}

/// All that the switch has to know of a configuration, each time first the texts and then what is
/// behind them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Names {
    pub wall: [String; 2],
    pub resolume: [String; 2],
    pub ours: [String; 2],
    /// The songs have no Resolume on this computer, so nobody waits for one.
    #[serde(default)]
    pub alone: bool,
    /// The library of the NDI runtime when it is not where its installer puts it.
    pub runtime: Option<PathBuf>,
}

impl Names {
    pub fn of(&self, show: Show) -> &[String; 2] {
        match show {
            Show::Resolume => &self.resolume,
            Show::WallSongs => &self.ours,
        }
    }
}

impl Sources {
    /// `background` is `None` when wall-songs has no stream behind the texts: then that of
    /// Resolume stays.
    pub fn names(
        self,
        texts: String,
        background: Option<String>,
        runtime: Option<PathBuf>,
    ) -> Names {
        let background = background.unwrap_or_else(|| self.resolume_background.clone());
        Names {
            wall: [self.texts, self.background],
            resolume: [self.resolume_texts, self.resolume_background],
            ours: [texts, background],
            alone: !self.resolume,
            runtime,
        }
    }
}

/// From the service.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Order {
    pub show: Show,
    /// Those that the service works with: what somebody writes into the file counts for both
    /// programs at the same time. `None` when it knows of no sources, also because the file is
    /// broken.
    pub names: Option<Names>,
}

/// From the switch.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Told {
    /// `None` when there are no sources.
    pub shows: Option<Show>,
    /// How many programs take the texts and what is behind them.
    pub receivers: [u32; 2],
    /// Whether both streams of Resolume are there; `None` when nobody can say.
    pub resolume: Option<bool>,
    /// Another program sends under a name of the wall, mostly Resolume itself, so there are no
    /// sources of the switch.
    pub direct: bool,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_alone_is_enough_and_a_slip_is_refused() {
        let sources: Sources = toml::from_str("").unwrap();
        assert_eq!(sources, Sources::default());
        let text = "texts = \"A\"\nbackground = \"B\"\nresolume_texts = \"C\"\nresolume_background = \"D\"";
        let sources: Sources = toml::from_str(text).unwrap();
        let names = [
            sources.texts,
            sources.background,
            sources.resolume_texts,
            sources.resolume_background,
        ];
        assert_eq!(names, ["A", "B", "C", "D"]);
        assert!(toml::from_str::<Sources>("text = \"A\"").is_err());
    }

    #[test]
    fn without_a_stream_of_ours_that_of_resolume_stays_behind_the_texts() {
        let names = |behind: Option<&str>| {
            Sources::default().names("TXT".into(), behind.map(Into::into), None)
        };
        let both = names(Some("BG"));
        assert_eq!(both.wall, ["Arena - TXT", "Arena - BG"]);
        let resolume = ["Arena - Resolume TXT", "Arena - Resolume BG"];
        assert_eq!(both.of(Show::Resolume), &resolume);
        assert_eq!(both.of(Show::WallSongs), &["TXT", "BG"]);
        assert_eq!(names(None).of(Show::WallSongs), &["TXT", resolume[1]]);
        assert!(!both.alone);
        let alone: Sources = toml::from_str("resolume = false").unwrap();
        assert!(alone.names("TXT".into(), None, None).alone);
    }
}
