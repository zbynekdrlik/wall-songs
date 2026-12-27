//! The lanes of one phrase made ready to be asked: named motions and own lanes together, every
//! time in seconds, and the start of every part worked out. After this a picture costs only a
//! look at the keys.

use crate::ease::Ease;
use crate::lane::{At, Delay, Drive, Key, Lane, Order, Property};
use crate::look::{Look, Shape, Spot};
use crate::motion::{Lanes, Library, Use, Uses};
use crate::random::noise;
use crate::sound::{Band, Drum, Hit, Sound};

mod blocks;
pub use blocks::{Block, Blocks, Kind};

/// How long a text takes to leave when something else takes its place.
pub const LEAVE_SECONDS: f64 = 0.15;

/// Everything a look may depend on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// Since the phrase began.
    pub seconds: f64,
    pub sound: Sound,
    /// Something else took its place: how much of its way out is done, from 0 to 1. Its lanes
    /// that leave run then, all of them in the time there is.
    pub leaving: Option<f64>,
}

impl Moment {
    /// The same phrase so many seconds before, but not before it began, with the sound of then as
    /// far as it is known.
    pub fn earlier(&self, seconds: f64) -> Moment {
        Moment {
            seconds: (self.seconds - seconds).max(0.0),
            sound: self.sound.earlier(seconds),
            // Before something took its place it did not leave.
            leaving: self
                .leaving
                .map(|done| done - seconds / LEAVE_SECONDS)
                .filter(|done| *done >= 0.0),
        }
    }
}

/// What a phrase is, as far as its lanes care.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub words: usize,
    pub letters: usize,
    pub bpm: f64,
    /// How long the phrase is, if anyone knows.
    pub seconds: Option<f64>,
    /// When it is sung, if anyone knows.
    pub sung: Option<Sung>,
}

/// When each part of a phrase is sung, in beats from its start.
#[derive(Debug, Clone, PartialEq)]
pub struct Sung {
    pub words: Vec<f64>,
    /// Counted through the whole phrase.
    pub letters: Vec<f64>,
}

impl Frame {
    fn count(&self, group: Group) -> usize {
        match group {
            Group::Whole => 1,
            Group::Words => self.words,
            Group::Letters => self.letters,
        }
    }

    /// The beat in which one of the parts is sung. As long as nobody has listened, a word is
    /// sung every half a beat.
    fn sung(&self, group: Group, part: usize) -> f64 {
        /// Beats from one word to the next.
        const USUAL: f64 = 0.5;
        let known = self.sung.as_ref().and_then(|sung| {
            let beats = match group {
                Group::Whole | Group::Words => &sung.words,
                Group::Letters => &sung.letters,
            };
            beats.get(part).copied()
        });
        known.unwrap_or_else(|| {
            let word = (part * self.words) as f64 / self.count(group) as f64;
            USUAL * word
        })
    }
}

/// What the lanes of a list move.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Group {
    Whole,
    Words,
    Letters,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Moves {
    whole: Vec<Move>,
    words: Vec<Move>,
    letters: Vec<Move>,
    /// How long before the end the first part begins to leave, in seconds.
    way_out: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Move {
    set: Property,
    shape: Shape,
    source: Source,
    /// When each part starts, in seconds from the start of the phrase, or from its end when it
    /// leaves; `None` for a part it does not move.
    starts: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Source {
    Keys {
        points: Vec<Point>,
        repeat: Option<f64>,
    },
    Leave {
        points: Vec<Point>,
        /// The end of the phrase, if anyone knows it.
        end: Option<f64>,
    },
    Sound {
        band: Band,
        quiet: f32,
        loud: f32,
    },
    Hits {
        drum: Drum,
        points: Vec<Point>,
        /// The value without a hit: it changes nothing.
        plain: f32,
    },
}

/// A key in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Point {
    at: f64,
    to: f32,
    ease: Ease,
}

/// Where a lane comes from.
enum Origin<'a> {
    Phrase,
    Motion(&'a Use),
}

impl Moves {
    /// Puts the named motions and the phrase's own lanes together.
    pub fn new(
        uses: &Uses,
        library: &Library,
        own: &Lanes,
        frame: &Frame,
    ) -> Result<Moves, String> {
        let jumps = uses.jump(library, frame.bpm);
        let mut moves = Moves::none();
        for used in &uses.0 {
            moves.add_named(used, library, frame, jumps)?;
        }
        moves.add_own(own, frame)?;
        let ways = moves.all().map(Move::way_out);
        moves.way_out = ways.fold(0.0, f64::max);
        Ok(moves)
    }

    fn none() -> Moves {
        Moves {
            whole: Vec::new(),
            words: Vec::new(),
            letters: Vec::new(),
            way_out: 0.0,
        }
    }

    fn all(&self) -> impl Iterator<Item = &Move> {
        [&self.whole, &self.words, &self.letters]
            .into_iter()
            .flatten()
    }

    /// In a phrase that `jumps` with the band the light of a motion does not blink: both at once
    /// disturb whoever reads.
    fn add_named(
        &mut self,
        used: &Use,
        library: &Library,
        frame: &Frame,
        jumps: bool,
    ) -> Result<(), String> {
        let motion = library.find(&used.name)?;
        let told = |problem: &str| format!("motion {:?}: {problem}", used.name);
        if let Some(problem) = used.problem() {
            return Err(told(problem));
        }
        let stays = |lane: &&Lane| !(jumps && lane.blinks(frame.bpm, used.speed));
        let groups = [&motion.whole, &motion.words, &motion.letters];
        let groups = groups.map(|lanes| lanes.iter().filter(stays).collect());
        self.extend(groups, &Origin::Motion(used), frame)
            .map_err(|problem| told(&problem))
    }

    fn add_own(&mut self, own: &Lanes, frame: &Frame) -> Result<(), String> {
        let groups = [&own.whole, &own.words, &own.letters].map(|lanes| lanes.iter().collect());
        self.extend(groups, &Origin::Phrase, frame)
    }

    fn extend(
        &mut self,
        groups: [Vec<&Lane>; 3],
        origin: &Origin,
        frame: &Frame,
    ) -> Result<(), String> {
        let into = [
            ("whole", &mut self.whole, Group::Whole),
            ("words", &mut self.words, Group::Words),
            ("letters", &mut self.letters, Group::Letters),
        ];
        for ((name, moves, group), lanes) in into.into_iter().zip(groups) {
            for (i, lane) in lanes.iter().enumerate() {
                let told = |problem: String| format!("`{name}` lane {}: {problem}", i + 1);
                if group == Group::Letters && lane.set == Property::Spacing {
                    return Err(told("`spacing` is for `whole` and `words`".into()));
                }
                moves.extend(Move::new(lane, group, origin, frame).map_err(told)?);
            }
        }
        Ok(())
    }

    pub fn whole(&self, moment: &Moment) -> Look {
        self.look(&self.whole, 0, moment)
    }

    pub fn word(&self, word: usize, moment: &Moment) -> Look {
        self.look(&self.words, word, moment)
    }

    /// The letters are counted through the whole phrase.
    pub fn letter(&self, letter: usize, moment: &Moment) -> Look {
        self.look(&self.letters, letter, moment)
    }

    /// Only the sparks of a letter of a word, everything together.
    pub fn sparkles(&self, word: usize, letter: usize, moment: &Moment) -> f32 {
        [
            (&self.whole, 0),
            (&self.words, word),
            (&self.letters, letter),
        ]
        .into_iter()
        .flat_map(|(moves, part)| moves.iter().map(move |one| (one, part)))
        .filter(|(one, _)| one.set == Property::Sparkles)
        .filter_map(|(one, part)| one.value(part, moment, self.left(moment)))
        .map(|value| value.max(0.0))
        .sum()
    }

    /// The rest of the way out, when something else took the place of the phrase.
    fn left(&self, moment: &Moment) -> Option<f64> {
        let left = |done| (1.0 - done) * self.way_out;
        moment.leaving.map(left)
    }

    fn look(&self, moves: &[Move], part: usize, moment: &Moment) -> Look {
        let spot = Spot {
            part,
            seconds: moment.seconds,
        };
        let left = self.left(moment);
        let mut look = Look::PLAIN;
        for one in moves {
            if let Some(value) = one.value(part, moment, left) {
                look.add(one.set, value, &one.shape, spot);
            }
        }
        look
    }
}

impl Move {
    /// `None` when there is nothing to do: a motion without this property.
    fn new(
        lane: &Lane,
        group: Group,
        origin: &Origin,
        frame: &Frame,
    ) -> Result<Option<Move>, String> {
        let own = Use::of("");
        let (used, strict) = match origin {
            Origin::Phrase => (&own, true),
            Origin::Motion(used) => (*used, false),
        };
        if used.without.contains(&lane.set) {
            return Ok(None);
        }
        let seconds = |at: At| at.seconds(frame.bpm) / used.speed;
        let shape = Shape {
            from: lane.detail.from,
            seed: lane.detail.seed.wrapping_add(used.seed),
            every: seconds(lane.detail.every),
            length: lane.detail.length,
        };
        if !(shape.every.is_finite() && shape.every > 0.0) {
            return Err("`every` must be more than zero".into());
        }
        if !shape.length.is_finite() || shape.length == 0.0 {
            return Err("`length` must not be zero".into());
        }

        let parts = frame.count(group);
        let chosen = chosen(lane.parts.only.as_deref(), parts, strict)?;
        let ranks = ranks(chosen.len(), lane.parts.order, shape.seed);
        let last = ranks.iter().copied().max().unwrap_or(0);
        let step = match lane.parts.delay {
            Delay::Each(delay) => seconds(delay),
            Delay::Across(delay) => seconds(delay) / last.max(1) as f64,
            Delay::Sung => 0.0,
        };
        if !(step.is_finite() && step >= 0.0) {
            return Err("`each` and `across` must be zero or more".into());
        }
        // The singing goes on as it does, however fast a motion is.
        let sung = |part: usize| match lane.parts.delay {
            Delay::Sung => At::Beat(frame.sung(group, part)).seconds(frame.bpm),
            Delay::Each(_) | Delay::Across(_) => 0.0,
        };

        let changed = |value: f32| match lane.set.neutral() {
            Some(neutral) => neutral + (value - neutral) * used.strength,
            None => value,
        };
        let points = |keys: &[Key]| -> Result<Vec<Point>, String> {
            let points: Vec<Point> = keys
                .iter()
                .map(|key| Point {
                    at: seconds(key.at),
                    to: changed(key.to),
                    ease: key.ease,
                })
                .collect();
            check(&points).map(|()| points)
        };
        let delayed = || {
            let start = used.delay.seconds(frame.bpm);
            let known = start.is_finite().then_some(start);
            known.ok_or("`delay` must be a number")
        };
        let (source, start) = match &lane.drive {
            Drive::Keys { keys, repeat } => {
                let repeat = repeat.map(seconds);
                if repeat.is_some_and(|r| !(r.is_finite() && r > 0.0)) {
                    return Err("`repeat` must be more than zero".into());
                }
                let points = points(keys)?;
                (Source::Keys { points, repeat }, delayed()?)
            }
            Drive::Leave(keys) => {
                let source = Source::Leave {
                    points: points(keys)?,
                    end: frame.seconds,
                };
                // The last part is gone exactly at the end.
                (source, -(last as f64) * step)
            }
            Drive::Sound { band, quiet, loud } => {
                let (quiet, loud) = (changed(*quiet), changed(*loud));
                if !(quiet.is_finite() && loud.is_finite()) {
                    return Err("`quiet` and `loud` must be numbers".into());
                }
                let band = *band;
                (Source::Sound { band, quiet, loud }, 0.0)
            }
            Drive::Hits { drum, keys } => {
                let points = points(keys)?;
                let plain = lane.set.neutral().unwrap_or(1.0);
                if points.last().is_some_and(|last| last.to != plain) {
                    return Err(format!(
                        "after a hit it has to come back: the last key must be {plain}"
                    ));
                }
                let drum = *drum;
                let source = Source::Hits {
                    drum,
                    points,
                    plain,
                };
                (source, delayed()?)
            }
        };
        let mut starts = vec![None; parts];
        for (part, rank) in chosen.into_iter().zip(ranks) {
            starts[part] = Some(start + rank as f64 * step + sung(part));
        }
        Ok(Some(Move {
            set: lane.set,
            shape,
            source,
            starts,
        }))
    }

    /// How long before the end it begins, if it leaves.
    fn way_out(&self) -> f64 {
        let Source::Leave { points, .. } = &self.source else {
            return 0.0;
        };
        let first = points.first().map_or(0.0, |point| point.at);
        let starts = self.starts.iter().flatten();
        starts.fold(0.0, |way, start| way.max(-(start + first)))
    }

    /// The value for the part, or `None` when it is not moved. `left` is the rest of the way out
    /// when something else took the place of the phrase.
    fn value(&self, part: usize, moment: &Moment, left: Option<f64>) -> Option<f32> {
        let start = (*self.starts.get(part)?)?;
        match &self.source {
            Source::Keys { points, repeat } => {
                let since = moment.seconds - start;
                let since = match repeat {
                    Some(repeat) => since.max(0.0).rem_euclid(*repeat),
                    None => since,
                };
                value_at(points, since)
            }
            Source::Leave { points, end } => {
                // Without an end nothing leaves.
                let since = match left {
                    Some(left) => -left,
                    None => moment.seconds - (*end)?,
                };
                value_at(points, since - start)
            }
            Source::Sound { band, quiet, loud } => {
                Some(quiet + (loud - quiet) * moment.sound.band(*band))
            }
            Source::Hits {
                drum,
                points,
                plain,
            } => {
                let hits = moment.sound.hits(*drum).0.into_iter().flatten();
                let change = |hit: Hit| {
                    let since = hit.seconds - start;
                    let value = (since >= 0.0).then(|| value_at(points, since))??;
                    Some((value - plain) * hit.strength.clamp(0.0, 1.0))
                };
                // While one hit still runs and the next is there, the stronger one counts, so
                // that a roll does not pile up; to each side for itself, so that nothing jumps.
                let (down, up) = hits
                    .filter_map(change)
                    .fold((0.0f32, 0.0f32), |ends, c| (ends.0.min(c), ends.1.max(c)));
                Some(plain + down + up)
            }
        }
    }
}

/// The parts a lane moves, counted from 0. A part that is not there is a mistake in a phrase; in
/// a motion it is only a shorter text.
fn chosen(only: Option<&[i32]>, parts: usize, strict: bool) -> Result<Vec<usize>, String> {
    let Some(only) = only else {
        return Ok((0..parts).collect());
    };
    let mut chosen = Vec::new();
    for &number in only {
        let from_start = number.checked_sub(1).and_then(|n| usize::try_from(n).ok());
        // A part before the first one becomes a number that is surely too large.
        let from_end = || parts.wrapping_sub(number.unsigned_abs() as usize);
        let part = from_start.unwrap_or_else(from_end);
        if part < parts {
            chosen.push(part);
        } else if strict {
            return Err(format!("`only = {number}`, but there are {parts}"));
        }
    }
    Ok(chosen)
}

/// How many steps later each of `count` parts starts.
fn ranks(count: usize, order: Order, seed: u32) -> Vec<usize> {
    let to_the_middle = |i: usize| i.min(count - 1 - i);
    let highest = count.saturating_sub(1) / 2;
    match order {
        Order::First => (0..count).collect(),
        Order::Last => (0..count).rev().collect(),
        Order::Ends => (0..count).map(to_the_middle).collect(),
        Order::Middle => (0..count).map(|i| highest - to_the_middle(i)).collect(),
        Order::Random => {
            let mut parts: Vec<usize> = (0..count).collect();
            parts.sort_by(|a, b| {
                let [a, b] = [a, b].map(|part| noise(seed, *part, 10, 0));
                a.total_cmp(&b)
            });
            let mut ranks = vec![0; count];
            for (rank, part) in parts.into_iter().enumerate() {
                ranks[part] = rank;
            }
            ranks
        }
    }
}

fn check(points: &[Point]) -> Result<(), String> {
    if points.is_empty() {
        return Err("there are no keys".into());
    }
    if points
        .iter()
        .any(|p| !p.at.is_finite() || !p.to.is_finite())
    {
        return Err("a key is not a number".into());
    }
    if points.windows(2).any(|pair| pair[1].at < pair[0].at) {
        return Err("the keys do not go forward in time".into());
    }
    Ok(())
}

/// Before the first key its value holds, after the last key the last one.
fn value_at(points: &[Point], seconds: f64) -> Option<f32> {
    let next = points.iter().position(|p| p.at > seconds);
    let (from, to) = match next {
        Some(0) => return Some(points[0].to),
        Some(n) => (&points[n - 1], &points[n]),
        None => return points.last().map(|p| p.to),
    };
    let done = to.ease.at(((seconds - from.at) / (to.at - from.at)) as f32);
    Some(from.to + (to.to - from.to) * done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::Motions;

    /// One beat is half a second.
    const FRAME: Frame = Frame {
        words: 4,
        letters: 10,
        bpm: 120.0,
        seconds: Some(4.0),
        sung: None,
    };

    fn lanes(text: &str) -> Lanes {
        toml::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn own(text: &str) -> Result<Moves, String> {
        Moves::new(&Uses::default(), &Library::shipped(), &lanes(text), &FRAME)
    }

    fn words(lane: &str) -> Moves {
        own(&format!("[[words]]\n{lane}")).unwrap_or_else(|e| panic!("{lane}: {e}"))
    }

    fn at(seconds: f64) -> Moment {
        Moment {
            seconds,
            sound: Sound::SILENCE,
            leaving: None,
        }
    }

    #[test]
    fn a_moment_before_something_took_its_place_it_did_not_leave() {
        let now = Moment {
            leaving: Some(0.5),
            ..at(2.0)
        };
        let half = LEAVE_SECONDS / 2.0;
        let before = now.earlier(half);
        assert_eq!((before.seconds, before.leaving), (2.0 - half, Some(0.0)));
        assert_eq!(now.earlier(half / 2.0).leaving, Some(0.25));
        assert_eq!(now.earlier(half * 1.01).leaving, None);
        assert_eq!(at(2.0).earlier(half).leaving, None);
        assert_eq!(at(half / 2.0).earlier(half).seconds, 0.0, "it began");
    }

    /// Where the words are at a time.
    fn xs(moves: &Moves, seconds: f64) -> [f32; 4] {
        [0, 1, 2, 3].map(|word| moves.word(word, &at(seconds)).place.shift[0])
    }

    /// A lane on which a word is as far as the seconds since it started.
    const CLOCK: &str = "set = \"x\"\nkeys = [{ second = 0, to = 0 }, { second = 9, to = 9 }]";

    #[test]
    fn a_fade_goes_from_key_to_key_and_holds_outside() {
        let fade = own(
            "[[whole]]\nset = \"opacity\"\nkeys = [{ beat = 1, to = 0 }, { beat = 3, to = 1 }]",
        )
        .unwrap();
        let opacity = |s: f64| fade.whole(&at(s)).paint.opacity;
        assert_eq!(opacity(0.0), 0.0, "before the first key");
        assert_eq!(opacity(0.5), 0.0, "on the first key");
        assert_eq!(opacity(1.0), 0.5, "halfway, on beat 2");
        assert_eq!(opacity(1.5), 1.0, "on the last key");
        assert_eq!(opacity(9.0), 1.0, "after the last key");
    }

    #[test]
    fn a_landing_ends_exactly_on_the_beat_of_each_word() {
        let land = words(
            "set = \"scale\"\neach = { beat = 1 }\n\
             keys = [{ beat = 0.5, to = 3 }, { beat = 1, to = 1, ease = \"in\" }]",
        );
        let scale = |word: usize, s: f64| land.word(word, &at(s)).place.scale;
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
        assert_eq!(scale(1, 0.875), 2.75, "the middle of the way, eased");
    }

    #[test]
    fn two_keys_at_one_time_are_a_jump() {
        let jump = words(
            "set = \"x\"\nkeys = [{ second = 0, to = 0 }, { second = 1, to = 0 }, { second = 1, to = 1 }]",
        );
        assert_eq!((xs(&jump, 0.999)[0], xs(&jump, 1.0)[0]), (0.0, 1.0));
    }

    #[test]
    fn a_lane_follows_the_band_it_names() {
        let glow = words("set = \"glow\"\nsound = \"low\"\nquiet = 0.2\nloud = 1.2");
        let with = |sound: Sound| glow.word(3, &Moment { sound, ..at(7.0) }).paint.glow;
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

    /// So many seconds after hits of the bass drum of this strength, the newest first.
    fn kicked(hits: &[(f64, f32)]) -> Moment {
        let mut sound = Sound::SILENCE;
        for (place, (seconds, strength)) in sound.kick.0.iter_mut().zip(hits) {
            let (seconds, strength) = (*seconds, *strength);
            *place = Some(Hit { seconds, strength });
        }
        Moment { sound, ..at(7.0) }
    }

    #[test]
    fn a_lane_starts_at_every_hit_as_large_as_the_hit() {
        let jump = words(
            "set = \"scale\"\non = \"kick\"\n\
             keys = [{ second = 0, to = 3 }, { second = 1, to = 1 }]",
        );
        let scale = |moment: &Moment| jump.word(0, moment).place.scale;
        assert_eq!(scale(&at(7.0)), 1.0, "without a hit");
        assert_eq!(scale(&kicked(&[(0.0, 1.0)])), 3.0);
        assert_eq!(scale(&kicked(&[(0.5, 1.0)])), 2.0);
        assert_eq!(scale(&kicked(&[(0.5, 0.5)])), 1.5, "a softer one");
        assert_eq!(scale(&kicked(&[(0.5, 7.0)])), 2.0, "as strong as can be");
        assert_eq!(scale(&kicked(&[(1.5, 1.0)])), 1.0, "over");
        // The stronger one counts while two are there; they do not pile up.
        assert_eq!(scale(&kicked(&[(0.25, 0.4), (0.5, 1.0)])), 2.0);
        assert_eq!(scale(&kicked(&[(0.25, 1.0), (0.5, 1.0)])), 2.5);
        // Another drum changes nothing.
        let mut other = kicked(&[]);
        other.sound.snare = kicked(&[(0.0, 1.0)]).sound.kick;
        assert_eq!(scale(&other), 1.0);
    }

    #[test]
    fn a_hit_runs_through_the_words_and_the_next_one_does_not_cut_it_off() {
        let run = words(
            "set = \"x\"\non = \"kick\"\neach = { second = 0.25 }\n\
             keys = [{ second = 0, to = 1 }, { second = 0.5, to = -1 }, { second = 1, to = 0 }]",
        );
        let xs = |moment: &Moment| [0, 1, 2, 3].map(|word| run.word(word, moment).place.shift[0]);
        assert_eq!(xs(&kicked(&[(0.25, 1.0)])), [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(xs(&kicked(&[(0.75, 1.0)])), [-0.5, -1.0, 0.0, 1.0]);
        // The next hit starts at the first word while the last one is at the end.
        let both = xs(&kicked(&[(0.0, 1.0), (0.75, 1.0)]));
        assert_eq!(both, [0.5, -1.0, 0.0, 1.0]);
    }

    #[test]
    fn a_motion_with_a_delay_is_an_echo_of_the_hit() {
        let echo = Use {
            delay: crate::lane::At::Beat(1.0),
            strength: 0.5,
            ..Use::of("go")
        };
        let motions: Motions = toml::from_str(
            "[go]\nabout = \"\"\n[[go.whole]]\nset = \"x\"\non = \"kick\"\n\
             keys = [{ second = 0, to = 1 }, { second = 1, to = 0 }]",
        )
        .unwrap();
        let library = Library::shipped().with(&motions);
        let moves = Moves::new(&Uses(vec![echo]), &library, &Lanes::default(), &FRAME).unwrap();
        let x = |seconds| moves.whole(&kicked(&[(seconds, 1.0)])).place.shift[0];
        assert_eq!([x(0.25), x(0.5), x(1.0)], [0.0, 0.5, 0.25]);
    }

    #[test]
    fn the_shipped_hits_are_strong_short_and_can_be_read() {
        let shipped = |name: &str| {
            let uses = Uses(vec![Use::of(name)]);
            Moves::new(&uses, &Library::shipped(), &Lanes::default(), &FRAME).unwrap()
        };
        let both = |hits: &[(f64, f32)]| {
            let mut moment = kicked(hits);
            moment.sound.snare = moment.sound.kick;
            moment
        };
        for name in ["punch", "flash", "crack", "ripple"] {
            let moves = shipped(name);
            let looks = |moment: &Moment| {
                let letters = (0..FRAME.letters).map(|letter| moves.letter(letter, moment));
                let mut looks = vec![moves.whole(moment), moves.word(0, moment)];
                looks.extend(letters);
                looks
            };
            let still = |moment: &Moment| looks(moment).iter().all(|look| *look == Look::PLAIN);
            assert!(still(&at(7.0)), "{name} without the band");
            assert!(!still(&both(&[(0.05, 1.0)])), "{name} at the hit");
            assert!(still(&both(&[(0.7, 1.0)])), "{name} is over");
            for step in 0..70 {
                for look in looks(&both(&[(f64::from(step) / 100.0, 1.0)])) {
                    let (place, paint) = (look.place, look.paint);
                    assert!((1.0..=1.2).contains(&place.scale), "{name}: {place:?}");
                    assert!(place.shift.iter().all(|s| s.abs() < 0.3), "{name}");
                    assert_eq!((paint.opacity, look.covered), (1.0, [0.0; 4]), "{name}");
                }
            }
        }
        // The mood: an outline that can be read, then everything.
        let wake = shipped("wake");
        let paint = |mood| {
            let sound = Sound {
                mood,
                ..Sound::SILENCE
            };
            wake.whole(&Moment { sound, ..at(7.0) }).paint
        };
        assert_eq!((paint(0.0).outline, paint(0.0).fill), (1.0, 0.3));
        assert_eq!((paint(1.0).outline, paint(1.0).fill), (0.0, 1.0));
        assert!(paint(1.0).glow > paint(0.5).glow && paint(0.5).glow > paint(0.0).glow);
    }

    /// Whether the band moves a text with these motions, and whether it changes its light.
    fn with_the_band(motion: &[&str], library: &Library, own: &str) -> [bool; 2] {
        let uses = Uses(motion.iter().map(|name| Use::of(name)).collect());
        let frame = Frame {
            seconds: Some(16.0),
            ..FRAME
        };
        let moves = Moves::new(&uses, library, &lanes(own), &frame).unwrap();
        let looks = |moment: &Moment| {
            let letters = (0..FRAME.letters).map(|letter| moves.letter(letter, moment));
            let words = (0..FRAME.words).map(|word| moves.word(word, moment));
            let all = [moves.whole(moment)].into_iter().chain(words);
            all.chain(letters).collect::<Vec<Look>>()
        };
        let mut found = [false; 2];
        // Long after the text has come, and before it leaves.
        for step in 0..8 {
            let quiet = at(6.0 + 0.01 * f64::from(step));
            let mut loud = kicked(&[(0.05 * f64::from(step), 1.0)]);
            loud.seconds = quiet.seconds;
            loud.sound.snare = loud.sound.kick;
            [loud.sound.low, loud.sound.mid] = [1.0; 2];
            [loud.sound.high, loud.sound.level] = [1.0; 2];
            for (quiet, loud) in looks(&quiet).into_iter().zip(looks(&loud)) {
                let moved = |look: &Look| (look.place, look.paint.split, look.paint.glitch);
                let light = |look: &Look| {
                    let paint = look.paint;
                    [
                        paint.glow,
                        paint.accent,
                        paint.opacity,
                        paint.fill,
                        paint.outline,
                    ]
                };
                found[0] |= moved(&quiet) != moved(&loud);
                found[1] |= light(&quiet) != light(&loud);
            }
        }
        found
    }

    #[test]
    fn whatever_is_put_together_it_jumps_or_blinks_with_the_band() {
        let library = Library::shipped();
        let names: Vec<&str> = library.all().map(|(name, _)| name).collect();
        let both =
            |one: &&str, other: &&str| with_the_band(&[*one, *other], &library, "") == [true, true];
        for (i, one) in names.iter().enumerate() {
            for other in &names[i..] {
                assert!(!both(one, other), "{one} and {other}");
            }
        }
        let with = |motion: &[&str]| with_the_band(motion, &library, "");
        assert_eq!(with(&["breathe", "flash"]), [false, true]);
        assert_eq!(with(&["breathe", "punch"]), [true, false]);
        assert_eq!(with(&["flash", "punch"]), [true, false]);
        assert_eq!(with(&["land", "drift"]), [false, false]);
        // What only this phrase has stays, and does not take anything away.
        let glow = "[[whole]]\nset = \"glow\"\nsound = \"low\"\nquiet = 0\nloud = 1";
        assert_eq!(with_the_band(&["punch"], &library, glow), [true, true]);
        let jump = "[[whole]]\nset = \"y\"\nsound = \"low\"\nquiet = 0\nloud = 1";
        assert_eq!(with_the_band(&["flash"], &library, jump), [true, true]);
    }

    #[test]
    fn what_is_left_out_of_a_phrase_that_jumps() {
        const KEYS: &str =
            "keys = [{ beat = 0, to = 0 }, { beat = 1, to = 1 }, { beat = 2, to = 0 }]";
        // What moves the text, and whether the light of the other motion is still there.
        let is_lit = |moves: &str, light: &str, used: Use| {
            let motions: Motions =
                toml::from_str(&format!("[[go.whole]]\n{moves}\n[[lit.whole]]\n{light}")).unwrap();
            let library = Library::shipped().with(&motions);
            let uses = Uses(vec![used, Use::of("lit")]);
            let moves = Moves::new(&uses, &library, &Lanes::default(), &FRAME).unwrap();
            moves.whole.iter().any(|one| one.set != Property::X)
        };
        let hit = format!("set = \"x\"\non = \"kick\"\n{KEYS}");
        let flash = format!("set = \"glow\"\n{KEYS}");
        let go = || Use::of("go");

        // One beat is half a second here.
        let again = |every: &str| format!("set = \"x\"\nrepeat = {{ {every} }}\n{KEYS}");
        let sound = |band: &str| format!("set = \"x\"\nsound = \"{band}\"\nquiet = 0\nloud = 1");
        for jumps in [
            hit.clone(),
            again("beat = 7"),
            again("second = 3"),
            sound("low"),
            sound("level"),
        ] {
            assert!(!is_lit(&jumps, &flash, go()), "{jumps}");
        }
        for calm in [
            again("beat = 8"),
            again("second = 4"),
            sound("mood"),
            format!("set = \"x\"\n{KEYS}"),
        ] {
            assert!(is_lit(&calm, &flash, go()), "{calm}");
        }
        let fast = Use { speed: 1.2, ..go() };
        assert!(!is_lit(&again("beat = 8"), &flash, fast));
        // Turned down to nothing, or without its movement, it does not jump.
        let nothing = Use {
            strength: 0.0,
            ..go()
        };
        let without = Use {
            without: vec![Property::X],
            ..go()
        };
        assert!(is_lit(&hit, &flash, nothing) && is_lit(&hit, &flash, without));

        let light =
            |set: &str, drive: &str| is_lit(&hit, &format!("set = \"{set}\"\n{drive}"), go());
        let kick = format!("on = \"kick\"\n{KEYS}");
        let bass = "sound = \"low\"\nquiet = 0\nloud = 1";
        let four = format!("repeat = {{ beat = 4 }}\n{KEYS}");
        for set in ["glow", "accent", "outline"] {
            for drive in [&kick[..], bass, &four] {
                assert!(!light(set, drive), "{set} {drive}");
            }
            let mood = "sound = \"mood\"\nquiet = 0\nloud = 1";
            assert!(light(set, mood), "{set}");
        }
        assert!(!light("opacity", bass) && !light("fill", bass));
        assert!(!light("sparkles", "keys = [{ beat = 0, to = 1 }]"));
        // A text comes out of its light, and gets its line; it only must not flash.
        assert!(light(
            "glow",
            "keys = [{ beat = 0, to = 1 }, { beat = 2, to = 0 }]"
        ));
        assert!(light("glow", "keys = [{ beat = 0, to = 1 }]"));
        assert!(light(
            "glow",
            "keys = [{ beat = 0, to = 0 }, { beat = 2, to = 1 }]"
        ));
        assert!(!light("glow", KEYS) && !light("accent", KEYS));
        assert!(light("outline", KEYS) && light("opacity", KEYS));
        assert!(light(
            "glow",
            "leave = [{ beat = -2, to = 0 }, { beat = -1, to = 1 }, { beat = 0, to = 0 }]"
        ));
        // How sharp and how much of it is seen is no light.
        assert!(light("blur", &four));
    }

    #[test]
    fn the_sparks_of_a_letter_are_those_of_all_its_levels() {
        let sparkling = own(
            "[[whole]]\nset = \"sparkles\"\nkeys = [{ second = 0, to = 0.25 }]\n\
             [[whole]]\nset = \"glow\"\nkeys = [{ second = 0, to = 5 }]\n\
             [[words]]\nset = \"sparkles\"\nonly = 2\nkeys = [{ second = 0, to = 0.5 }]\n\
             [[letters]]\nset = \"sparkles\"\nonly = 3\nkeys = [{ second = 0, to = 1 }]\n\
             [[letters]]\nset = \"sparkles\"\nkeys = [{ second = 0, to = -9 }]",
        )
        .unwrap();
        let sparkles = |word, letter| sparkling.sparkles(word, letter, &at(1.0));
        assert_eq!(sparkles(0, 0), 0.25);
        assert_eq!(sparkles(1, 3), 0.75);
        assert_eq!(sparkles(1, 2), 1.75);
    }

    #[test]
    fn the_parts_start_one_after_another_in_any_order() {
        let started = |parts: &str| {
            let moves = words(&format!("{CLOCK}\n{parts}"));
            xs(&moves, 5.0).map(|x| (5.0 - x) * 10.0).map(f32::round)
        };
        assert_eq!(started(""), [0.0; 4]);
        assert_eq!(started("each = { beat = 1 }"), [0.0, 5.0, 10.0, 15.0]);
        assert_eq!(started("across = { second = 1.2 }"), [0.0, 4.0, 8.0, 12.0]);
        let order = |order: &str| started(&format!("each = {{ second = 1 }}\norder = \"{order}\""));
        assert_eq!(order("first"), [0.0, 10.0, 20.0, 30.0]);
        assert_eq!(order("last"), [30.0, 20.0, 10.0, 0.0]);
        assert_eq!(order("middle"), [10.0, 0.0, 0.0, 10.0]);
        assert_eq!(order("ends"), [0.0, 10.0, 10.0, 0.0]);
        let mut random = order("random");
        let other = started("each = { second = 1 }\norder = \"random\"\nseed = 1");
        assert_ne!(random, other);
        random.sort_by(f32::total_cmp);
        assert_eq!(random, [0.0, 10.0, 20.0, 30.0], "each place once");
    }

    #[test]
    fn an_odd_number_of_parts_has_one_middle() {
        assert_eq!(ranks(5, Order::Middle, 0), [2, 1, 0, 1, 2]);
        assert_eq!(ranks(5, Order::Ends, 0), [0, 1, 2, 1, 0]);
        for order in [
            Order::First,
            Order::Last,
            Order::Middle,
            Order::Ends,
            Order::Random,
        ] {
            assert_eq!(ranks(0, order, 0), []);
            assert_eq!(ranks(1, order, 0), [0]);
        }
    }

    #[test]
    fn only_some_parts_move_in_the_order_they_are_written() {
        let still = |parts: &str| {
            let moves = words(&format!("{CLOCK}\n{parts}"));
            xs(&moves, 5.0).map(|x| x.round() as i32)
        };
        assert_eq!(still("only = 2"), [0, 5, 0, 0]);
        assert_eq!(still("only = -1"), [0, 0, 0, 5]);
        assert_eq!(still("only = -4"), [5, 0, 0, 0]);
        assert_eq!(still("only = [4, 1]\neach = { second = 2 }"), [3, 0, 0, 5]);
        for missing in ["5", "-5", "[1, 9]"] {
            let lane = format!("[[words]]\n{CLOCK}\nonly = {missing}");
            let error = own(&lane).unwrap_err();
            assert!(error.contains("`words` lane 1: `only = "), "{error}");
            assert!(error.contains("there are 4"), "{error}");
        }
    }

    #[test]
    fn keys_can_come_again_and_again() {
        let pulse = words(
            "set = \"x\"\neach = { second = 0.25 }\nrepeat = { beat = 2 }\n\
             keys = [{ second = 0, to = 1 }, { second = 1, to = 0 }]",
        );
        assert_eq!(xs(&pulse, 0.5)[..2], [0.5, 0.75]);
        assert_eq!(xs(&pulse, 3.5)[..2], [0.5, 0.75]);
        assert_eq!(xs(&pulse, 0.0)[1], 1.0, "not before its start");
        assert_eq!(xs(&pulse, 1.0)[0], 1.0, "it starts again");
    }

    #[test]
    fn what_leaves_is_gone_exactly_at_the_end() {
        let leave = "set = \"x\"\neach = { second = 0.5 }\n\
                     leave = [{ beat = -2, to = 0 }, { beat = 0, to = 1 }]";
        // The phrase is four seconds long and the last way takes one.
        let moves = words(leave);
        assert_eq!(xs(&moves, 4.0), [1.0; 4]);
        assert_eq!(xs(&moves, 3.5), [1.0, 1.0, 1.0, 0.5]);
        assert_eq!(xs(&moves, 2.0), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(xs(&moves, 1.5), [0.0; 4]);
        let endless = Frame {
            seconds: None,
            ..FRAME
        };
        let own = lanes(&format!("[[words]]\n{leave}"));
        let moves = Moves::new(&Uses::default(), &Library::shipped(), &own, &endless).unwrap();
        assert_eq!(xs(&moves, 99.0), [0.0; 4], "without an end nothing leaves");
    }

    #[test]
    fn who_is_sent_away_leaves_in_the_time_there_is() {
        // The last word begins one second before the end, the first one 2.5 seconds before it.
        let text = "[[words]]\nset = \"x\"\neach = { second = 0.5 }\n\
                    leave = [{ second = -1, to = 0 }, { second = 0, to = 1 }]\n\
                    [[whole]]\nset = \"y\"\nleave = [{ second = -0.5, to = 0 }, { second = 0, to = 1 }]\n\
                    [[whole]]\nset = \"z\"\nkeys = [{ second = 0, to = 0 }, { second = 8, to = 8 }]";
        for seconds in [None, Some(99.0)] {
            let frame = Frame { seconds, ..FRAME };
            let moves = Moves::new(&Uses::default(), &Library::shipped(), &lanes(text), &frame);
            let moves = moves.unwrap();
            let shown = |done: f64| {
                let moment = Moment {
                    leaving: Some(done),
                    ..at(2.0)
                };
                let words = [0, 1, 2, 3].map(|word| moves.word(word, &moment).place.shift[0]);
                (words, moves.whole(&moment).place.shift)
            };
            assert_eq!(shown(0.0), ([0.0; 4], [0.0, 0.0, 2.0]));
            assert_eq!(shown(0.4), ([1.0, 0.5, 0.0, 0.0], [0.0, 0.0, 2.0]));
            assert_eq!(shown(0.9), ([1.0, 1.0, 1.0, 0.75], [0.0, 0.5, 2.0]));
            assert_eq!(shown(1.0), ([1.0; 4], [0.0, 1.0, 2.0]));
        }
        let still = own("[[whole]]\nset = \"y\"\nkeys = [{ beat = 0, to = 1 }]").unwrap();
        let moment = Moment {
            leaving: Some(0.5),
            ..at(2.0)
        };
        assert_eq!(still.whole(&moment).place.shift[1], 1.0, "nothing leaves");
    }

    #[test]
    fn a_part_starts_when_it_is_sung() {
        let sung = Sung {
            words: vec![0.5, 1.0, 3.0, 3.25],
            letters: (0..10).map(|letter| f64::from(letter) * 0.4).collect(),
        };
        let frame = Frame {
            sung: Some(sung),
            ..FRAME
        };
        // How long before second 4 each part has started.
        let started = |text: &str, frame: &Frame| {
            let library = Library::shipped();
            let moves = Moves::new(&Uses::default(), &library, &lanes(text), frame).unwrap();
            let now = at(4.0);
            let words = [0, 1, 2, 3].map(|word| 4.0 - moves.word(word, &now).place.shift[0]);
            let letters = [0, 1, 9].map(|it| 4.0 - moves.letter(it, &now).place.shift[0]);
            let whole = 4.0 - moves.whole(&now).place.shift[0];
            (whole, words, letters)
        };
        let of = |group: &str| format!("[[{group}]]\neach = \"sung\"\n{CLOCK}");
        // Two beats are a second.
        assert_eq!(started(&of("whole"), &frame).0, 0.25);
        assert_eq!(started(&of("words"), &frame).1, [0.25, 0.5, 1.5, 1.625]);
        let letters = started(&of("letters"), &frame).2;
        let expected = [0.0, 0.2, 1.8];
        assert!((0..3).all(|i| (letters[i] - expected[i]).abs() < 1e-6));
        // Nobody knows when it is sung: a word every half a beat, and the letters with them.
        assert_eq!(started(&of("whole"), &FRAME).0, 0.0);
        assert_eq!(started(&of("words"), &FRAME).1, [0.0, 0.25, 0.5, 0.75]);
        let letters = started(&of("letters"), &FRAME).2;
        let expected = [0.0, 0.1, 0.9];
        assert!((0..3).all(|i| (letters[i] - expected[i]).abs() < 1e-6));
        // A part that is chosen has its own time, not that of the first one.
        let last = format!("[[words]]\nonly = -1\neach = \"sung\"\n{CLOCK}");
        assert_eq!(started(&last, &frame).1, [4.0, 4.0, 4.0, 1.625]);
    }

    #[test]
    fn a_faster_motion_does_not_run_ahead_of_the_singing() {
        let motion = format!("[[fast.words]]\neach = \"sung\"\n{CLOCK}");
        let motions: Motions = toml::from_str(&motion).unwrap();
        let mut used = Use::of("fast");
        (used.speed, used.delay) = (2.0, At::Beat(1.0));
        let library = Library::shipped().with(&motions);
        let moves = Moves::new(&Uses(vec![used]), &library, &Lanes::default(), &FRAME).unwrap();
        // It begins half a second late, and goes twice as fast.
        assert_eq!(xs(&moves, 1.5), [2.0, 1.5, 1.0, 0.5]);
    }

    #[test]
    fn each_group_moves_its_own_parts() {
        let moves = own("[[whole]]\nset = \"y\"\nkeys = [{ beat = 0, to = 1 }]\n\
             [[words]]\nset = \"y\"\nkeys = [{ beat = 0, to = 2 }]\n\
             [[letters]]\nset = \"y\"\nonly = 10\nkeys = [{ beat = 0, to = 3 }]")
        .unwrap();
        let up = |look: Look| look.place.shift[1];
        assert_eq!(up(moves.whole(&at(0.0))), 1.0);
        assert_eq!(up(moves.word(3, &at(0.0))), 2.0);
        assert_eq!(up(moves.letter(9, &at(0.0))), 3.0);
        assert_eq!(up(moves.letter(8, &at(0.0))), 0.0);
        assert_eq!(
            moves.word(4, &at(0.0)),
            Look::PLAIN,
            "there is no fifth word"
        );
    }

    fn with_motion(uses: Vec<Use>, own: &str) -> Result<Moves, String> {
        let motions: Motions = toml::from_str(
            "[go]\n\
             [[go.words]]\nset = \"x\"\neach = { second = 1 }\n\
             keys = [{ second = 1, to = 0 }, { second = 3, to = 2 }]\n\
             [[go.words]]\nset = \"scale\"\nkeys = [{ second = 0, to = 3 }]\n\
             [[go.words]]\nset = \"opacity\"\nkeys = [{ second = 0, to = 0.5 }]\n\
             [[go.words]]\nset = \"roll\"\nonly = 7\nkeys = [{ second = 0, to = 5 }]\n\
             [[go.words]]\nset = \"tilt\"\nleave = [{ second = -2, to = 0 }, { second = 0, to = 8 }]\n\
             [[go.words]]\nset = \"glow\"\nsound = \"low\"\nquiet = 1\nloud = 2\n\
             [[go.words]]\nset = \"scatter\"\nseed = 1\nonly = 4\nkeys = [{ second = 0, to = 1 }]\n\
             [bad]\n[[bad.letters]]\nset = \"spacing\"\nkeys = [{ beat = 0, to = 1 }]",
        )
        .unwrap();
        let library = Library::shipped().with(&motions);
        Moves::new(&Uses(uses), &library, &lanes(own), &FRAME)
    }

    #[test]
    fn a_motion_is_what_its_lanes_say() {
        let moves = with_motion(vec![Use::of("go")], "").unwrap();
        assert_eq!(xs(&moves, 2.0)[..3], [1.0, 0.0, 0.0]);
        assert_eq!(xs(&moves, 3.0)[..3], [2.0, 1.0, 0.0]);
        let word = moves.word(0, &at(4.0));
        assert_eq!((word.place.scale, word.paint.opacity), (3.0, 0.5));
        assert_eq!((word.place.tilt, word.paint.glow), (8.0, 1.0));
        assert_eq!(word.place.roll, 0.0, "a shorter text is not a mistake");
    }

    #[test]
    fn a_change_works_on_every_lane_of_a_motion() {
        let used = |used: Use| with_motion(vec![used], "").unwrap();
        let half = used(Use {
            strength: 0.5,
            ..Use::of("go")
        });
        let word = half.word(0, &at(9.0));
        assert_eq!((word.place.shift[0], word.place.scale), (1.0, 2.0));
        assert_eq!((word.place.tilt, word.paint.glow), (4.0, 0.5));
        assert_eq!(word.paint.opacity, 0.5, "it can be seen as before");

        let fast = used(Use {
            speed: 2.0,
            ..Use::of("go")
        });
        assert_eq!(xs(&fast, 1.0)[..3], [1.0, 0.0, 0.0]);
        assert_eq!(xs(&fast, 1.5)[..3], [2.0, 1.0, 0.0]);
        assert_eq!(
            fast.word(0, &at(3.5)).place.tilt,
            4.0,
            "half of the last second"
        );

        let late = used(Use {
            delay: At::Beat(2.0),
            ..Use::of("go")
        });
        assert_eq!(xs(&late, 3.0)[..3], [1.0, 0.0, 0.0]);
        assert_eq!(late.word(0, &at(3.0)).place.tilt, 4.0, "the end is the end");

        let without = used(Use {
            without: vec![Property::Scale, Property::Glow],
            ..Use::of("go")
        });
        let word = without.word(0, &at(9.0));
        assert_eq!((word.place.scale, word.paint.glow), (1.0, 0.0));
        assert_eq!(word.place.shift[0], 2.0);

        let scattered = |seed| {
            let changed = Use {
                seed,
                ..Use::of("go")
            };
            used(changed).word(3, &at(0.0)).place.shift[1]
        };
        assert_ne!(scattered(0), scattered(1));
        let same = own("[[words]]\nset = \"scatter\"\nseed = 3\nkeys = [{ beat = 0, to = 1 }]");
        assert_eq!(scattered(2), same.unwrap().word(3, &at(0.0)).place.shift[1]);
    }

    use crate::lane::At;

    #[test]
    fn motions_and_own_lanes_add_up() {
        let own = "[[words]]\nset = \"scale\"\nonly = 2\nkeys = [{ beat = 0, to = 2 }]";
        let moves = with_motion(vec![Use::of("go"), Use::of("go")], own).unwrap();
        let scale = |word| moves.word(word, &at(0.0)).place.scale;
        assert_eq!([scale(0), scale(1)], [9.0, 18.0]);
    }

    #[test]
    fn a_problem_says_where_it_is() {
        let error = with_motion(vec![Use::of("bad")], "").unwrap_err();
        assert!(
            error.starts_with("motion \"bad\": `letters` lane 1: `spacing`"),
            "{error}"
        );
        let error = with_motion(vec![Use::of("none")], "").unwrap_err();
        assert!(error.contains("no motion \"none\""), "{error}");
        let stopped = Use {
            speed: 0.0,
            ..Use::of("go")
        };
        let error = with_motion(vec![stopped], "").unwrap_err();
        assert!(error.contains("motion \"go\": `speed`"), "{error}");
        let never = Use {
            delay: At::Second(f64::NAN),
            ..Use::of("go")
        };
        assert!(
            with_motion(vec![never], "")
                .unwrap_err()
                .contains("`delay`")
        );

        for (lane, reason) in [
            ("set = \"x\"\nkeys = []", "no keys"),
            ("set = \"x\"\nleave = []", "no keys"),
            (
                "set = \"x\"\nkeys = [{ beat = nan, to = 1 }]",
                "not a number",
            ),
            (
                "set = \"x\"\nkeys = [{ beat = 0, to = inf }]",
                "not a number",
            ),
            (
                "set = \"x\"\nkeys = [{ beat = 1, to = 1 }, { second = 0.4, to = 0 }]",
                "forward",
            ),
            (
                "set = \"x\"\nsound = \"mid\"\nquiet = nan\nloud = 1",
                "numbers",
            ),
            (
                "set = \"x\"\nsound = \"mid\"\nquiet = 0\nloud = inf",
                "numbers",
            ),
            (
                "set = \"scale\"\non = \"kick\"\nkeys = [{ beat = 0, to = 2 }]",
                "the last key must be 1",
            ),
            (
                "set = \"x\"\non = \"kick\"\nkeys = [{ beat = 0, to = 1 }]",
                "the last key must be 0",
            ),
            (
                "set = \"opacity\"\non = \"kick\"\nkeys = [{ beat = 0, to = 0 }]",
                "the last key must be 1",
            ),
            ("set = \"x\"\non = \"kick\"\nkeys = []", "no keys"),
        ] {
            let error = own(&format!("[[whole]]\n{lane}")).unwrap_err();
            assert!(error.contains("`whole` lane 1"), "{error}");
            assert!(error.contains(reason), "{lane}: {error}");
        }
        for (detail, reason) in [
            ("each = { beat = -1 }", "`each`"),
            ("across = { second = nan }", "`across`"),
            ("repeat = { beat = 0 }", "`repeat`"),
            ("repeat = { beat = nan }", "`repeat`"),
            ("every = { beat = 0 }", "`every`"),
            ("every = { second = inf }", "`every`"),
            ("length = 0", "`length`"),
            ("length = nan", "`length`"),
        ] {
            let keys = "keys = [{ beat = 0, to = 1 }]";
            let error = own(&format!("[[words]]\nset = \"wave\"\n{detail}\n{keys}")).unwrap_err();
            assert!(error.contains(reason), "{detail}: {error}");
        }
    }
}
