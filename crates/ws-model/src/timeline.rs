//! The motion of a phrase: lanes, each moving one property of the whole phrase, of its words or
//! of its letters. A lane is driven by keys in time or by the sound.

use crate::sound::{Band, Sound};
use serde::Deserialize;

/// A point in time measured from the start of the phrase.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    /// On the beat of the song: moves with the tempo.
    Beat(f64),
    /// An exact time.
    Second(f64),
}

impl At {
    /// Seconds from the start of the phrase, in a song of `bpm` beats a minute.
    pub fn seconds(self, bpm: f64) -> f64 {
        match self {
            At::Beat(beats) => beats * 60.0 / bpm,
            At::Second(seconds) => seconds,
        }
    }

    fn is_finite(self) -> bool {
        let (At::Beat(value) | At::Second(value)) = self;
        value.is_finite()
    }
}

/// How a value travels to a key from the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    #[default]
    Linear,
    /// Starts slowly and hits the key at full speed: a landing.
    In,
    /// Starts fast and settles.
    Out,
    /// Starts and ends slowly.
    Smooth,
}

impl Ease {
    /// The part of the way done at the part `t` of the time; both go from 0 to 1.
    pub fn at(self, t: f32) -> f32 {
        match self {
            Ease::Linear => t,
            Ease::In => t * t * t,
            Ease::Out => 1.0 - (1.0 - t).powi(3),
            Ease::Smooth => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// A value at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(try_from = "KeyFile")]
pub struct Key {
    pub at: At,
    pub to: f32,
    pub ease: Ease,
}

/// A key as it is written: `{ beat = 1, to = 1, ease = "in" }` or `{ second = 0.2, to = 1 }`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    beat: Option<f64>,
    second: Option<f64>,
    to: f32,
    #[serde(default)]
    ease: Ease,
}

impl TryFrom<KeyFile> for Key {
    type Error = &'static str;

    fn try_from(file: KeyFile) -> Result<Key, Self::Error> {
        let at = match (file.beat, file.second) {
            (Some(beat), None) => At::Beat(beat),
            (None, Some(second)) => At::Second(second),
            _ => return Err("a key needs either `beat` or `second`"),
        };
        Ok(Key {
            at,
            to: file.to,
            ease: file.ease,
        })
    }
}

/// What a lane moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Property {
    /// 0 = not visible, 1 = fully visible.
    Opacity,
    /// 1 = the size the style gives.
    Scale,
    /// The strength of the light around the letters, 0 = none.
    Glow,
}

/// What gives a lane its value.
#[derive(Debug, Clone, PartialEq)]
pub enum Drive {
    Keys(Vec<Key>),
    /// Follows the sound: `quiet` in silence, `loud` at full strength.
    Sound {
        band: Band,
        quiet: f32,
        loud: f32,
    },
}

/// Which words or letters a lane moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    /// All of them; each next one starts later by `each`.
    All { each: At },
    /// Only one, counted from 0 here and from 1 in the file.
    One(usize),
}

impl Part {
    pub const TOGETHER: Part = Part::All {
        each: At::Second(0.0),
    };
}

/// One property of one part of the phrase, moving in time or with the sound.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "LaneFile")]
pub struct Lane {
    pub set: Property,
    pub part: Part,
    pub drive: Drive,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneFile {
    set: Property,
    only: Option<usize>,
    each: Option<At>,
    keys: Option<Vec<Key>>,
    sound: Option<Band>,
    quiet: Option<f32>,
    loud: Option<f32>,
}

impl TryFrom<LaneFile> for Lane {
    type Error = &'static str;

    fn try_from(file: LaneFile) -> Result<Lane, Self::Error> {
        let part = match (file.only, file.each) {
            (Some(_), Some(_)) => return Err("a lane has either `only` or `each`, not both"),
            (Some(0), None) => return Err("`only` counts from 1"),
            (Some(n), None) => Part::One(n - 1),
            (None, Some(each)) => Part::All { each },
            (None, None) => Part::TOGETHER,
        };
        let drive = match (file.keys, file.sound, file.quiet, file.loud) {
            (Some(keys), None, None, None) => Drive::Keys(keys),
            (None, Some(band), Some(quiet), Some(loud)) => Drive::Sound { band, quiet, loud },
            _ => return Err("a lane needs either `keys`, or `sound` with `quiet` and `loud`"),
        };
        Ok(Lane {
            set: file.set,
            part,
            drive,
        })
    }
}

/// Everything a lane may depend on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// Since the phrase began.
    pub seconds: f64,
    pub bpm: f64,
    pub sound: Sound,
}

/// Where the lanes of one part (phrase, word or letter) stand at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub opacity: f32,
    pub scale: f32,
    pub glow: f32,
}

impl Look {
    /// A part no lane touches.
    pub const PLAIN: Look = Look {
        opacity: 1.0,
        scale: 1.0,
        glow: 0.0,
    };

    /// The look of the part number `index` under `lanes`. Lanes of the same property add up:
    /// opacity and scale multiply, glow is a sum.
    pub fn of(lanes: &[Lane], index: usize, moment: &Moment) -> Look {
        let mut look = Look::PLAIN;
        for lane in lanes {
            let Some(value) = lane.value(index, moment) else {
                continue;
            };
            match lane.set {
                Property::Opacity => look.opacity *= value.clamp(0.0, 1.0),
                Property::Scale => look.scale *= value.max(0.0),
                Property::Glow => look.glow += value.max(0.0),
            }
        }
        look
    }
}

impl Lane {
    /// The value for the part number `index`, or `None` when the lane does not touch it.
    fn value(&self, index: usize, moment: &Moment) -> Option<f32> {
        let delay = match self.part {
            Part::All { each } => each.seconds(moment.bpm) * index as f64,
            Part::One(only) if only == index => 0.0,
            Part::One(_) => return None,
        };
        Some(match &self.drive {
            Drive::Keys(keys) => value_at(keys, moment.seconds - delay, moment.bpm)?,
            Drive::Sound { band, quiet, loud } => quiet + (loud - quiet) * moment.sound.band(*band),
        })
    }

    /// Why this lane cannot be used on a phrase with `parts` words or letters, if it cannot.
    pub(crate) fn problem(&self, parts: usize, bpm: f64) -> Option<String> {
        match self.part {
            Part::One(only) if only >= parts => {
                return Some(format!("`only = {}`, but there are {parts}", only + 1));
            }
            Part::All { each } if !each.is_finite() || each.seconds(bpm) < 0.0 => {
                return Some("`each` must be zero or more".into());
            }
            _ => {}
        }
        match &self.drive {
            Drive::Sound { quiet, loud, .. } => (!quiet.is_finite() || !loud.is_finite())
                .then(|| "`quiet` and `loud` must be numbers".into()),
            Drive::Keys(keys) if keys.is_empty() => Some("`keys` is empty".into()),
            Drive::Keys(keys) => {
                if keys.iter().any(|k| !k.at.is_finite() || !k.to.is_finite()) {
                    return Some("a key is not a number".into());
                }
                keys.windows(2)
                    .any(|pair| pair[1].at.seconds(bpm) < pair[0].at.seconds(bpm))
                    .then(|| "the keys do not go forward in time".into())
            }
        }
    }
}

/// Before the first key its value holds, after the last key the last one.
fn value_at(keys: &[Key], seconds: f64, bpm: f64) -> Option<f32> {
    let next = keys.iter().position(|k| k.at.seconds(bpm) > seconds);
    let (from, to) = match next {
        Some(0) => return Some(keys[0].to),
        Some(n) => (&keys[n - 1], &keys[n]),
        None => return keys.last().map(|k| k.to),
    };
    let (start, end) = (from.at.seconds(bpm), to.at.seconds(bpm));
    let done = to.ease.at(((seconds - start) / (end - start)) as f32);
    Some(from.to + (to.to - from.to) * done)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BPM: f64 = 120.0; // one beat = half a second

    fn lane(text: &str) -> Lane {
        toml::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn refused(text: &str) -> String {
        toml::from_str::<Lane>(text).unwrap_err().to_string()
    }

    fn at(seconds: f64) -> Moment {
        Moment {
            seconds,
            bpm: BPM,
            sound: Sound::SILENCE,
        }
    }

    #[test]
    fn a_beat_follows_the_tempo_and_a_second_does_not() {
        assert_eq!(At::Beat(3.0).seconds(120.0), 1.5);
        assert_eq!(At::Beat(3.0).seconds(60.0), 3.0);
        assert_eq!(At::Second(0.2).seconds(60.0), 0.2);
    }

    #[test]
    fn every_ease_goes_from_zero_to_one() {
        for ease in [Ease::Linear, Ease::In, Ease::Out, Ease::Smooth] {
            assert_eq!(ease.at(0.0), 0.0, "{ease:?}");
            assert_eq!(ease.at(1.0), 1.0, "{ease:?}");
        }
        assert_eq!(Ease::Linear.at(0.25), 0.25);
        assert_eq!(Ease::In.at(0.5), 0.125);
        assert_eq!(Ease::Out.at(0.5), 0.875);
        assert_eq!(Ease::Smooth.at(0.25), 0.15625);
    }

    #[test]
    fn a_fade_goes_from_key_to_key_and_holds_outside() {
        let fade = lane(
            r#"set = "opacity"
               keys = [{ beat = 1, to = 0 }, { beat = 3, to = 1 }]"#,
        );
        let opacity = |s: f64| Look::of(std::slice::from_ref(&fade), 0, &at(s)).opacity;
        assert_eq!(opacity(0.0), 0.0, "before the first key");
        assert_eq!(opacity(0.5), 0.0, "on the first key");
        assert_eq!(opacity(1.0), 0.5, "halfway, on beat 2");
        assert_eq!(opacity(1.5), 1.0, "on the last key");
        assert_eq!(opacity(9.0), 1.0, "after the last key");
    }

    #[test]
    fn a_landing_ends_exactly_on_the_beat_of_each_word() {
        let land = lane(
            r#"set = "scale"
               each = { beat = 1 }
               keys = [{ beat = 0.5, to = 3 }, { beat = 1, to = 1, ease = "in" }]"#,
        );
        let scale = |word: usize, s: f64| Look::of(std::slice::from_ref(&land), word, &at(s)).scale;
        for word in 0..4 {
            let beat = 0.5 * (word + 1) as f64;
            assert_eq!(scale(word, beat), 1.0, "word {word} on its beat");
            assert!(scale(word, beat - 0.02) > 1.05, "word {word} just before");
            assert_eq!(
                scale(word, beat - 0.25),
                3.0,
                "word {word} half a beat before"
            );
        }
        assert_eq!(
            scale(1, 0.875),
            3.0 - 2.0 * 0.125,
            "the middle of the way, eased"
        );
    }

    #[test]
    fn a_glow_follows_the_band_it_names() {
        let glow = lane("set = \"glow\"\nsound = \"low\"\nquiet = 0.2\nloud = 1.2");
        let with = |sound: Sound| {
            let moment = Moment { sound, ..at(7.0) };
            Look::of(std::slice::from_ref(&glow), 0, &moment).glow
        };
        assert_eq!(with(Sound::SILENCE), 0.2);
        let bass = Sound {
            low: 0.5,
            ..Sound::SILENCE
        };
        assert!((with(bass) - 0.7).abs() < 1e-6);
        let treble = Sound {
            high: 1.0,
            ..Sound::SILENCE
        };
        assert_eq!(with(treble), 0.2, "another band changes nothing");
    }

    #[test]
    fn a_lane_for_one_part_leaves_the_others_alone() {
        let only = lane("set = \"scale\"\nonly = 2\nkeys = [{ second = 0, to = 2 }]");
        let scale = |i: usize| Look::of(std::slice::from_ref(&only), i, &at(1.0)).scale;
        assert_eq!([scale(0), scale(1), scale(2)], [1.0, 2.0, 1.0]);
    }

    #[test]
    fn lanes_of_one_property_add_up() {
        let lanes = [
            lane("set = \"opacity\"\nkeys = [{ second = 0, to = 0.5 }]"),
            lane("set = \"opacity\"\nkeys = [{ second = 0, to = 0.5 }]"),
            lane("set = \"scale\"\nkeys = [{ second = 0, to = 2 }]"),
            lane("set = \"scale\"\nkeys = [{ second = 0, to = 3 }]"),
            lane("set = \"glow\"\nkeys = [{ second = 0, to = 1 }]"),
            lane("set = \"glow\"\nkeys = [{ second = 0, to = 0.5 }]"),
        ];
        let expected = Look {
            opacity: 0.25,
            scale: 6.0,
            glow: 1.5,
        };
        assert_eq!(Look::of(&lanes, 0, &at(0.0)), expected);
        assert_eq!(Look::of(&[], 0, &at(0.0)), Look::PLAIN);
    }

    #[test]
    fn values_that_make_no_sense_are_limited() {
        let lanes = [
            lane("set = \"opacity\"\nkeys = [{ second = 0, to = 1.5 }]"),
            lane("set = \"scale\"\nkeys = [{ second = 0, to = -1 }]"),
            lane("set = \"glow\"\nkeys = [{ second = 0, to = -1 }]"),
        ];
        let expected = Look {
            opacity: 1.0,
            scale: 0.0,
            glow: 0.0,
        };
        assert_eq!(Look::of(&lanes, 0, &at(0.0)), expected);
    }

    #[test]
    fn two_keys_at_one_time_are_a_jump() {
        let jump = lane(
            r#"set = "opacity"
               keys = [{ second = 0, to = 0 }, { second = 1, to = 0 }, { second = 1, to = 1 }]"#,
        );
        assert_eq!(jump.problem(1, 60.0), None);
        let opacity = |s: f64| Look::of(std::slice::from_ref(&jump), 0, &at(s)).opacity;
        assert_eq!(opacity(0.999), 0.0);
        assert_eq!(opacity(1.0), 1.0);
    }

    #[test]
    fn a_lane_written_wrong_is_refused_with_a_reason() {
        let keys = "keys = [{ beat = 0, to = 1 }]";
        assert!(refused("set = \"glow\"").contains("either `keys`"));
        assert!(refused("set = \"glow\"\nsound = \"low\"\nquiet = 0").contains("either `keys`"));
        assert!(refused(&format!("set = \"glow\"\nsound = \"low\"\n{keys}")).contains("either"));
        assert!(refused(&format!("set = \"glow\"\nonly = 0\n{keys}")).contains("from 1"));
        let both = format!("set = \"glow\"\nonly = 1\neach = {{ beat = 1 }}\n{keys}");
        assert!(refused(&both).contains("not both"));
        assert!(refused(&format!("set = \"glow\"\nstep = 1\n{keys}")).contains("step"));
        assert!(refused("set = \"glow\"\nkeys = [{ to = 1 }]").contains("`beat` or `second`"));
        let two = "set = \"glow\"\nkeys = [{ beat = 1, second = 1, to = 1 }]";
        assert!(refused(two).contains("`beat` or `second`"));
    }

    #[test]
    fn a_lane_that_cannot_work_on_the_phrase_is_named() {
        let ok = lane("set = \"glow\"\nonly = 3\nkeys = [{ beat = 0, to = 1 }]");
        assert_eq!(ok.problem(3, BPM), None);
        assert!(ok.problem(2, BPM).unwrap().contains("only = 3"));

        let back = "set = \"glow\"\nkeys = [{ beat = 1, to = 1 }, { second = 0.4, to = 0 }]";
        assert!(lane(back).problem(1, 120.0).unwrap().contains("forward"));
        assert_eq!(
            lane(back).problem(1, 240.0),
            None,
            "beat 1 is at 0.25 s there"
        );

        let empty = lane("set = \"glow\"\nkeys = []");
        assert!(empty.problem(1, BPM).unwrap().contains("empty"));
        let early = lane("set = \"glow\"\neach = { beat = -1 }\nkeys = [{ beat = 0, to = 1 }]");
        assert!(early.problem(1, BPM).unwrap().contains("each"));
        for odd in [
            "set = \"glow\"\nkeys = [{ beat = nan, to = 1 }]",
            "set = \"glow\"\nkeys = [{ beat = 0, to = inf }]",
            "set = \"glow\"\nsound = \"mid\"\nquiet = nan\nloud = 1",
            "set = \"glow\"\nsound = \"mid\"\nquiet = 0\nloud = inf",
        ] {
            assert!(lane(odd).problem(1, BPM).is_some(), "{odd}");
        }
        let sound = lane("set = \"glow\"\nsound = \"mid\"\nquiet = 0\nloud = 1");
        assert_eq!(sound.problem(1, BPM), None);
    }
}
