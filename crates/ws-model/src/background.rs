//! What is behind the texts: loops laid over each other.

use serde::Deserialize;

/// More loops than this over each other are one grey light.
const MOST: usize = 4;

/// A background of a song. Ableton starts it by its number.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Background {
    pub number: u16,
    /// From the lowest one up.
    pub loops: Vec<Loop>,
}

/// A video that begins again at its end, or a picture.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loop {
    /// The name of its file, wherever it is in the folders of the backgrounds.
    pub file: String,
    #[serde(default)]
    pub over: Over,
    /// 1 is the whole light of the loop, 0 is none.
    #[serde(default = "whole")]
    pub strength: f32,
}

fn whole() -> f32 {
    1.0
}

/// How the light of a loop comes to what is under it. Under the lowest one it is dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Over {
    /// It is added: bright and hard, two lights together are white.
    #[default]
    Add,
    /// It fills what is still dark, so bright places stay as they are.
    Screen,
}

impl Background {
    /// Without a number: what is wrong with this one.
    pub fn problem(&self) -> Option<String> {
        if self.number == 0 {
            // The first note asks for 1.
            return Some("the numbers begin with 1".into());
        }
        if !(1..=MOST).contains(&self.loops.len()) {
            return Some(format!("it needs one to {MOST} loops"));
        }
        self.loops.iter().find_map(Loop::problem)
    }
}

impl Loop {
    fn problem(&self) -> Option<String> {
        let Loop { file, strength, .. } = self;
        // A song file comes from an AI as well: it must not lead out of the folders.
        if file.trim().is_empty() || file.contains(['/', '\\', ':']) {
            return Some(format!("{file:?} is not the name of a file"));
        }
        let is_light = (0.0..=1.0).contains(strength);
        (!is_light).then(|| format!("the strength {strength} of {file:?} is not from 0 to 1"))
    }
}

/// What is wrong with the backgrounds of a song.
pub(crate) fn problem(all: &[Background]) -> Option<String> {
    all.iter().enumerate().find_map(|(i, one)| {
        let twice = all[..i].iter().any(|other| other.number == one.number);
        let problem = if twice {
            Some("this number is used twice".into())
        } else {
            one.problem()
        };
        problem.map(|problem| format!("background {}: {problem}", one.number))
    })
}
