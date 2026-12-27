//! What a lane says: one property of the phrase, of its words or of its letters, and what moves
//! it. This is the part of the song file that a person and an AI write; [`crate::moves`] works
//! out what it means for one phrase.

use crate::ease::Ease;
use crate::sound::{Band, Drum};
use serde::de::value::MapAccessDeserializer;
use serde::{Deserialize, Deserializer, Serialize};
use serde_untagged::UntaggedEnumVisitor;

/// A length of time.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum At {
    /// In beats of the song: moves with the tempo.
    Beat(f64),
    /// An exact time.
    Second(f64),
}

impl At {
    pub const ZERO: At = At::Second(0.0);

    /// Seconds, in a song of `bpm` beats a minute.
    pub fn seconds(self, bpm: f64) -> f64 {
        match self {
            At::Beat(beats) => beats * 60.0 / bpm,
            At::Second(seconds) => seconds,
        }
    }

    /// Beats of such a song.
    pub fn beats(self, bpm: f64) -> f64 {
        match self {
            At::Beat(beats) => beats,
            At::Second(seconds) => seconds * bpm / 60.0,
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

/// What a lane moves. Lengths are in heights of a capital letter of the phrase, angles in
/// degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Property {
    /// To the right.
    X,
    /// Up.
    Y,
    /// Towards the viewer.
    Z,
    /// 1 = the size the style gives.
    Scale,
    /// More room between the letters; for the phrase and its words.
    Spacing,
    /// The top leans away.
    Tilt,
    /// Like a door: the right side goes away.
    Turn,
    /// Like a wheel, clockwise.
    Roll,
    /// 0 = not visible, 1 = fully visible.
    Opacity,
    /// How far the edges are blurred.
    Blur,
    /// How much is uncovered, from 0 to 1, beginning at the side `from`.
    Reveal,
    /// The strength of the light around the letters, 0 = none.
    Glow,
    /// 0 = the colour of the style, 1 = its second colour.
    Accent,
    /// The inside of the letters, 1 = full, 0 = empty.
    Fill,
    /// The line along the edge of the letters, 0 = none, 1 = full.
    Outline,
    /// 1 = the shadow of the style, 0 = none.
    Shadow,
    /// Every part flies its own way, this far.
    Scatter,
    /// Every part jumps about, at most this far.
    Shake,
    /// The picture is torn into slices, moved at most this far.
    Glitch,
    /// Red and blue go apart, this far.
    Split,
    /// Cut into horizontal strips: 0 = whole, 1 = nothing left.
    Strips,
    /// Sparks on the edges of the letters, from 0 to 1.
    Sparkles,
    /// A wave goes through the parts, this high.
    Wave,
}

/// What single properties need besides the value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detail {
    /// `reveal`: where it begins.
    pub from: Side,
    /// `scatter`, `shake`, `glitch`, `order = "random"`: another number, another disorder.
    pub seed: u32,
    /// `wave`: the time of one wave; `shake`, `glitch`: the time between two jumps.
    pub every: At,
    /// `wave`: the parts one wave is long. A negative one travels to the left.
    pub length: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
    /// To both sides at once.
    Middle,
}

/// What gives a lane its value.
#[derive(Debug, Clone, PartialEq)]
pub enum Drive {
    /// Keys from the start of the phrase, over and over when `repeat` is set.
    Keys { keys: Vec<Key>, repeat: Option<At> },
    /// Keys counted from the end of the phrase: `beat = 0` is the end, `beat = -1` one before.
    Leave(Vec<Key>),
    /// Follows the sound: `quiet` in silence, `loud` at full strength.
    Sound { band: Band, quiet: f32, loud: f32 },
    /// Keys from every hit of a drum, as large as the hit is strong.
    Hits { drum: Drum, keys: Vec<Key> },
}

/// Which words or letters a lane moves, and which of them first.
#[derive(Debug, Clone, PartialEq)]
pub struct Parts {
    /// Counted from 1, from the end with -1 for the last one. `None` = all.
    pub only: Option<Vec<i32>>,
    pub delay: Delay,
    pub order: Order,
}

/// How much later the next part starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Delay {
    Each(At),
    /// The time from the start of the first part to the start of the last one.
    Across(At),
    /// Each part starts when it is sung.
    Sung,
}

/// `each = { beat = 1 }` or `each = "sung"`.
enum Each {
    Length(At),
    Sung,
}

impl<'de> Deserialize<'de> for Each {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Each, D::Error> {
        UntaggedEnumVisitor::new()
            .expecting("a length of time or \"sung\"")
            .string(|word| match word {
                "sung" => Ok(Each::Sung),
                _ => Err(serde::de::Error::custom(format!(
                    "`each` is a length of time or \"sung\", not {word:?}"
                ))),
            })
            .map(|map| At::deserialize(MapAccessDeserializer::new(map)).map(Each::Length))
            .deserialize(deserializer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    #[default]
    First,
    Last,
    /// From the middle to both ends.
    Middle,
    /// From both ends to the middle.
    Ends,
    Random,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "LaneFile")]
pub struct Lane {
    pub set: Property,
    pub parts: Parts,
    pub drive: Drive,
    pub detail: Detail,
}

impl Lane {
    /// What comes again after fewer beats than this is felt as the beat, not as a slow swell.
    const BEATS: f64 = 8.0;

    /// It moves the text with the band: at a hit, with the loudness, or with the beat.
    pub(crate) fn jumps(&self, bpm: f64, speed: f64) -> bool {
        use Property::*;
        let moves = matches!(
            self.set,
            X | Y
                | Z
                | Scale
                | Spacing
                | Tilt
                | Turn
                | Roll
                | Scatter
                | Shake
                | Glitch
                | Split
                | Wave
        );
        moves && (self.is_with_the_band(bpm, speed) || self.is_a_hit_of_a_word())
    }

    /// Its light blinks: with the band, as sparks, or once, where an arrival hits.
    pub(crate) fn blinks(&self, bpm: f64, speed: f64) -> bool {
        use Property::*;
        match self.set {
            Sparkles => true,
            Glow | Accent => self.is_with_the_band(bpm, speed) || self.is_a_flash(),
            Opacity | Fill | Outline => self.is_with_the_band(bpm, speed),
            _ => false,
        }
    }

    fn is_with_the_band(&self, bpm: f64, speed: f64) -> bool {
        match &self.drive {
            Drive::Hits { .. } => true,
            // The mood is that of the last few seconds.
            Drive::Sound { band, .. } => *band != Band::Mood,
            Drive::Keys { repeat, .. } => {
                repeat.is_some_and(|repeat| repeat.beats(bpm) / speed < Lane::BEATS)
            }
            Drive::Leave(_) => false,
        }
    }

    /// Each word goes away and comes back when it is sung.
    fn is_a_hit_of_a_word(&self) -> bool {
        let Drive::Keys { keys, .. } = &self.drive else {
            return false;
        };
        let ends = |keys: &[Key]| Some((keys.first()?.to, keys.last()?.to));
        self.parts.delay == Delay::Sung && ends(keys).is_some_and(|(first, last)| first == last)
    }

    /// The light goes up and down again. One that only goes down is what a text is born from.
    fn is_a_flash(&self) -> bool {
        let Drive::Keys { keys, .. } = &self.drive else {
            return false;
        };
        let [first, .., last] = &keys[..] else {
            return false;
        };
        let most = keys.iter().map(|key| key.to).fold(f32::MIN, f32::max);
        most > first.to && most > last.to
    }
}

/// `only = 3`, or `only = [1, -1]`.
#[derive(Deserialize)]
#[serde(untagged)]
enum Only {
    One(i32),
    Some(Vec<i32>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneFile {
    set: Property,
    only: Option<Only>,
    each: Option<Each>,
    across: Option<At>,
    order: Option<Order>,
    keys: Option<Vec<Key>>,
    repeat: Option<At>,
    on: Option<Drum>,
    leave: Option<Vec<Key>>,
    sound: Option<Band>,
    quiet: Option<f32>,
    loud: Option<f32>,
    from: Option<Side>,
    seed: Option<u32>,
    every: Option<At>,
    length: Option<f32>,
}

impl TryFrom<LaneFile> for Lane {
    type Error = &'static str;

    fn try_from(file: LaneFile) -> Result<Lane, Self::Error> {
        let only = file.only.map(|only| match only {
            Only::One(part) => vec![part],
            Only::Some(parts) => parts,
        });
        if only.as_ref().is_some_and(|parts| parts.contains(&0)) {
            return Err("`only` counts from 1, or from -1 at the end");
        }
        let delayed = file.each.is_some() || file.across.is_some();
        let sung = matches!(file.each, Some(Each::Sung));
        if file.order.is_some() && (sung || !delayed) {
            return Err("`order` needs a length of time in `each` or `across`");
        }
        if sung && (file.keys.is_none() || file.on.is_some() || file.repeat.is_some()) {
            return Err("`each = \"sung\"` is for `keys` without `on` and `repeat`");
        }
        let delay = match (file.each, file.across) {
            (Some(_), Some(_)) => return Err("a lane has either `each` or `across`, not both"),
            (None, Some(across)) => Delay::Across(across),
            (Some(Each::Sung), None) => Delay::Sung,
            (Some(Each::Length(each)), None) => Delay::Each(each),
            (None, None) => Delay::Each(At::ZERO),
        };
        let order = file.order.unwrap_or_default();
        let drive = match (file.keys, file.leave, file.sound, file.quiet, file.loud) {
            (Some(keys), None, None, None, None) => match file.on {
                Some(drum) => Drive::Hits { drum, keys },
                None => Drive::Keys {
                    keys,
                    repeat: file.repeat,
                },
            },
            (None, Some(keys), None, None, None) => Drive::Leave(keys),
            (None, None, Some(band), Some(quiet), Some(loud)) => {
                if delayed {
                    return Err("`each` and `across` have no meaning with `sound`");
                }
                Drive::Sound { band, quiet, loud }
            }
            _ => return Err("a lane needs `keys`, `leave`, or `sound` with `quiet` and `loud`"),
        };
        if file.on.is_some() && !matches!(drive, Drive::Hits { .. }) {
            return Err("`on` is for `keys`, counted from the hit");
        }
        if file.repeat.is_some() && !matches!(drive, Drive::Keys { .. }) {
            return Err("`repeat` is for `keys` without `on`");
        }

        let set = file.set;
        if file.from.is_some() && set != Property::Reveal {
            return Err("`from` is for `reveal`");
        }
        if file.length.is_some() && set != Property::Wave {
            return Err("`length` is for `wave`");
        }
        let steps = matches!(set, Property::Shake | Property::Glitch);
        if file.every.is_some() && !(steps || set == Property::Wave) {
            return Err("`every` is for `wave`, `shake` and `glitch`; keys have `repeat`");
        }
        let random = steps || set == Property::Scatter || order == Order::Random;
        if file.seed.is_some() && !random {
            return Err("`seed` is for `scatter`, `shake`, `glitch` and `order = \"random\"`");
        }
        let usual = if steps { 0.125 } else { 2.0 };
        Ok(Lane {
            set,
            parts: Parts { only, delay, order },
            drive,
            detail: Detail {
                from: file.from.unwrap_or_default(),
                seed: file.seed.unwrap_or_default(),
                every: file.every.unwrap_or(At::Beat(usual)),
                length: file.length.unwrap_or(8.0),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: &str = "keys = [{ beat = 0, to = 1 }]";

    fn lane(text: &str) -> Lane {
        toml::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    #[test]
    fn a_beat_follows_the_tempo_and_a_second_does_not() {
        assert_eq!(At::Beat(3.0).seconds(120.0), 1.5);
        assert_eq!(At::Beat(3.0).seconds(60.0), 3.0);
        assert_eq!(At::Second(0.2).seconds(60.0), 0.2);
        assert_eq!(At::Second(1.5).beats(120.0), 3.0);
        assert_eq!(At::Second(1.5).beats(90.0), 2.25);
        assert_eq!(At::Beat(3.0).beats(120.0), 3.0);
    }

    #[test]
    fn what_is_not_written_has_a_usual_value() {
        let plain = lane(&format!("set = \"y\"\n{KEYS}"));
        let expected = Parts {
            only: None,
            delay: Delay::Each(At::ZERO),
            order: Order::First,
        };
        assert_eq!(plain.parts, expected);
        let every = |set: &str| lane(&format!("set = \"{set}\"\n{KEYS}")).detail.every;
        assert_eq!(every("wave"), At::Beat(2.0));
        assert_eq!(every("shake"), At::Beat(0.125));
        assert_eq!(every("glitch"), At::Beat(0.125));
        assert_eq!(plain.detail.from, Side::Left);
        assert_eq!((plain.detail.seed, plain.detail.length), (0, 8.0));
    }

    #[test]
    fn everything_that_can_be_written_is_read() {
        let sung = lane(&format!("set = \"x\"\neach = \"sung\"\n{KEYS}"));
        assert_eq!(sung.parts.delay, Delay::Sung);
        let each = lane(&format!("set = \"x\"\neach = {{ beat = 1 }}\n{KEYS}"));
        assert_eq!(each.parts.delay, Delay::Each(At::Beat(1.0)));
        let wave = lane(
            "set = \"wave\"\nsound = \"low\"\nquiet = 0\nloud = 0.5\nlength = -6\n\
             every = { second = 1 }",
        );
        assert_eq!(wave.detail.length, -6.0);
        assert_eq!(wave.detail.every, At::Second(1.0));
        let reveal = lane(&format!("set = \"reveal\"\nfrom = \"bottom\"\n{KEYS}"));
        assert_eq!(reveal.detail.from, Side::Bottom);
        let some = lane(&format!(
            "set = \"scatter\"\nseed = 7\nonly = [1, -1]\nacross = {{ beat = 2 }}\n\
             order = \"random\"\n{KEYS}"
        ));
        assert_eq!(some.parts.only, Some(vec![1, -1]));
        assert_eq!(some.parts.delay, Delay::Across(At::Beat(2.0)));
        assert_eq!((some.parts.order, some.detail.seed), (Order::Random, 7));
        let one = lane(&format!("set = \"x\"\nonly = 3\n{KEYS}"));
        assert_eq!(one.parts.only, Some(vec![3]));
        let random = "set = \"x\"\nseed = 2\norder = \"random\"\neach = { beat = 1 }";
        assert_eq!(lane(&format!("{random}\n{KEYS}")).detail.seed, 2);
        let glow = lane(&format!("set = \"glow\"\nrepeat = {{ beat = 1 }}\n{KEYS}"));
        let Drive::Keys { keys, repeat } = glow.drive else {
            panic!("{glow:?}");
        };
        assert_eq!((keys.len(), repeat), (1, Some(At::Beat(1.0))));
        let hits = lane(&format!("set = \"y\"\non = \"snare\"\n{KEYS}"));
        assert!(matches!(hits.drive, Drive::Hits { drum: Drum::Snare, keys } if keys.len() == 1));
        let leave = lane("set = \"opacity\"\nleave = [{ beat = -1, to = 1, ease = \"over\" }]");
        assert!(matches!(leave.drive, Drive::Leave(keys) if keys[0].ease == Ease::Over));
    }

    #[test]
    fn a_word_that_goes_and_comes_back_as_it_is_sung_jumps() {
        let jumps = |set: &str, each: &str, last: u8| {
            let keys = format!(
                "keys = [{{ second = 0, to = 1 }}, {{ second = 0.1, to = 2 }}, \
                 {{ second = 0.4, to = {last} }}]"
            );
            lane(&format!("set = \"{set}\"\neach = {each}\n{keys}")).jumps(120.0, 1.0)
        };
        assert!(jumps("scale", "\"sung\"", 1));
        assert!(!jumps("scale", "\"sung\"", 0), "it stays there");
        assert!(!jumps("scale", "{ beat = 1 }", 1), "only while it comes");
        assert!(!jumps("accent", "\"sung\"", 1), "it is light");
    }

    #[test]
    fn a_lane_written_wrong_is_refused_with_a_reason() {
        for (text, reason) in [
            ("", "a lane needs `keys`"),
            ("sound = \"low\"\nquiet = 0", "a lane needs `keys`"),
            (
                "sound = \"low\"\nquiet = 0\nloud = 1\nKEYS",
                "a lane needs `keys`",
            ),
            (
                "leave = [{ beat = 0, to = 1 }]\nKEYS",
                "a lane needs `keys`",
            ),
            ("only = 0\nKEYS", "from 1"),
            ("only = [2, 0]\nKEYS", "from 1"),
            (
                "each = { beat = 1 }\nacross = { beat = 1 }\nKEYS",
                "not both",
            ),
            ("order = \"last\"\nKEYS", "`order` needs"),
            ("each = \"sung\"\norder = \"last\"\nKEYS", "`order` needs"),
            ("each = \"song\"\nKEYS", "\"sung\", not \"song\""),
            ("each = 1\nKEYS", "a length of time or \"sung\""),
            (
                "each = \"sung\"\nleave = [{ beat = 0, to = 1 }]",
                "is for `keys` without",
            ),
            (
                "each = \"sung\"\non = \"kick\"\nKEYS",
                "is for `keys` without",
            ),
            (
                "each = \"sung\"\nrepeat = { beat = 1 }\nKEYS",
                "is for `keys` without",
            ),
            (
                "each = { beat = 1 }\nsound = \"low\"\nquiet = 0\nloud = 1",
                "no meaning",
            ),
            (
                "across = { beat = 1 }\nsound = \"low\"\nquiet = 0\nloud = 1",
                "no meaning",
            ),
            (
                "repeat = { beat = 1 }\nleave = [{ beat = 0, to = 1 }]",
                "`repeat` is for",
            ),
            ("on = \"kick\"\nrepeat = { beat = 1 }\nKEYS", "without `on`"),
            (
                "on = \"snare\"\nleave = [{ beat = 0, to = 1 }]",
                "`on` is for",
            ),
            (
                "on = \"snare\"\nsound = \"low\"\nquiet = 0\nloud = 1",
                "`on` is for",
            ),
            ("on = \"tom\"\nKEYS", "unknown variant `tom`"),
            ("from = \"left\"\nKEYS", "`from` is for"),
            ("length = 3\nKEYS", "`length` is for"),
            ("every = { beat = 1 }\nKEYS", "`every` is for"),
            ("seed = 1\nKEYS", "`seed` is for"),
            ("step = 1\nKEYS", "step"),
            ("keys = [{ to = 1 }]", "`beat` or `second`"),
            (
                "keys = [{ beat = 1, second = 1, to = 1 }]",
                "`beat` or `second`",
            ),
        ] {
            let text = format!("set = \"glow\"\n{}", text.replace("KEYS", KEYS));
            let error = toml::from_str::<Lane>(&text).unwrap_err().to_string();
            assert!(error.contains(reason), "{text}\n{error}");
        }
    }
}
