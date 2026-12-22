//! What the lanes make of one part (the phrase, a word, a letter) at one moment. Waves and
//! disorder end here as places and angles, so whoever draws does not have to know them.

use crate::lane::{Property, Side};
use crate::random::noise;
use std::f32::consts::TAU;

/// Where a part is, seen from where it stands when nothing moves it. Lengths in heights of a
/// capital letter, angles in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// To the right, up, towards the viewer.
    pub shift: [f32; 3],
    pub tilt: f32,
    pub turn: f32,
    pub roll: f32,
    pub scale: f32,
    pub spacing: f32,
}

/// How a part is painted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub opacity: f32,
    pub blur: f32,
    pub glow: f32,
    pub accent: f32,
    pub fill: f32,
    pub outline: f32,
    pub shadow: f32,
    pub split: f32,
    pub strips: f32,
    pub sparkles: f32,
    pub glitch: Glitch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glitch {
    pub far: f32,
    /// Another number, other slices.
    pub step: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub place: Place,
    pub paint: Paint,
    /// How much of the part is covered from the left, the bottom, the right and the top, from 0
    /// to 1.
    pub covered: [f32; 4],
}

/// The details of a lane that matter while it moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub from: Side,
    pub seed: u32,
    /// Seconds.
    pub every: f64,
    pub length: f32,
}

/// Which part it is and when.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub part: usize,
    /// Since the phrase began.
    pub seconds: f64,
}

/// The usual way from one letter to the next, to find out how steep a wave is.
const LETTER: f32 = 0.6;
/// How far a part turns when it is scattered or shaken by one height of a capital letter.
const SCATTER_TURN: f32 = 120.0;
const SHAKE_ROLL: f32 = 40.0;

impl Property {
    /// The value that changes nothing, for the properties of which there can be more or less.
    /// `None` for those that say whether the text can be seen: half of a fade is no fade.
    pub(crate) fn neutral(self) -> Option<f32> {
        match self {
            Property::Opacity | Property::Reveal => None,
            Property::Scale | Property::Fill | Property::Shadow => Some(1.0),
            _ => Some(0.0),
        }
    }
}

impl Look {
    /// A part no lane touches.
    pub const PLAIN: Look = Look {
        place: Place {
            shift: [0.0; 3],
            tilt: 0.0,
            turn: 0.0,
            roll: 0.0,
            scale: 1.0,
            spacing: 0.0,
        },
        paint: Paint {
            opacity: 1.0,
            blur: 0.0,
            glow: 0.0,
            accent: 0.0,
            fill: 1.0,
            outline: 0.0,
            shadow: 1.0,
            split: 0.0,
            strips: 0.0,
            sparkles: 0.0,
            glitch: Glitch {
                far: 0.0,
                step: 0.0,
            },
        },
        covered: [0.0; 4],
    };

    /// Adds what one lane says. What there can be more of is added; what is a part of the whole
    /// (opacity, scale, fill, shadow) is multiplied; of two covers the larger one counts.
    pub(crate) fn add(&mut self, set: Property, value: f32, shape: &Shape, spot: Spot) {
        let (place, paint) = (&mut self.place, &mut self.paint);
        let random = |what, step| noise(shape.seed, spot.part, what, step);
        let step = || (spot.seconds / shape.every).floor() as i64;
        match set {
            Property::X => place.shift[0] += value,
            Property::Y => place.shift[1] += value,
            Property::Z => place.shift[2] += value,
            Property::Scale => place.scale *= value.max(0.0),
            Property::Spacing => place.spacing += value,
            Property::Tilt => place.tilt += value,
            Property::Turn => place.turn += value,
            Property::Roll => place.roll += value,
            Property::Opacity => paint.opacity *= value.clamp(0.0, 1.0),
            Property::Blur => paint.blur += value.max(0.0),
            Property::Glow => paint.glow += value.max(0.0),
            Property::Accent => paint.accent += value,
            Property::Fill => paint.fill *= value.clamp(0.0, 1.0),
            Property::Outline => paint.outline += value.max(0.0),
            Property::Shadow => paint.shadow *= value.max(0.0),
            Property::Split => paint.split += value,
            Property::Strips => paint.strips += value.max(0.0),
            Property::Sparkles => paint.sparkles += value.max(0.0),
            Property::Reveal => {
                let hidden = 1.0 - value.clamp(0.0, 1.0);
                let covered = match shape.from {
                    Side::Left => [0.0, 0.0, hidden, 0.0],
                    Side::Right => [hidden, 0.0, 0.0, 0.0],
                    Side::Top => [0.0, hidden, 0.0, 0.0],
                    Side::Bottom => [0.0, 0.0, 0.0, hidden],
                    Side::Middle => [hidden / 2.0, 0.0, hidden / 2.0, 0.0],
                };
                for (side, covered) in self.covered.iter_mut().zip(covered) {
                    *side = side.max(covered);
                }
            }
            Property::Wave => {
                let turns = spot.seconds / shape.every;
                let phase = TAU * (turns.fract() as f32 - spot.part as f32 / shape.length);
                place.shift[1] += value * phase.sin();
                // The letter stands across the wave: where it falls to the right, it leans there.
                let slope = value * phase.cos() * TAU / (shape.length * LETTER);
                place.roll += slope.atan().to_degrees();
            }
            Property::Scatter => {
                for (axis, shift) in place.shift.iter_mut().enumerate() {
                    *shift += value * random(axis as u32, 0);
                }
                place.tilt += value * SCATTER_TURN * random(3, 0);
                place.turn += value * SCATTER_TURN * random(4, 0);
                place.roll += value * SCATTER_TURN * random(5, 0);
            }
            Property::Shake => {
                place.shift[0] += value * random(6, step());
                place.shift[1] += value * random(7, step());
                place.roll += value * SHAKE_ROLL * random(8, step());
            }
            Property::Glitch => {
                paint.glitch = paint.glitch.wider(Glitch {
                    far: value.abs(),
                    // Small enough to be exact in an f32.
                    step: noise(shape.seed, 0, 9, step()).abs() * 1000.0,
                });
            }
        }
    }
}

impl Glitch {
    fn wider(self, other: Glitch) -> Glitch {
        if other.far > self.far { other } else { self }
    }
}

impl Paint {
    /// The paint of a part inside this one, for example of a letter in its word.
    pub fn with(self, inner: Paint) -> Paint {
        Paint {
            opacity: self.opacity * inner.opacity,
            blur: self.blur + inner.blur,
            glow: self.glow + inner.glow,
            accent: self.accent + inner.accent,
            fill: self.fill * inner.fill,
            outline: self.outline + inner.outline,
            shadow: self.shadow * inner.shadow,
            split: self.split + inner.split,
            strips: self.strips + inner.strips,
            sparkles: self.sparkles + inner.sparkles,
            glitch: self.glitch.wider(inner.glitch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape {
        from: Side::Left,
        seed: 0,
        every: 1.0,
        length: 4.0,
    };

    fn look(lanes: &[(Property, f32)], part: usize, seconds: f64) -> Look {
        with(lanes, &SHAPE, part, seconds)
    }

    fn with(lanes: &[(Property, f32)], shape: &Shape, part: usize, seconds: f64) -> Look {
        let mut look = Look::PLAIN;
        for (set, value) in lanes {
            look.add(*set, *value, shape, Spot { part, seconds });
        }
        look
    }

    #[test]
    fn the_neutral_value_changes_nothing() {
        for set in [
            Property::X,
            Property::Y,
            Property::Z,
            Property::Scale,
            Property::Spacing,
            Property::Tilt,
            Property::Turn,
            Property::Roll,
            Property::Blur,
            Property::Glow,
            Property::Accent,
            Property::Fill,
            Property::Outline,
            Property::Shadow,
            Property::Scatter,
            Property::Shake,
            Property::Glitch,
            Property::Split,
            Property::Strips,
            Property::Sparkles,
            Property::Wave,
        ] {
            let neutral = set.neutral().unwrap();
            assert_eq!(look(&[(set, neutral)], 3, 0.3), Look::PLAIN, "{set:?}");
            assert_ne!(look(&[(set, 0.5)], 3, 0.3), Look::PLAIN, "{set:?}");
        }
        for set in [Property::Opacity, Property::Reveal] {
            assert_eq!(set.neutral(), None);
            assert_eq!(look(&[(set, 1.0)], 3, 0.3), Look::PLAIN, "{set:?}");
        }
    }

    #[test]
    fn two_lanes_of_one_property_add_up_or_multiply() {
        use Property::*;
        let twice = |set, value| look(&[(set, value), (set, value)], 0, 0.0);
        let place = |set, value| twice(set, value).place;
        let paint = |set, value| twice(set, value).paint;
        assert_eq!(place(X, 0.5).shift, [1.0, 0.0, 0.0]);
        assert_eq!(place(Y, 0.5).shift, [0.0, 1.0, 0.0]);
        assert_eq!(place(Z, -0.5).shift, [0.0, 0.0, -1.0]);
        assert_eq!(place(Spacing, 0.5).spacing, 1.0);
        let angles = |set| {
            let place = place(set, 10.0);
            [place.tilt, place.turn, place.roll]
        };
        assert_eq!(angles(Tilt), [20.0, 0.0, 0.0]);
        assert_eq!(angles(Turn), [0.0, 20.0, 0.0]);
        assert_eq!(angles(Roll), [0.0, 0.0, 20.0]);
        assert_eq!(place(Scale, 3.0).scale, 9.0);
        assert_eq!(paint(Opacity, 0.5).opacity, 0.25);
        assert_eq!(paint(Fill, 0.5).fill, 0.25);
        assert_eq!(paint(Shadow, 2.0).shadow, 4.0);
        assert_eq!(paint(Blur, 0.5).blur, 1.0);
        assert_eq!(paint(Glow, 0.5).glow, 1.0);
        assert_eq!(paint(Accent, 0.25).accent, 0.5);
        assert_eq!(paint(Outline, 0.25).outline, 0.5);
        assert_eq!(paint(Split, 0.25).split, 0.5);
        assert_eq!(paint(Strips, 0.25).strips, 0.5);
        assert_eq!(paint(Sparkles, 0.25).sparkles, 0.5);
    }

    #[test]
    fn values_that_make_no_sense_are_limited() {
        use Property::*;
        let paint = |set, value| look(&[(set, value)], 0, 0.0).paint;
        assert_eq!(paint(Opacity, 1.5).opacity, 1.0);
        assert_eq!(paint(Opacity, -1.0).opacity, 0.0);
        assert_eq!(paint(Fill, 1.5).fill, 1.0);
        for set in [Blur, Glow, Outline, Strips, Sparkles] {
            assert_eq!(paint(set, -1.0), Look::PLAIN.paint, "{set:?}");
        }
        assert_eq!(paint(Shadow, -1.0).shadow, 0.0);
        assert_eq!(look(&[(Scale, -1.0)], 0, 0.0).place.scale, 0.0);
        assert_eq!(look(&[(Reveal, 7.0)], 0, 0.0).covered, [0.0; 4]);
        assert_eq!(look(&[(Reveal, -7.0)], 0, 0.0).covered[2], 1.0);
    }

    #[test]
    fn a_cover_leaves_the_side_it_starts_from() {
        let covered = |from| {
            let shape = Shape { from, ..SHAPE };
            with(&[(Property::Reveal, 0.25)], &shape, 0, 0.0).covered
        };
        // Covered from the left, the bottom, the right, the top.
        assert_eq!(covered(Side::Left), [0.0, 0.0, 0.75, 0.0]);
        assert_eq!(covered(Side::Right), [0.75, 0.0, 0.0, 0.0]);
        assert_eq!(covered(Side::Top), [0.0, 0.75, 0.0, 0.0]);
        assert_eq!(covered(Side::Bottom), [0.0, 0.0, 0.0, 0.75]);
        assert_eq!(covered(Side::Middle), [0.375, 0.0, 0.375, 0.0]);
        let two = look(&[(Property::Reveal, 0.25), (Property::Reveal, 0.5)], 0, 0.0);
        assert_eq!(two.covered, [0.0, 0.0, 0.75, 0.0], "the larger one counts");
    }

    #[test]
    fn a_wave_travels_to_the_right_and_the_letters_lean_with_it() {
        // Four letters long, one wave a second.
        let at = |part, seconds| look(&[(Property::Wave, 0.5)], part, seconds).place;
        let high = |part, seconds| at(part, seconds).shift[1];
        assert!(
            (high(0, 0.25) - 0.5).abs() < 1e-6,
            "the first one is on top"
        );
        assert!((high(1, 0.5) - 0.5).abs() < 1e-6, "then the second one");
        let part = high(0, 1.0 / 12.0);
        assert!((part - 0.25).abs() < 1e-6, "on the way up: {part}");
        assert!((high(2, 0.75) - 0.5).abs() < 1e-6);
        assert!(
            (high(4, 0.25) - 0.5).abs() < 1e-5,
            "one wave further the same"
        );
        assert!((high(0, 7.25) - 0.5).abs() < 1e-5, "and every second again");
        // Part 1 is higher than part 2 when the top is at part 1/2: it falls to the right.
        let (left, right) = (at(1, 0.625), at(2, 0.625));
        assert!((left.shift[1] - right.shift[1]).abs() < 1e-5);
        assert!(left.roll < -20.0 && right.roll > 20.0, "{left:?} {right:?}");
        assert!(at(0, 0.25).roll.abs() < 1e-3, "on top it stands straight");
        assert!((at(0, 0.0).roll - 52.6).abs() < 0.1, "{:?}", at(0, 0.0));
    }

    #[test]
    fn scattered_parts_go_different_ways_and_stay_there() {
        let at = |part, seconds, value| look(&[(Property::Scatter, value)], part, seconds).place;
        let (first, second) = (at(0, 0.0, 1.0), at(1, 0.0, 1.0));
        for axis in 0..3 {
            assert!(first.shift[axis].abs() <= 1.0 && first.shift[axis] != 0.0);
            assert_ne!(first.shift[axis], second.shift[axis]);
        }
        let angles = [first.tilt, first.turn, first.roll];
        assert!(angles.iter().all(|a| a.abs() <= 120.0 && a.abs() > 1.0));
        assert!(angles[0] != angles[1] && angles[1] != angles[2]);
        assert_eq!(first, at(0, 9.0, 1.0), "the time changes nothing");
        assert_eq!(at(0, 0.0, 2.0).shift[1], 2.0 * first.shift[1]);
        assert_eq!(at(0, 0.0, 2.0).turn, 2.0 * first.turn);
        let other = Shape { seed: 1, ..SHAPE };
        assert_ne!(
            first,
            with(&[(Property::Scatter, 1.0)], &other, 0, 0.0).place
        );
    }

    #[test]
    fn shaken_parts_jump_and_stay_until_the_next_jump() {
        let at = |seconds| look(&[(Property::Shake, 0.2)], 0, seconds).place;
        assert_eq!(at(0.1), at(0.9));
        assert_ne!(at(0.9).shift, at(1.1).shift);
        let place = at(0.1);
        assert!(place.shift[0].abs() <= 0.2 && place.shift[1].abs() <= 0.2);
        assert!(place.shift[0] != place.shift[1] && place.shift[2] == 0.0);
        assert!(place.roll != 0.0 && place.roll.abs() <= 8.0);
        assert_eq!((place.tilt, place.turn), (0.0, 0.0));
    }

    #[test]
    fn a_glitch_tears_the_whole_text_the_same_way() {
        let at = |part, seconds| {
            look(&[(Property::Glitch, -0.3)], part, seconds)
                .paint
                .glitch
        };
        assert_eq!(at(0, 0.1).far, 0.3);
        assert_eq!(at(0, 0.1), at(5, 0.9), "every part, until the next jump");
        assert_ne!(at(0, 0.1).step, at(0, 1.1).step);
        assert!((0.0..=1000.0).contains(&at(0, 0.1).step));
        let two = look(&[(Property::Glitch, 0.3), (Property::Glitch, 0.1)], 0, 0.0);
        assert_eq!(two.paint.glitch.far, 0.3, "the wider one counts");
    }

    #[test]
    fn a_tuned_song_looks_the_same_in_the_next_version() {
        // The disorder a song was tuned with. A change of these numbers changes every song.
        let numbers = |set, value| {
            let look = look(&[(set, value)], 2, 0.5);
            let Place {
                tilt, turn, roll, ..
            } = look.place;
            let [x, y, z] = look.place.shift;
            [x, y, z, tilt, turn, roll, look.paint.glitch.step].map(|n| (n * 100.0).round() / 100.0)
        };
        assert_eq!(
            numbers(Property::Scatter, 1.0),
            [0.61, 0.49, -0.51, 17.11, -70.52, 6.64, 0.0]
        );
        assert_eq!(
            numbers(Property::Shake, 1.0),
            [0.42, -0.91, 0.0, 0.0, 0.0, 8.48, 0.0]
        );
        assert_eq!(
            numbers(Property::Glitch, 1.0),
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 490.21]
        );
        // It adds to what other lanes say.
        let both = look(&[(Property::X, 1.0), (Property::Shake, 1.0)], 2, 0.5);
        let shaken = look(&[(Property::Shake, 1.0)], 2, 0.5);
        assert_eq!(both.place.shift[0], 1.0 + shaken.place.shift[0]);
    }

    #[test]
    fn the_time_between_two_jumps_and_of_one_wave_can_be_set() {
        let shape = Shape {
            every: 0.5,
            ..SHAPE
        };
        let at = |set, seconds| with(&[(set, 0.2)], &shape, 1, seconds);
        for set in [Property::Shake, Property::Glitch] {
            assert_eq!(at(set, 0.55), at(set, 0.95), "{set:?}");
            assert_ne!(at(set, 0.45), at(set, 0.55), "{set:?}");
        }
        let high = |seconds| at(Property::Wave, seconds).place.shift[1];
        assert!((high(0.25) - 0.2).abs() < 1e-6, "{}", high(0.25));
        assert!((high(0.5) + 0.2).abs() < 1e-6, "{}", high(0.5));
    }

    #[test]
    fn a_letter_has_the_paint_of_its_word_and_its_own() {
        use Property::*;
        let all = |value| {
            let sets = [
                Opacity, Blur, Glow, Accent, Fill, Outline, Shadow, Split, Strips, Sparkles, Glitch,
            ];
            look(&sets.map(|set| (set, value)), 0, 0.0).paint
        };
        let both = all(0.5).with(all(0.25));
        for product in [both.opacity, both.fill, both.shadow] {
            assert_eq!(product, 0.125);
        }
        let sums = [
            both.blur,
            both.glow,
            both.accent,
            both.outline,
            both.split,
            both.strips,
            both.sparkles,
        ];
        assert_eq!(sums, [0.75; 7]);
        assert_eq!(both.glitch.far, 0.5);
        assert_eq!(all(0.25).with(all(0.5)).glitch.far, 0.5);
        assert_eq!(Look::PLAIN.paint.with(all(0.5)), all(0.5));
    }
}
