//! The colours of the lights in the hall. A background of a song can name a colour scene, and the
//! lights go over to it together with the picture. The scenes belong to the people at the lights.

use serde::{Deserialize, Serialize};

/// A colour scene, with colours of red, green and blue from 0 to 1.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene {
    /// This is what a background names.
    pub id: String,
    pub name: String,
    /// The whole stage.
    pub base: [f32; 3],
    /// The lights that stand out from it.
    pub effect: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Lights {
    /// The songs may change the lights. Somebody turns it off here, and that lasts over a restart.
    pub on: bool,
    /// The people at the lights let them; `None` while nobody knows.
    pub allowed: Option<bool>,
    /// The name of the scene that is on; `None` while it is none of the list, or nobody knows.
    pub scene: Option<String>,
    /// A song started it, and nobody has changed it by hand since.
    pub ours: bool,
    /// `None` until somebody gave the lights one, or while nobody knows.
    #[serde(default)]
    pub tempo: Option<LightsTempo>,
    /// The program of the lights is closed, so there is nothing to change. That is no trouble:
    /// it is open only when the hall needs its lights.
    #[serde(default)]
    pub closed: bool,
    /// Why the lights cannot be reached.
    pub error: Option<String>,
}

/// The tempo that the lights go by.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LightsTempo {
    /// Beats a minute.
    pub bpm: f64,
    /// A song gave it, and nobody has tapped another one since.
    pub ours: bool,
}

/// What somebody wants on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightsWish {
    pub on: bool,
}
