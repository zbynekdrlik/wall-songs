//! What the service and `wall-songs-switch` tell each other. The switch opens one WebSocket to
//! the service at [`PATH`]. When either program dies the other one learns it at once from the
//! connection; one that only hangs is found by its silence.

use serde::{Deserialize, Serialize};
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
    /// The two that the wall takes, whichever program is on it.
    pub texts: String,
    pub background: String,
    /// The two of Resolume.
    pub resolume_texts: String,
    pub resolume_background: String,
}

impl Default for Sources {
    fn default() -> Sources {
        Sources {
            texts: "WALL TXT".into(),
            background: "WALL BG".into(),
            resolume_texts: "Arena - TXT".into(),
            resolume_background: "Arena - BG".into(),
        }
    }
}

/// From the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub show: Show,
}

/// From the switch.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Told {
    /// `None` when there are no sources.
    pub shows: Option<Show>,
    /// How many programs take the texts and what is behind them.
    pub receivers: [u32; 2],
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
}
