//! Motions with a name: made once and used by many phrases. The nearest one counts: that of the
//! song, then that of the event, then the one that comes with wall-songs.

use crate::lane::{At, Lane, Property};
use serde::de::value::MapAccessDeserializer;
use serde::{Deserialize, Deserializer};
use serde_untagged::UntaggedEnumVisitor;
use std::collections::BTreeMap;

/// The motions that come with wall-songs.
const SHIPPED: &str = include_str!("../../../assets/motions.toml");

/// The lanes of a phrase or of a named motion.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lanes {
    /// Move the phrase as one piece.
    pub whole: Vec<Lane>,
    /// Move each word around its own middle.
    pub words: Vec<Lane>,
    /// Move each letter around its own middle.
    pub letters: Vec<Lane>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    /// What it looks like and what it is good for, for the one who chooses.
    pub about: String,
    pub whole: Vec<Lane>,
    pub words: Vec<Lane>,
    pub letters: Vec<Lane>,
}

/// Motions by name, as one file defines them.
pub type Motions = BTreeMap<String, Motion>;

/// The use of a motion, with changes that work on every motion.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub name: String,
    /// How far everything goes: 0.5 = half as far. What makes the text visible stays.
    pub strength: f32,
    /// 2 = in half of the time.
    pub speed: f64,
    /// It starts this much later; the end of the phrase stays where it is.
    pub delay: At,
    /// Another disorder.
    pub seed: u32,
    /// Its lanes for these properties are left out, to write one's own.
    pub without: Vec<Property>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UseFile {
    #[serde(rename = "use")]
    name: String,
    #[serde(default = "one")]
    strength: f32,
    #[serde(default = "one")]
    speed: f64,
    #[serde(default = "at_once")]
    delay: At,
    #[serde(default)]
    seed: u32,
    #[serde(default)]
    without: Vec<Property>,
}

fn one<T: From<u8>>() -> T {
    T::from(1)
}

fn at_once() -> At {
    At::ZERO
}

impl Use {
    pub fn of(name: &str) -> Use {
        Use {
            name: name.into(),
            strength: 1.0,
            speed: 1.0,
            delay: At::ZERO,
            seed: 0,
            without: Vec::new(),
        }
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        if !(self.speed.is_finite() && self.speed > 0.0) {
            return Some("`speed` must be more than zero");
        }
        (!self.strength.is_finite()).then_some("`strength` must be a number")
    }
}

impl<'de> Deserialize<'de> for Use {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Use, D::Error> {
        UntaggedEnumVisitor::new()
            .expecting("the name of a motion or { use = \"name\", ... }")
            .string(|name| Ok(Use::of(name)))
            .map(|map| {
                let file = UseFile::deserialize(MapAccessDeserializer::new(map))?;
                Ok(Use {
                    name: file.name,
                    strength: file.strength,
                    speed: file.speed,
                    delay: file.delay,
                    seed: file.seed,
                    without: file.without,
                })
            })
            .deserialize(deserializer)
    }
}

/// `motion = "slam"`, `motion = { use = "slam", speed = 2 }` or a list of such.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Uses(pub Vec<Use>);

impl<'de> Deserialize<'de> for Uses {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Uses, D::Error> {
        UntaggedEnumVisitor::new()
            .expecting("the name of a motion, { use = \"name\", ... } or a list of them")
            .string(|name| Ok(Uses(vec![Use::of(name)])))
            .map(|map| Use::deserialize(MapAccessDeserializer::new(map)).map(|u| Uses(vec![u])))
            .seq(|list| list.deserialize().map(Uses))
            .deserialize(deserializer)
    }
}

/// The motions a song can use.
#[derive(Debug, Clone, PartialEq)]
pub struct Library(Motions);

impl Library {
    pub fn shipped() -> Library {
        Library(toml::from_str(SHIPPED).expect("a test reads the motions that are shipped"))
    }

    /// With the motions of the next nearer level, which replace those of the same name.
    pub fn with(mut self, nearer: &Motions) -> Library {
        let nearer = nearer.iter().map(|(name, m)| (name.clone(), m.clone()));
        self.0.extend(nearer);
        self
    }

    pub fn motions(&self) -> &Motions {
        &self.0
    }

    pub(crate) fn find(&self, name: &str) -> Result<&Motion, String> {
        self.0.get(name).ok_or_else(|| {
            let names: Vec<&str> = self.0.keys().map(String::as_str).collect();
            format!(
                "there is no motion {name:?}; there are {}",
                names.join(", ")
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct File {
        motion: Uses,
    }

    fn uses(text: &str) -> Result<Vec<Use>, String> {
        toml::from_str::<File>(text)
            .map(|file| file.motion.0)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn a_motion_is_used_by_its_name_or_with_changes() {
        assert_eq!(uses("motion = \"slam\""), Ok(vec![Use::of("slam")]));
        assert_eq!(uses("motion = []"), Ok(vec![]));
        let changed = Use {
            name: "slam".into(),
            strength: 0.5,
            speed: 2.0,
            delay: At::Beat(1.0),
            seed: 3,
            without: vec![Property::Glow],
        };
        let written = "{ use = \"slam\", strength = 0.5, speed = 2, delay = { beat = 1 }, \
                       seed = 3, without = [\"glow\"] }";
        assert_eq!(
            uses(&format!("motion = {written}")),
            Ok(vec![changed.clone()])
        );
        assert_eq!(
            uses(&format!(
                "motion = [\"land\", {written}, {{ use = \"leave\" }}]"
            )),
            Ok(vec![Use::of("land"), changed, Use::of("leave")])
        );
    }

    #[test]
    fn a_misspelt_change_is_told_by_name() {
        for (text, reason) in [
            ("motion = { use = \"slam\", sped = 2 }", "sped"),
            ("motion = [{ use = \"slam\", sped = 2 }]", "sped"),
            ("motion = { speed = 2 }", "use"),
            ("motion = 3", "the name of a motion"),
            ("motion = { use = \"slam\", without = [\"glwo\"] }", "glwo"),
        ] {
            let error = uses(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn a_change_that_stops_the_time_is_refused() {
        let with = |strength, speed| Use {
            strength,
            speed,
            ..Use::of("x")
        };
        assert_eq!(with(0.0, 0.1).problem(), None);
        assert_eq!(with(-1.0, 9.0).problem(), None);
        for speed in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(with(1.0, speed).problem().unwrap().contains("speed"));
        }
        assert!(with(f32::NAN, 1.0).problem().unwrap().contains("strength"));
    }

    #[test]
    fn the_nearest_motion_of_a_name_counts() {
        let level = |about: &str, names: &[&str]| -> Motions {
            let motion = Motion {
                about: about.into(),
                ..Motion::default()
            };
            names
                .iter()
                .map(|n| (n.to_string(), motion.clone()))
                .collect()
        };
        let library = Library::shipped()
            .with(&level("event", &["fade", "mine"]))
            .with(&level("song", &["mine"]));
        let about = |name: &str| library.find(name).unwrap().about.as_str();
        assert_eq!([about("fade"), about("mine")], ["event", "song"]);
        assert_ne!(about("slam"), "event");
        let error = library.find("slma").unwrap_err();
        assert!(
            error.contains("\"slma\"") && error.contains("rise, "),
            "{error}"
        );
    }

    #[test]
    fn every_shipped_motion_does_something_and_says_what() {
        for (name, motion) in Library::shipped().motions() {
            assert!(motion.about.len() > 20, "{name}");
            let lanes = motion.whole.len() + motion.words.len() + motion.letters.len();
            assert!(lanes > 0, "{name}");
        }
    }
}
