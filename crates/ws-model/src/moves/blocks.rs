//! When each motion of a phrase works, for whoever moves it by hand on a timeline.

use super::{Frame, Move, Moves, Source};
use crate::motion::{Lanes, Library, Uses};
use serde::Deserialize;

/// How a motion goes with the length of its phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// It does its work once and is done.
    Comes,
    /// It goes on to the end of the phrase: it follows the sound, or comes again and again.
    Lasts,
    /// It is counted from the end of the phrase.
    Leaves,
}

/// When a motion works, in seconds from the start of the phrase. A motion that takes longer than
/// the phrase ends behind it, and one that leaves can begin before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub from: f64,
    pub to: f64,
    pub kind: Kind,
    /// Its `delay` changes something; it has no effect on what leaves or only follows the sound.
    pub shifts: bool,
}

/// The blocks of one phrase.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocks {
    /// Of the phrase, in seconds.
    pub length: f64,
    /// Of the named motions in their order. `None` when nothing of a motion is left, because its
    /// lanes are for other parts of the text, `without` takes them away, or they leave with the
    /// end of a phrase that has none of its own.
    pub named: Vec<Option<Block>>,
    /// Which of them would do something if the phrase did not jump with the band: all they have
    /// is a light that blinks.
    pub dark: Vec<bool>,
    /// Of the lanes that only this phrase has, all together.
    pub own: Option<Block>,
}

impl Blocks {
    /// `length` is how long the phrase is on, in seconds, also when `frame` does not know it.
    pub fn new(
        uses: &Uses,
        library: &Library,
        own: &Lanes,
        frame: &Frame,
        length: f64,
    ) -> Result<Blocks, String> {
        let jumps = uses.jump(library, frame.bpm);
        let block = |used, jumps| -> Result<Option<Block>, String> {
            let mut moves = Moves::none();
            moves.add_named(used, library, frame, jumps)?;
            Ok(moves.block(length))
        };
        let (mut named, mut dark) = (Vec::new(), Vec::new());
        for used in &uses.0 {
            let there = block(used, jumps)?;
            dark.push(jumps && there.is_none() && block(used, false)?.is_some());
            named.push(there);
        }
        let mut moves = Moves::none();
        moves.add_own(own, frame)?;
        Ok(Blocks {
            length,
            named,
            dark,
            own: moves.block(length),
        })
    }
}

impl Moves {
    /// Everything here as one block.
    fn block(&self, length: f64) -> Option<Block> {
        let blocks = self.all().filter_map(|one| one.block(length));
        let block = blocks.reduce(|a, b| Block {
            // What moves with the delay counts: a glow that follows the band all the time would
            // hide when the rest begins.
            from: match (a.shifts, b.shifts) {
                (true, false) => a.from,
                (false, true) => b.from,
                _ => a.from.min(b.from),
            },
            to: a.to.max(b.to),
            kind: if a.kind == b.kind {
                a.kind
            } else {
                Kind::Lasts
            },
            shifts: a.shifts || b.shifts,
        })?;
        Some(match block.kind {
            Kind::Lasts => Block {
                to: length,
                ..block
            },
            _ => block,
        })
    }
}

impl Move {
    /// `None` when it moves no part of the text, or waits for an end that nobody knows.
    fn block(&self, length: f64) -> Option<Block> {
        let starts = self.starts.iter().flatten().copied();
        let first = starts.clone().reduce(f64::min)?;
        let last = starts.reduce(f64::max)?;
        let (from, to, kind, shifts) = match &self.source {
            Source::Keys { points, repeat } => {
                let from = first + points.first()?.at;
                match repeat {
                    None => (from, last + points.last()?.at, Kind::Comes, true),
                    Some(_) => (from, length, Kind::Lasts, true),
                }
            }
            Source::Leave { end: None, .. } => return None,
            Source::Leave { points, .. } => {
                let [from, to] = [first + points.first()?.at, last + points.last()?.at];
                (length + from, length + to, Kind::Leaves, false)
            }
            Source::Sound { .. } => (first, length, Kind::Lasts, false),
            Source::Hits { .. } => (first, length, Kind::Lasts, true),
        };
        Some(Block {
            from,
            to,
            kind,
            shifts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lane::{At, Property};
    use crate::motion::{Motions, Use};

    /// One beat is half a second.
    const FRAME: Frame = Frame {
        words: 4,
        letters: 10,
        bpm: 120.0,
        seconds: Some(4.0),
        sung: None,
    };

    /// The blocks of a motion `go` with these lanes, used in this way.
    fn blocks(lanes: &str, used: Use, own: &str) -> Result<Blocks, String> {
        blocks_in(&FRAME, lanes, used, own)
    }

    fn blocks_in(frame: &Frame, lanes: &str, used: Use, own: &str) -> Result<Blocks, String> {
        let motions: Motions = toml::from_str(&format!("[go]\n{lanes}")).unwrap();
        let library = Library::shipped().with(&motions);
        let own = toml::from_str(own).unwrap();
        Blocks::new(&Uses(vec![used]), &library, &own, frame, 4.0)
    }

    fn block(lanes: &str, used: Use) -> Option<Block> {
        let blocks = blocks(lanes, used, "").unwrap();
        assert_eq!((blocks.length, blocks.own), (4.0, None));
        blocks.named[0]
    }

    fn is(from: f64, to: f64, kind: Kind, shifts: bool) -> Option<Block> {
        Some(Block {
            from,
            to,
            kind,
            shifts,
        })
    }

    const COMES: &str = "[[go.words]]\nset = \"x\"\neach = { second = 0.25 }\n\
                         keys = [{ second = 0.5, to = 0 }, { second = 1, to = 1 }]";

    #[test]
    fn a_light_that_is_silent_because_the_phrase_jumps_is_told() {
        let of = |names: &[&str]| {
            let uses = Uses(names.iter().map(|name| Use::of(name)).collect());
            let own = Lanes::default();
            Blocks::new(&uses, &Library::shipped(), &own, &FRAME, 4.0).unwrap()
        };
        let both = of(&["land", "breathe", "punch", "flash", "leave"]);
        assert_eq!(both.dark, [false, false, false, true, false]);
        assert_eq!(both.named.iter().filter(|one| one.is_none()).count(), 1);
        let light = of(&["land", "breathe", "flash", "leave"]);
        assert_eq!(light.dark, [false; 4]);
        assert!(light.named.iter().all(Option::is_some));
        // Nothing to do for another reason is something else.
        let nothing = blocks(
            "[[go.words]]\nset = \"y\"\nonly = 9\nkeys = [{ beat = 0, to = 1 }]",
            Use::of("go"),
            "",
        );
        let nothing = nothing.unwrap();
        assert_eq!((nothing.named, nothing.dark), (vec![None], vec![false]));
    }

    #[test]
    fn what_comes_is_done_when_its_last_part_is_there() {
        let used = || Use::of("go");
        assert_eq!(block(COMES, used()), is(0.5, 1.75, Kind::Comes, true));
        let fast = Use {
            speed: 2.0,
            ..used()
        };
        assert_eq!(block(COMES, fast), is(0.25, 0.875, Kind::Comes, true));
        // A beat is half a second; the speed does not change how late it starts.
        let late = Use {
            speed: 2.0,
            delay: At::Beat(3.0),
            ..used()
        };
        assert_eq!(block(COMES, late), is(1.75, 2.375, Kind::Comes, true));
        // It may take longer than the phrase.
        let slow = Use {
            speed: 0.25,
            ..used()
        };
        assert_eq!(block(COMES, slow), is(2.0, 7.0, Kind::Comes, true));
    }

    #[test]
    fn the_first_part_begins_and_the_last_one_ends() {
        let last = COMES.to_string() + "\norder = \"last\"";
        let expected = is(0.5, 1.75, Kind::Comes, true);
        assert_eq!(block(&last, Use::of("go")), expected);
        let some = COMES.to_string() + "\nonly = [2, 4]";
        let expected = is(0.5, 1.25, Kind::Comes, true);
        assert_eq!(block(&some, Use::of("go")), expected);
    }

    #[test]
    fn what_leaves_is_counted_from_the_end() {
        let leaves = "[[go.words]]\nset = \"x\"\neach = { second = 0.25 }\n\
                      leave = [{ second = -1, to = 0 }, { second = -0.5, to = 1 }]";
        let used = Use {
            delay: At::Beat(3.0),
            ..Use::of("go")
        };
        assert_eq!(block(leaves, used), is(2.25, 3.5, Kind::Leaves, false));
        let long = Use {
            speed: 0.25,
            ..Use::of("go")
        };
        assert_eq!(block(leaves, long), is(-3.0, 2.0, Kind::Leaves, false));
    }

    #[test]
    fn nothing_leaves_a_phrase_without_an_end_of_its_own() {
        let open = Frame {
            seconds: None,
            ..FRAME
        };
        let leaves = "[[go.letters]]\nset = \"glow\"\n\
                      leave = [{ second = -1, to = 0 }, { second = 0, to = 1 }]";
        let named = |lanes: &str| {
            let blocks = blocks_in(&open, lanes, Use::of("go"), "").unwrap();
            blocks.named[0]
        };
        assert_eq!(named(leaves), None);
        // What comes does it all the same.
        let both = format!("{COMES}\n{leaves}");
        assert_eq!(named(&both), is(0.5, 1.75, Kind::Comes, true));
    }

    #[test]
    fn what_repeats_or_follows_the_band_goes_on_to_the_end() {
        let late = || Use {
            delay: At::Beat(1.0),
            ..Use::of("go")
        };
        let keys = "keys = [{ second = 0.25, to = 1 }, { second = 1, to = 0 }]";
        let repeats = format!(
            "[[go.words]]\nset = \"x\"\neach = {{ beat = 1 }}\nrepeat = {{ beat = 2 }}\n{keys}"
        );
        assert_eq!(block(&repeats, late()), is(0.75, 4.0, Kind::Lasts, true));
        let hits =
            format!("[[go.words]]\nset = \"x\"\non = \"kick\"\neach = {{ beat = 1 }}\n{keys}");
        assert_eq!(block(&hits, late()), is(0.5, 4.0, Kind::Lasts, true));
        let sound = "[[go.whole]]\nset = \"glow\"\nsound = \"low\"\nquiet = 0\nloud = 1";
        assert_eq!(block(sound, late()), is(0.0, 4.0, Kind::Lasts, false));
    }

    #[test]
    fn a_motion_with_several_lanes_is_one_block() {
        let lanes = |more: &str| {
            let first = "[[go.whole]]\nset = \"y\"\nkeys = [{ second = 1, to = 0 }, { second = 2, to = 1 }]";
            format!("{first}\n{COMES}\n{more}")
        };
        let used = || Use::of("go");
        assert_eq!(block(&lanes(""), used()), is(0.5, 2.0, Kind::Comes, true));
        let leaves = "[[go.letters]]\nset = \"glow\"\nleave = [{ second = -1, to = 0 }, { second = 0, to = 1 }]";
        assert_eq!(
            block(&lanes(leaves), used()),
            is(0.5, 4.0, Kind::Lasts, true)
        );
        let sound = "[[go.whole]]\nset = \"glow\"\nsound = \"low\"\nquiet = 0\nloud = 1";
        assert_eq!(
            block(&format!("{leaves}\n{sound}"), used()),
            is(0.0, 4.0, Kind::Lasts, false)
        );
        // The band is heard from the start, but the delay moves only the rest.
        let expected = is(0.5, 4.0, Kind::Lasts, true);
        assert_eq!(block(&format!("{sound}\n{COMES}"), used()), expected);
        assert_eq!(block(&format!("{COMES}\n{sound}"), used()), expected);
        // Lanes of letters are looked at after those of words.
        let letters = sound.replace("whole", "letters");
        assert_eq!(block(&format!("{COMES}\n{letters}"), used()), expected);
        let slow = Use {
            speed: 0.25,
            ..used()
        };
        let expected = is(2.0, 4.0, Kind::Lasts, true);
        assert_eq!(block(&format!("{sound}\n{COMES}"), slow), expected);
    }

    #[test]
    fn a_motion_without_a_lane_or_a_part_has_no_block() {
        let without = Use {
            without: vec![Property::X],
            ..Use::of("go")
        };
        assert_eq!(block(COMES, without), None);
        let fifth = COMES.to_string() + "\nonly = 5";
        assert_eq!(block(&fifth, Use::of("go")), None);
    }

    #[test]
    fn the_lanes_of_the_phrase_are_a_block_of_their_own() {
        let own = "[[whole]]\nset = \"y\"\nkeys = [{ beat = 1, to = 0 }, { beat = 2, to = 1 }]\n\
                   [[letters]]\nset = \"y\"\nonly = -1\nkeys = [{ beat = 5, to = 0 }]";
        let both = blocks(COMES, Use::of("go"), own).unwrap();
        assert_eq!(both.named, [is(0.5, 1.75, Kind::Comes, true)]);
        assert_eq!(both.own, is(0.5, 2.5, Kind::Comes, true));
    }

    #[test]
    fn a_mistake_is_told_as_for_the_picture() {
        let error = blocks(COMES, Use::of("none"), "").unwrap_err();
        assert!(error.contains("no motion \"none\""), "{error}");
        let own = "[[words]]\nset = \"x\"\nonly = 9\nkeys = [{ beat = 0, to = 0 }]";
        let error = blocks(COMES, Use::of("go"), own).unwrap_err();
        assert!(error.contains("`words` lane 1"), "{error}");
    }
}
