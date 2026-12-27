//! The arithmetic of the timeline: where a block stands, and what a drag of it means for the
//! motion. All times are in beats from the start of the phrase.

use ws_api::prepare::{Block, Kind, Shape, Used};

/// What is dragged stops at every quarter of a beat.
const STEP: f64 = 0.25;

/// A finger that only taps moves a little. In pixels.
pub const TAP: f64 = 6.0;

/// More numbers than this do not fit above a timeline.
const NUMBERS: f64 = 10.0;

/// What of a block is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// The whole block moves.
    Whole,
    /// What leaves gets longer or shorter at its beginning.
    Start,
    /// What comes does it at its end.
    End,
}

/// What of a block can be held.
pub fn grips(block: &Block) -> Vec<Grip> {
    let long = block.to > block.from;
    let mut grips = Vec::new();
    if block.shifts {
        grips.push(Grip::Whole);
    }
    match block.kind {
        Kind::Comes if long => grips.push(Grip::End),
        Kind::Leaves if long => grips.push(Grip::Start),
        _ => {}
    }
    grips
}

/// How many beats the timeline shows: everything that is on it, and some space to make the
/// phrase longer.
pub fn shown(shape: &Shape) -> f64 {
    let blocks = shape.blocks.iter().chain([&shape.own]).flatten();
    let last = blocks.map(|block| block.to).fold(shape.length, f64::max);
    (last * 1.15).max(last + 1.0).ceil()
}

/// A place on the timeline, as a part of its width in percent.
pub fn percent(beats: f64, shown: f64) -> f64 {
    (beats / shown * 100.0).clamp(0.0, 100.0)
}

/// How many beats a finger has moved. The timeline is `width` pixels wide.
pub fn beats(pixels: f64, width: f64, shown: f64) -> f64 {
    if width > 0.0 {
        return pixels / width * shown;
    }
    0.0
}

/// The beats that have a number above the timeline, and how far they are apart.
pub fn numbers(shown: f64) -> Vec<f64> {
    let mut step = 1.0;
    while shown / step > NUMBERS {
        step *= 2.0;
    }
    let count = (shown / step) as u32;
    (0..=count).map(|i| f64::from(i) * step).collect()
}

/// Where something stops that was dragged so far. It finds its old place again.
fn stop(was: f64, by: f64) -> f64 {
    if by.abs() < STEP / 2.0 {
        return was;
    }
    ((was + by) / STEP).round() * STEP
}

/// A motion after its block was dragged, and where the block is then as far as the page can
/// know. `length` is that of the phrase.
pub fn dragged(
    used: &Used,
    block: &Block,
    grip: Grip,
    by: f64,
    (length, shown): (f64, f64),
) -> (Used, Block) {
    let same = (used.clone(), *block);
    match grip {
        Grip::Whole => {
            let from = stop(block.from, by).min(shown - STEP);
            let delay = (used.delay + from - block.from).max(0.0);
            if delay == used.delay {
                return same;
            }
            let by = delay - used.delay;
            let to = match block.kind {
                Kind::Lasts => block.to,
                _ => block.to + by,
            };
            let block = Block {
                from: block.from + by,
                to,
                ..*block
            };
            (with(used, used.speed, delay), block)
        }
        Grip::End => {
            let to = stop(block.to, by).min(shown).max(block.from + STEP);
            if to == block.to {
                return same;
            }
            // The keys of a motion count from its delay, and its speed divides them.
            let [first, last] = [block.from, block.to].map(|at| (at - used.delay) * used.speed);
            // Slower than this it could not be done in time even without a delay. Then it begins
            // a little later.
            let speed = ((last - first) / (to - block.from)).max(last / to);
            let delay = (block.from - first / speed).max(0.0);
            let used = with(used, speed, delay);
            let from = used.delay + first / used.speed;
            (used, Block { from, to, ..*block })
        }
        Grip::Start => {
            let from = stop(block.from, by).clamp(0.0, (block.to - STEP).max(0.0));
            if from == block.from {
                return same;
            }
            // Here everything counts from the end of the phrase.
            let speed = used.speed * (length - block.from) / (length - from);
            let used_now = with(used, speed, used.delay);
            let to = length - (length - block.to) * used.speed / used_now.speed;
            (used_now, Block { from, to, ..*block })
        }
    }
}

/// The length of a phrase after its end was dragged.
pub fn longer(length: f64, by: f64, shown: f64) -> f64 {
    stop(length, by).clamp(STEP, shown)
}

/// Speed and delay as a person would write them. What is still the same keeps all its digits:
/// the service would take fewer for a change.
fn with(used: &Used, speed: f64, delay: f64) -> Used {
    let digits = 3 - speed.log10().floor() as i32;
    let new = |now, was, digits| match rounded(now, 6) == rounded(was, 6) {
        true => was,
        false => rounded(now, digits),
    };
    Used {
        speed: new(speed, used.speed, digits),
        delay: new(delay, used.delay, 3),
        ..used.clone()
    }
}

fn rounded(value: f64, digits: i32) -> f64 {
    let all = 10_f64.powi(digits);
    (value * all).round() / all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(from: f64, to: f64, kind: Kind) -> Block {
        let shifts = kind != Kind::Leaves;
        Block {
            from,
            to,
            kind,
            shifts,
        }
    }

    fn used(speed: f64, delay: f64) -> Used {
        Used {
            was: Some(0),
            name: "land".into(),
            strength: 0.5,
            speed,
            delay,
        }
    }

    /// The phrase has 8 beats and the timeline 10.
    fn drag(used: &Used, block: &Block, grip: Grip, by: f64) -> (f64, f64, [f64; 2]) {
        let (now, moved) = dragged(used, block, grip, by, (8.0, 10.0));
        assert_eq!((moved.kind, moved.shifts), (block.kind, block.shifts));
        let rest = (now.was, &*now.name, now.strength);
        assert_eq!(rest, (Some(0), "land", 0.5));
        (now.speed, now.delay, [moved.from, moved.to])
    }

    #[test]
    fn a_block_can_be_held_where_it_can_be_changed() {
        use Kind::*;
        assert_eq!(grips(&block(1.0, 2.0, Comes)), [Grip::Whole, Grip::End]);
        assert_eq!(grips(&block(1.0, 1.0, Comes)), [Grip::Whole]);
        assert_eq!(grips(&block(1.0, 8.0, Lasts)), [Grip::Whole]);
        assert_eq!(grips(&block(6.0, 8.0, Leaves)), [Grip::Start]);
        assert_eq!(grips(&block(8.0, 8.0, Leaves)), []);
        let sound = Block {
            shifts: false,
            ..block(0.0, 8.0, Lasts)
        };
        assert_eq!(grips(&sound), []);
    }

    #[test]
    fn a_whole_block_moves_the_delay() {
        let comes = block(1.0, 3.0, Kind::Comes);
        let of = |by| drag(&used(2.0, 0.5), &comes, Grip::Whole, by);
        assert_eq!(of(1.5), (2.0, 2.0, [2.5, 4.5]));
        assert_eq!(of(1.6), (2.0, 2.0, [2.5, 4.5]), "a quarter of a beat");
        assert_eq!(of(-0.3), (2.0, 0.25, [0.75, 2.75]));
        assert_eq!(of(0.12), (2.0, 0.5, [1.0, 3.0]), "not far enough");
        assert_eq!(of(-0.12), (2.0, 0.5, [1.0, 3.0]));
        // A delay is never less than nothing: the motion itself begins half a beat later.
        assert_eq!(of(-9.0), (2.0, 0.0, [0.5, 2.5]));
        // Something of it stays on the timeline.
        assert_eq!(of(99.0), (2.0, 9.25, [9.75, 11.75]));
        // What goes on to the end does so also when it begins later.
        let lasts = block(1.0, 8.0, Kind::Lasts);
        let moved = drag(&used(1.0, 1.0), &lasts, Grip::Whole, 2.0);
        assert_eq!(moved, (1.0, 3.0, [3.0, 8.0]));
    }

    #[test]
    fn a_block_stops_at_a_quarter_or_where_it_was() {
        let comes = block(0.1, 0.9, Kind::Comes);
        let of = |by| drag(&used(1.0, 0.1), &comes, Grip::Whole, by).2[0];
        assert_eq!(of(0.12), 0.1);
        assert!((of(0.126) - 0.25).abs() < 1e-9);
        assert!((of(0.3) - 0.5).abs() < 1e-9);
        assert_eq!(
            [0.124, 0.125, -0.125].map(|by| stop(1.0, by)),
            [1.0, 1.25, 1.0]
        );
        assert_eq!(stop(1.0, -0.13), 0.75);
    }

    #[test]
    fn the_end_of_a_block_changes_the_speed() {
        // Its keys go from 0 to 2 beats.
        let comes = block(1.0, 3.0, Kind::Comes);
        let of = |by| drag(&used(1.0, 1.0), &comes, Grip::End, by);
        assert_eq!(of(2.0), (0.5, 1.0, [1.0, 5.0]));
        assert_eq!(of(-1.0), (2.0, 1.0, [1.0, 2.0]));
        assert_eq!(of(0.1), (1.0, 1.0, [1.0, 3.0]));
        assert_eq!(of(-9.0), (8.0, 1.0, [1.0, 1.25]), "it cannot be shorter");
        assert_eq!(of(99.0), (0.2222, 1.0, [1.0, 10.0]));
        // A speed that is there already counts as well.
        let fast = drag(&used(2.0, 1.0), &comes, Grip::End, 2.0);
        assert_eq!(fast, (1.0, 1.0, [1.0, 5.0]));
    }

    #[test]
    fn a_block_that_gets_longer_still_begins_where_it_was() {
        // Its first key is one beat after the delay: twice as slow that would be two.
        let comes = block(2.0, 4.0, Kind::Comes);
        let slow = drag(&used(1.0, 1.0), &comes, Grip::End, 2.0);
        assert_eq!(slow, (0.5, 0.0, [2.0, 6.0]));
        let fast = drag(&used(1.0, 1.0), &comes, Grip::End, -1.0);
        assert_eq!(fast, (2.0, 1.5, [2.0, 3.0]));
        // Without a delay to take from it begins later, and its end is where it was dragged.
        let slower = drag(&used(1.0, 1.0), &comes, Grip::End, 5.0);
        assert_eq!(slower, (0.3333, 0.0, [1.0 / 0.3333, 9.0]));
    }

    #[test]
    fn the_beginning_of_what_leaves_changes_its_speed() {
        // Three beats before the end it begins, one before the end it is done.
        let leaves = block(5.0, 7.0, Kind::Leaves);
        let of = |by| drag(&used(1.0, 0.0), &leaves, Grip::Start, by);
        assert_eq!(of(-3.0), (0.5, 0.0, [2.0, 6.0]));
        assert_eq!(of(0.1), (1.0, 0.0, [5.0, 7.0]));
        let (speed, _, [from, to]) = of(1.5);
        assert_eq!((speed, from), (2.0, 6.5));
        assert_eq!(to, 7.5);
        assert_eq!(of(9.0).2[0], 6.75, "a quarter of a beat stays");
        assert_eq!(of(-9.0).2[0], 0.0);
        assert_eq!(of(-4.0).0, 0.4286, "four digits are enough");
        // A speed that is there already counts as well.
        let fast = drag(&used(2.0, 0.0), &leaves, Grip::Start, -3.0);
        assert_eq!(fast, (1.0, 0.0, [2.0, 6.0]));
    }

    #[test]
    fn the_end_of_the_phrase_stops_at_a_quarter() {
        let of = |by| longer(8.1, by, 10.0);
        let ends = [0.1, 0.5, -2.0, -99.0, 99.0].map(of);
        assert_eq!(ends, [8.1, 8.5, 6.0, 0.25, 10.0]);
    }

    #[test]
    fn numbers_are_written_as_a_person_does() {
        let short = |speed, delay| {
            let used = with(&used(1.0, 0.0), speed, delay);
            (used.speed, used.delay)
        };
        assert_eq!(short(1.0 / 3.0, 1.0 / 3.0), (0.3333, 0.333));
        assert_eq!(short(200.0 / 3.0, 20.0 / 3.0), (66.67, 6.667));
        assert_eq!(short(1.0 / 30.0, 0.0), (0.033_33, 0.0));
        assert_eq!(short(1.0, 1.25), (1.0, 1.25));
    }

    #[test]
    fn what_is_not_dragged_keeps_all_its_digits() {
        // A tenth of a second in a song of 100 beats a minute.
        let delay = 0.1 * 100.0 / 60.0;
        let comes = block(delay, 2.0, Kind::Comes);
        let slower = drag(&used(1.0, delay), &comes, Grip::End, 1.0);
        assert_eq!((slower.0, slower.1), (0.6471, delay));
        // A motion that begins later than its delay needs another one then.
        let comes = block(delay + 1.0, 3.0, Kind::Comes);
        assert_eq!(drag(&used(1.0, delay), &comes, Grip::End, 0.5).1, 0.0);
        let moved = drag(&used(1.234_56, 1.0), &comes, Grip::Whole, 1.0);
        assert_eq!(moved.0, 1.234_56);
        let leaves = block(5.0, 7.0, Kind::Leaves);
        let slower = drag(&used(1.0, delay), &leaves, Grip::Start, -3.0);
        assert_eq!((slower.0, slower.1), (0.5, delay));
    }

    #[test]
    fn the_timeline_shows_everything_and_some_space() {
        let shape = |length: f64, ends: &[f64], own: Option<f64>| {
            let block = |to: &f64| Some(block(0.0, *to, Kind::Comes));
            let mut blocks: Vec<_> = ends.iter().map(block).collect();
            blocks.push(None);
            let own = own.as_ref().and_then(block);
            shown(&Shape {
                length,
                blocks,
                own,
                ..Shape::default()
            })
        };
        assert_eq!(shape(4.0, &[], None), 5.0);
        assert_eq!(shape(3.25, &[], None), 5.0, "at least one beat");
        assert_eq!(shape(4.0, &[2.0, 6.5], None), 8.0);
        assert_eq!(shape(4.0, &[2.0], Some(8.0)), 10.0);
        assert_eq!(shape(32.0, &[2.0], None), 37.0);
        assert_eq!(shape(4.5, &[2.0], None), 6.0);
    }

    #[test]
    fn a_place_is_a_part_of_the_width() {
        let of = |at| percent(at, 8.0);
        assert_eq!(
            [0.0, 2.0, 8.0, 9.0, -1.0].map(of),
            [0.0, 25.0, 100.0, 100.0, 0.0]
        );
        assert_eq!(beats(50.0, 400.0, 8.0), 1.0);
        assert_eq!(beats(-100.0, 400.0, 8.0), -2.0);
        assert_eq!(beats(50.0, 0.0, 8.0), 0.0, "it is not shown yet");
    }

    #[test]
    fn the_numbers_above_it_do_not_touch() {
        assert_eq!(numbers(5.0), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(numbers(10.0).len(), 11);
        assert_eq!(numbers(11.0), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(
            numbers(37.0),
            [0.0, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 28.0, 32.0, 36.0]
        );
    }
}
