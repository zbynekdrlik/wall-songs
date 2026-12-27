//! Motions with a name: made once and used by many phrases. The nearest one counts: that of the
//! song, then that of the event, then the one that comes with wall-songs.

use crate::lane::{At, Delay, Lane, Property};
use crate::moves::{Blocks, Frame, Kind};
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
    /// What it looks like and what it is good for, for the one who writes songs.
    pub about: String,
    /// What the page calls it where a person changes a phrase; its own name without one.
    pub label: String,
    /// What a person sees, in the words of the page; `about` without it.
    pub says: String,
    pub feel: Option<Feel>,
    /// For one that reaches its place and stays there: its keys look like those of an arrival.
    pub when: Option<Kind>,
    pub whole: Vec<Lane>,
    pub words: Vec<Lane>,
    pub letters: Vec<Lane>,
}

impl Motion {
    /// Something in it goes in the moment it is sung.
    pub fn is_sung(&self) -> bool {
        let lanes = [&self.whole, &self.words, &self.letters];
        lanes
            .into_iter()
            .flatten()
            .any(|lane| lane.parts.delay == Delay::Sung)
    }
}

/// The feeling that a motion gives to the words. It is what a person chooses by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Feel {
    Calm,
    Joyful,
    Strong,
    /// It tears or breaks something.
    Hard,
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

impl Uses {
    /// One of them moves the text with the band. What a phrase has of its own does not count:
    /// whoever writes it wants exactly that.
    pub(crate) fn jump(&self, library: &Library, bpm: f64) -> bool {
        self.0.iter().any(|used| {
            let Ok(motion) = library.find(&used.name) else {
                return false;
            };
            let mut lanes = [&motion.whole, &motion.words, &motion.letters]
                .into_iter()
                .flatten();
            let jumps =
                |lane: &Lane| !used.without.contains(&lane.set) && lane.jumps(bpm, used.speed);
            used.strength != 0.0 && lanes.any(jumps)
        })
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

    /// Every motion with its name, by the alphabet.
    pub fn all(&self) -> impl Iterator<Item = (&str, &Motion)> {
        let motions = self.0.iter();
        motions.map(|(name, motion)| (name.as_str(), motion))
    }

    /// How a motion goes with the length of a phrase. `None` when it does nothing or is wrong.
    pub fn kind(&self, name: &str) -> Option<Kind> {
        /// A phrase in which everything has something to move and an end to leave with.
        const PHRASE: Frame = Frame {
            words: 3,
            letters: 12,
            bpm: 60.0,
            seconds: Some(16.0),
            sung: None,
        };
        if let Some(when) = self.find(name).ok()?.when {
            return Some(when);
        }
        let uses = Uses(vec![Use::of(name)]);
        let blocks = Blocks::new(&uses, self, &Lanes::default(), &PHRASE, 16.0);
        blocks.ok()?.named[0].map(|block| block.kind)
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
    use crate::look::Look;
    use crate::moves::{Frame, Moment, Moves, Sung};
    use crate::sound::Sound;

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
        let all = library.all().map(|(name, one)| (name, one.about.as_str()));
        let all: Vec<_> = all.collect();
        assert!(all.is_sorted(), "{all:?}");
        assert!(all.contains(&("fade", "event")) && all.contains(&("mine", "song")));
        let error = library.find("slma").unwrap_err();
        assert!(
            error.contains("\"slma\"") && error.contains("rise, "),
            "{error}"
        );
    }

    /// Why a letter cannot be read, from what moves the phrase, its word and itself.
    fn unreadable(looks: [Look; 3]) -> Option<String> {
        let [whole, word, letter] = looks;
        let paint = whole.paint.with(word.paint).with(letter.paint);
        let sum = |of: fn(&Look) -> f32| looks.iter().map(of).sum::<f32>();
        // The parts of a text move against each other; a whole one may be somewhere else.
        let apart = |axis: usize| word.place.shift[axis] + letter.place.shift[axis];
        let near = sum(|look| look.place.shift[2]);
        // A long text fills the wall but for a sixth, and its words stand close together.
        let wide = whole.place.scale / (1.0 - 0.128 * near);
        let own = word.place.scale * letter.place.scale;
        let scale: f32 = looks.iter().map(|look| look.place.scale).product();
        let covered = looks.iter().flat_map(|look| look.covered);
        let limits = [
            (
                "dark",
                paint.opacity * paint.fill.max(paint.outline),
                0.75,
                9.0,
            ),
            ("covered", covered.fold(0.0, f32::max), 0.0, 0.02),
            ("blurred", paint.blur, 0.0, 0.06),
            ("in strips", paint.strips, 0.0, 0.1),
            ("in two colours", paint.split, -0.1, 0.1),
            ("torn", paint.glitch.far, 0.0, 0.1),
            ("beside its place", apart(0), -0.35, 0.35),
            ("above its place", apart(1), -0.35, 0.35),
            ("beside the wall", whole.place.shift[0], -1.0, 1.0),
            ("above the wall", whole.place.shift[1], -1.0, 1.0),
            ("far or near", near, -1.5, 1.5),
            ("small", scale, 0.8, 9.0),
            ("wider than the wall", wide, 0.0, 1.19),
            ("into its neighbour", own, 0.0, 1.1),
            ("tilted", sum(|look| look.place.tilt), -35.0, 35.0),
            ("turned", sum(|look| look.place.turn), -35.0, 35.0),
            ("rolled", sum(|look| look.place.roll), -35.0, 35.0),
            (
                "too close or wide",
                sum(|look| look.place.spacing),
                -0.1,
                0.05,
            ),
        ];
        limits
            .into_iter()
            .find(|(_, value, least, most)| !(*least..=*most).contains(value))
            .map(|(what, value, ..)| format!("{what} ({value})"))
    }

    /// What is wrong with a text that moves like this: it can be read 0.4 seconds after it came,
    /// and from then on.
    fn unreadable_for(uses: &Uses) -> Vec<String> {
        /// Seconds from the note of a phrase until all of it can be read.
        const SOON: f64 = 0.4;
        /// Pictures at 60 a second that may be torn on purpose while it is on.
        const TORN: u32 = 12;
        let loud = Sound {
            low: 1.0,
            mid: 1.0,
            high: 1.0,
            level: 1.0,
            mood: 1.0,
            ..Sound::SILENCE
        };
        let mut problems = Vec::new();
        // What goes with the singing is there 0.4 seconds after its word was sung.
        let at_once = Sung {
            words: vec![0.0; 8],
            letters: vec![0.0; 40],
        };
        for (bpm, sound) in [60.0, 90.0, 140.0]
            .into_iter()
            .flat_map(|bpm| [(bpm, Sound::SILENCE), (bpm, loud)])
        {
            let frame = Frame {
                words: 8,
                letters: 40,
                bpm,
                seconds: Some(8.0),
                sung: Some(at_once.clone()),
            };
            let moves = Moves::new(uses, &Library::shipped(), &Lanes::default(), &frame).unwrap();
            let problem = |picture: u32| {
                let moment = Moment {
                    seconds: SOON + f64::from(picture) / 60.0,
                    sound,
                    leaving: None,
                };
                let whole = moves.whole(&moment);
                (0..frame.letters).find_map(|letter| {
                    let word = moves.word(letter * frame.words / frame.letters, &moment);
                    unreadable([whole, word, moves.letter(letter, &moment)])
                })
            };
            if let Some(problem) = problem(0) {
                problems.push(format!("at {bpm}: {problem} after {SOON} s"));
                continue;
            }
            let mut torn = 0;
            for picture in 1..300 {
                let problem = problem(picture);
                torn = if problem.is_some() { torn + 1 } else { 0 };
                if let Some(problem) = problem.filter(|_| torn > TORN) {
                    problems.push(format!("at {bpm}: {problem} for too long"));
                    break;
                }
            }
        }
        problems
    }

    #[test]
    fn every_shipped_motion_can_be_read_soon_and_stays_so() {
        for name in Library::shipped().0.keys() {
            let problems = unreadable_for(&Uses(vec![Use::of(name)]));
            assert!(problems.is_empty(), "{name}: {problems:#?}");
        }
    }

    #[test]
    fn every_shipped_type_can_be_read_soon_and_stays_so() {
        let theme = include_str!("../../../assets/sample/theme.toml");
        for one in crate::Theme::from_toml(theme).unwrap().types {
            let problems = unreadable_for(&one.motion);
            assert!(problems.is_empty(), "{}: {problems:#?}", one.name);
        }
    }

    #[test]
    fn every_shipped_motion_does_something_and_says_what() {
        let library = Library::shipped();
        for (name, motion) in &library.0 {
            assert!(motion.about.len() > 20, "{name}");
            let begins = match motion.about.split(' ').next().unwrap() {
                "Comes:" => Kind::Comes,
                "Leaves:" => Kind::Leaves,
                _ => Kind::Lasts,
            };
            assert_eq!(library.kind(name), Some(begins), "{name}");
            // The page has them in the words of the owner.
            assert!(
                motion.says.ends_with('.') && motion.feel.is_some(),
                "{name}"
            );
            let label = &motion.label;
            let same = library.all().filter(|(_, one)| one.label == *label);
            assert!(!label.is_empty() && same.count() == 1, "{name}: {label:?}");
            assert_eq!(motion.is_sung(), name.starts_with("sung-"), "{name}");
            let lanes = motion.whole.len() + motion.words.len() + motion.letters.len();
            assert!(lanes > 0, "{name}");
        }
    }
}
