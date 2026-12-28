//! `[sound]` of `config.toml`, which both programs read.

use serde::{Deserialize, Serialize};

/// How many sets of ports there are for the Dante devices of one computer.
pub const SLOTS: u16 = 15;
/// The longest [`Settings::early_ms`].
pub const EARLIEST: u16 = 1_000;

/// The Dante device that receives the band.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Its name in the Dante network.
    pub device: String,
    /// The network card of the Dante network, by its name in the system or by its address.
    pub interface: String,
    /// The names of its receiving channels. What they receive is patched in Dante Controller.
    #[serde(default = "channels")]
    pub channels: Vec<String>,
    /// The names of the receiving channels for the band's own track. Where it has a sound the
    /// motions follow it, and else the channels above.
    #[serde(default)]
    pub own: Vec<String>,
    /// How much earlier that track comes than the band is heard, in milliseconds. The motions wait
    /// for so long. Without it they come together.
    #[serde(default)]
    pub early_ms: Option<u16>,
    /// The names of more receiving channels, for the real sound of the songs. Nothing moves by them;
    /// they are only recorded, when somebody wants it.
    #[serde(default)]
    pub record: Vec<String>,
    /// The samples a second of the Dante network.
    #[serde(default = "rate")]
    pub rate: u32,
    /// Which set of ports it has, when that is agreed with the other Dante devices of the
    /// computer. Without it the first free one.
    #[serde(default)]
    pub slot: Option<u16>,
}

fn channels() -> Vec<String> {
    ["L", "R"].map(String::from).into()
}

fn rate() -> u32 {
    96_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_and_a_network_card_are_enough() {
        let least = "device = \"wall\"\ninterface = \"Dante\"";
        let settings: Settings = toml::from_str(least).unwrap();
        let expected = Settings {
            device: "wall".into(),
            interface: "Dante".into(),
            channels: vec!["L".into(), "R".into()],
            own: Vec::new(),
            early_ms: None,
            record: Vec::new(),
            rate: 96_000,
            slot: None,
        };
        assert_eq!(settings, expected);
        let all = format!(
            "{least}\nchannels = [\"a\"]\nrecord = [\"b\"]\nrate = 48000\nslot = 3\nown = [\"c\"]\n\
             early_ms = 177"
        );
        let settings: Settings = toml::from_str(&all).unwrap();
        assert_eq!((settings.rate, settings.slot), (48_000, Some(3)));
        assert_eq!(settings.early_ms, Some(177));
        assert_eq!(
            [settings.channels, settings.record, settings.own],
            ["a", "b", "c"].map(|name| vec![name.to_string()])
        );
        for wrong in [
            "device = \"wall\"",
            "interface = \"x\"",
            &format!("{least}\nname = 1"),
        ] {
            assert!(toml::from_str::<Settings>(wrong).is_err(), "{wrong}");
        }
    }
}
