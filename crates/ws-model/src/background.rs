//! What is behind the texts: loops and drawings laid over each other.

use crate::live::Drawing;
use serde::Deserialize;

/// More lights than this over each other are one grey light.
const MOST: usize = 4;
/// A loop that becomes half as large again at every hit is more than anybody can look at.
const MOST_PULSE: f32 = 0.5;

/// A background of a song. Ableton starts it by its number.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Background {
    pub number: u16,
    /// From the lowest one up.
    pub loops: Vec<Light>,
    /// The colour scene of the lights of the hall that begins with it: the ID that the program of
    /// the lights gives it. Without one the lights stay as they are.
    pub lights: Option<String>,
}

/// One of the lights of a background.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "InFile")]
pub struct Light {
    pub what: What,
    pub over: Over,
    /// 1 is the whole of it, 0 is none.
    pub strength: f32,
    /// How much larger a loop is at a hit of the bass drum: 0.05 is a twentieth.
    pub pulse: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A video that begins again at its end, or a picture: the name of its file, wherever it is
    /// in the folders of the backgrounds.
    File(String),
    /// It is drawn anew for every picture.
    Live(Drawing),
}

/// A light as a song file has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InFile {
    file: Option<String>,
    live: Option<Drawing>,
    #[serde(default)]
    over: Over,
    #[serde(default = "whole")]
    strength: f32,
    #[serde(default)]
    pulse: f32,
}

/// What becomes of a background when its song gets quiet or is over: only its lowest light stays,
/// with one that moves when that is a photo, and it goes slowly. The theme says it once for all songs.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Calm {
    /// So much of its light stays, from 0 to 1.
    pub strength: f32,
    /// How fast it goes on, from 0, where it stands, to 1, as before.
    pub speed: f64,
    /// So many seconds it takes.
    pub seconds: f64,
}

impl Default for Calm {
    fn default() -> Calm {
        Calm {
            strength: 1.0,
            speed: 0.25,
            seconds: 4.0,
        }
    }
}

impl Calm {
    /// What stays of these lights: the lowest one, and with a photo the first one that moves.
    /// `is_photo` says it of a file.
    pub fn lights(&self, lights: &[Light], is_photo: impl Fn(&str) -> bool) -> Vec<Light> {
        let stays = |light: &Light| Light {
            strength: light.strength * self.strength,
            pulse: 0.0,
            ..light.clone()
        };
        let moves = |light: &&Light| light.file().is_none_or(|file| !is_photo(file));
        let Some(lowest) = lights.first() else {
            return Vec::new();
        };
        match lights.iter().find(moves) {
            // It looks the same the other way round, and only what lies on black can go over from
            // picture to picture as evenly as a slow loop has to.
            Some(moving) if moving != lowest => {
                let photo = Light {
                    over: moving.over,
                    ..stays(lowest)
                };
                vec![stays(moving), photo]
            }
            _ => vec![stays(lowest)],
        }
    }

    /// What is wrong with it.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        if !(0.0..=1.0).contains(&self.strength) {
            Some("`strength` is from 0 to 1")
        } else if !(0.0..=1.0).contains(&self.speed) {
            Some("`speed` is from 0 to 1")
        } else if !(0.0..=60.0).contains(&self.seconds) {
            Some("`seconds` is from 0 to 60")
        } else {
            None
        }
    }
}

impl TryFrom<InFile> for Light {
    type Error = &'static str;

    fn try_from(one: InFile) -> Result<Light, &'static str> {
        let what = match (one.file, one.live) {
            (Some(file), None) => What::File(file),
            (None, Some(drawing)) => What::Live(drawing),
            _ => return Err("it needs either `file` or `live`"),
        };
        Ok(Light {
            what,
            over: one.over,
            strength: one.strength,
            pulse: one.pulse,
        })
    }
}

fn whole() -> f32 {
    1.0
}

/// How a light comes to what is under it. Under the lowest one it is dark.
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
        // Which scenes there are is known only beside the lights.
        if let Some(scene) = &self.lights
            && (scene.is_empty() || scene.contains(|c: char| c.is_whitespace() || c.is_control()))
        {
            return Some(format!("{scene:?} is not the ID of a colour scene"));
        }
        self.loops.iter().find_map(Light::problem)
    }
}

impl Light {
    /// The name of its file, if it comes from one.
    pub fn file(&self) -> Option<&str> {
        match &self.what {
            What::File(file) => Some(file),
            What::Live(_) => None,
        }
    }

    /// What a person reads about it.
    pub fn name(&self) -> &str {
        match &self.what {
            What::File(file) => file,
            What::Live(drawing) => drawing.label(),
        }
    }

    fn problem(&self) -> Option<String> {
        // A song file comes from an AI as well: it must not lead out of the folders.
        if let Some(file) = self.file()
            && (file.trim().is_empty() || file.contains(['/', '\\', ':']))
        {
            return Some(format!("{file:?} is not the name of a file"));
        }
        let (name, strength, pulse) = (self.name(), self.strength, self.pulse);
        if !(0.0..=1.0).contains(&strength) {
            return Some(format!(
                "the strength {strength} of {name:?} is not from 0 to 1"
            ));
        }
        if !(0.0..=MOST_PULSE).contains(&pulse) {
            return Some(format!(
                "the pulse {pulse} of {name:?} is not from 0 to {MOST_PULSE}"
            ));
        }
        (pulse > 0.0 && self.file().is_none())
            .then(|| format!("{name:?} answers the drums by itself, a pulse is for a file"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_calm_is_the_lowest_light_alone_and_darker() {
        let light = |file: &str, strength| Light {
            what: What::File(file.into()),
            over: Over::Screen,
            strength,
            pulse: 0.1,
        };
        let calm = Calm {
            strength: 0.5,
            ..Calm::default()
        };
        let lowest = Light {
            strength: 0.4,
            pulse: 0.0,
            ..light("a", 0.0)
        };
        let moves = |_: &str| false;
        let all = [light("a", 0.8), light("b", 1.0)];
        assert_eq!(calm.lights(&all, moves), [lowest]);
        assert_eq!(calm.lights(&[], moves), []);
    }

    /// Calm is slow, it does not stand (owner, 27.12.2026).
    #[test]
    fn with_a_photo_something_still_moves_when_it_is_calm() {
        let light = |what, over, strength| Light {
            what,
            over,
            strength,
            pulse: 0.0,
        };
        let file = |name: &str, over, strength| light(What::File(name.into()), over, strength);
        let photo = |over| file("photo 1", over, 0.8);
        let other = file("photo 2", Over::Add, 0.3);
        let stays = |all: &[Light]| Calm::default().lights(all, |name| name.starts_with("photo"));
        for over in [Over::Add, Over::Screen] {
            let rain = file("rain", over, 0.5);
            let all = [photo(Over::Add), other.clone(), rain.clone(), rain.clone()];
            assert_eq!(stays(&all), [rain, photo(over)]);
            let waves = light(What::Live(Drawing::Waves), over, 0.4);
            let all = [photo(Over::Screen), waves.clone()];
            assert_eq!(stays(&all), [waves, photo(over)]);
        }
        let photos = [photo(Over::Add), other];
        assert_eq!(stays(&photos), photos[..1], "nothing of it moves");
    }
}
