//! Parts of a sound and their strength, sample by sample.

use std::f64::consts::{PI, SQRT_2};

/// Two halves of a filter of the fourth order that has no bump at its corner.
const HALVES: [f64; 2] = [0.541_196_1, 1.306_563];

/// A filter of the second order (R. Bristow-Johnson, "Audio EQ Cookbook").
#[derive(Debug, Clone)]
pub struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    before: [f64; 2],
}

impl Filter {
    fn new(b: [f64; 3], a: [f64; 3]) -> Filter {
        Filter {
            b: b.map(|b| b / a[0]),
            a: [a[1] / a[0], a[2] / a[0]],
            before: [0.0; 2],
        }
    }

    /// The cosine of the corner and what the cookbook calls alpha.
    fn corner(hertz: f64, q: f64, rate: f64) -> (f64, f64) {
        let (sin, cos) = (2.0 * PI * hertz / rate).sin_cos();
        (cos, sin / (2.0 * q))
    }

    /// Lets through what is above `hertz`.
    pub fn above(hertz: f64, q: f64, rate: f64) -> Filter {
        let (cos, alpha) = Filter::corner(hertz, q, rate);
        let side = (1.0 + cos) / 2.0;
        let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
        Filter::new([side, -2.0 * side, side], a)
    }

    /// Lets through what is below `hertz`.
    pub fn below(hertz: f64, q: f64, rate: f64) -> Filter {
        let (cos, alpha) = Filter::corner(hertz, q, rate);
        let side = (1.0 - cos) / 2.0;
        let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
        Filter::new([side, 2.0 * side, side], a)
    }

    /// Lets through what is around `hertz`, a quarter of a wave ahead of [`Filter::below`].
    fn around(hertz: f64, q: f64, rate: f64) -> Filter {
        let (cos, alpha) = Filter::corner(hertz, q, rate);
        let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
        Filter::new([alpha, 0.0, -alpha], a)
    }

    /// Makes everything well above `hertz` louder by `gain` decibels.
    fn brighter(hertz: f64, q: f64, gain: f64, rate: f64) -> Filter {
        let (cos, alpha) = Filter::corner(hertz, q, rate);
        let a = 10_f64.powf(gain / 40.0);
        let (more, less, bend) = (a + 1.0, a - 1.0, 2.0 * a.sqrt() * alpha);
        Filter::new(
            [
                a * (more + less * cos + bend),
                -2.0 * a * (less + more * cos),
                a * (more + less * cos - bend),
            ],
            [
                more - less * cos + bend,
                2.0 * (less - more * cos),
                more - less * cos - bend,
            ],
        )
    }

    pub fn pass(&mut self, sample: f64) -> f64 {
        let out = self.b[0] * sample + self.before[0];
        self.before[0] = rest(self.b[1] * sample - self.a[0] * out + self.before[1]);
        self.before[1] = rest(self.b[2] * sample - self.a[1] * out);
        out
    }
}

/// Everything between two pitches, steep on both sides.
pub fn between(from: f64, to: f64, rate: f64) -> Vec<Filter> {
    let above = HALVES.map(|q| Filter::above(from, q, rate));
    above.into_iter().chain(under(to, rate)).collect()
}

/// Everything under a pitch, as steep.
pub fn under(to: f64, rate: f64) -> [Filter; 2] {
    HALVES.map(|q| Filter::below(to, q, rate))
}

/// How the ear hears the whole: less of the deep bass, a little more of the high tones
/// (ITU-R BS.1770, the weighting of loudness meters).
pub fn loudness(rate: f64) -> Vec<Filter> {
    vec![
        Filter::brighter(1_681.97, 0.707_175, 3.999_84, rate),
        Filter::above(38.135_5, 0.500_327, rate),
    ]
}

/// The strength of what passes some filters: its mean square over the last few milliseconds.
#[derive(Debug, Clone)]
pub struct Strength {
    filters: Vec<Filter>,
    keep: f64,
    now: f64,
}

impl Strength {
    pub fn new(filters: Vec<Filter>, milliseconds: f64, rate: f64) -> Strength {
        Strength {
            filters,
            keep: keep(milliseconds / 1000.0, 1.0 / rate),
            now: 0.0,
        }
    }

    pub fn hear(&mut self, sample: f64) {
        let sample = self.filters.iter_mut().fold(sample, |s, f| f.pass(s));
        self.now = rest(towards(self.now, sample * sample, self.keep));
    }

    pub fn now(&self) -> f64 {
        self.now
    }
}

/// The strength of the bass. One wave of it takes 20 ms, and the square of a sample goes up and
/// down with it, which looks like hits. So two filters a quarter of a wave apart are squared
/// together, like the height and the speed of a swing: their sum stays level.
#[derive(Debug, Clone)]
pub struct Bass {
    band: Vec<Filter>,
    height: Filter,
    speed: Filter,
    keep: f64,
    now: f64,
}

impl Bass {
    pub fn new(from: f64, to: f64, milliseconds: f64, rate: f64) -> Bass {
        let q = 1.0 / SQRT_2;
        let middle = (from * to).sqrt();
        Bass {
            band: [Filter::above(from, q, rate)]
                .into_iter()
                .chain(under(to, rate))
                .collect(),
            height: Filter::below(middle, q, rate),
            speed: Filter::around(middle, q, rate),
            keep: keep(milliseconds / 1000.0, 1.0 / rate),
            now: 0.0,
        }
    }

    pub fn hear(&mut self, sample: f64) {
        let sample = self.band.iter_mut().fold(sample, |s, f| f.pass(s));
        let height = self.height.pass(sample) * SQRT_2;
        let speed = self.speed.pass(sample);
        // Both together are twice the mean square of a tone.
        let square = (height * height + speed * speed) / 2.0;
        self.now = rest(towards(self.now, square, self.keep));
    }

    pub fn now(&self) -> f64 {
        self.now
    }
}

/// In silence the values halve for ever, down to numbers so small that some processors are a
/// hundred times slower with them. What nobody could hear any more is nothing.
fn rest(value: f64) -> f64 {
    if value.abs() < 1e-30 { 0.0 } else { value }
}

/// How much of a value is left after `step` seconds when it sinks to about a third in `third`.
pub fn keep(third: f64, step: f64) -> f64 {
    (-step / third).exp()
}

/// A step from one value to another one that keeps this much of the old one.
pub fn towards(from: f64, to: f64, keep: f64) -> f64 {
    to + (from - to) * keep
}

/// Decibels as a ratio of strengths.
pub fn ratio(decibels: f64) -> f64 {
    10_f64.powf(decibels / 10.0)
}

/// A ratio of strengths in decibels.
pub fn decibels(ratio: f64) -> f64 {
    10.0 * ratio.log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The loudest and the quietest strength, in decibels under a full tone, once it is settled.
    fn strengths(mut hear: impl FnMut(f64) -> f64, hertz: f64) -> (f64, f64) {
        let tone = |i: usize| (2.0 * PI * hertz * i as f64 / RATE).sin();
        let all: Vec<f64> = (0..48_000).map(|i| hear(tone(i))).collect();
        let settled = all[24_000..].iter().map(|s| 10.0 * (2.0 * s).log10());
        settled.fold((f64::MIN, f64::MAX), |(top, bottom), s| {
            (top.max(s), bottom.min(s))
        })
    }

    #[test]
    fn a_band_lets_its_own_tones_through_and_no_others() {
        for (hertz, wanted) in [
            (600.0, 0.0),
            (300.0, -3.0),
            (150.0, -24.0),
            (2_000.0, -3.0),
            (4_000.0, -24.5),
        ] {
            let mut band = Strength::new(between(300.0, 2_000.0, RATE), 20.0, RATE);
            let hear = |sample| {
                band.hear(sample);
                band.now()
            };
            let (top, bottom) = strengths(hear, hertz);
            let middle = (top + bottom) / 2.0;
            assert!((middle - wanted).abs() < 0.6, "{hertz} Hz: {middle} dB");
        }
    }

    #[test]
    fn the_bass_is_level_where_a_plain_square_goes_up_and_down() {
        for (hertz, most) in [(45.0, 2.0), (60.0, 0.5), (75.0, 1.0)] {
            let mut bass = Bass::new(30.0, 130.0, 3.0, RATE);
            let hear = |sample| {
                bass.hear(sample);
                bass.now()
            };
            let (top, bottom) = strengths(hear, hertz);
            assert!(top - bottom < most, "{hertz} Hz: {bottom} to {top} dB");
            let middle = (top + bottom) / 2.0;
            assert!(middle.abs() < 1.5, "{hertz} Hz: {bottom} to {top} dB");
            let mut plain = Strength::new(between(30.0, 130.0, RATE), 3.0, RATE);
            let hear = |sample| {
                plain.hear(sample);
                plain.now()
            };
            let (top, bottom) = strengths(hear, hertz);
            assert!(top - bottom > most + 2.0, "{hertz} Hz: {bottom} to {top}");
        }
        let mut bass = Bass::new(30.0, 130.0, 3.0, RATE);
        let hear = |sample| {
            bass.hear(sample);
            bass.now()
        };
        assert!(strengths(hear, 400.0).0 < -40.0, "not a bass");
    }

    #[test]
    fn loudness_is_weighted_like_a_meter() {
        // The gains of ITU-R BS.1770 at these pitches.
        for (hertz, wanted) in [(38.0, -6.0), (100.0, -1.2), (1_000.0, 0.7), (10_000.0, 4.0)] {
            let mut whole = Strength::new(loudness(RATE), 60.0, RATE);
            let hear = |sample| {
                whole.hear(sample);
                whole.now()
            };
            let (top, bottom) = strengths(hear, hertz);
            let middle = (top + bottom) / 2.0;
            assert!((middle - wanted).abs() < 0.3, "{hertz} Hz: {middle} dB");
        }
    }

    #[test]
    fn after_a_while_of_silence_everything_rests() {
        let mut strength = Strength::new(between(30.0, 130.0, RATE), 3.0, RATE);
        let mut bass = Bass::new(30.0, 130.0, 3.0, RATE);
        for i in 0..240_000 {
            let sample = if i < 4_800 {
                (f64::from(i) * 0.01).sin()
            } else {
                0.0
            };
            strength.hear(sample);
            bass.hear(sample);
        }
        let filters = strength.filters.iter().chain(&bass.band);
        for filter in filters.chain([&bass.height, &bass.speed]) {
            assert_eq!(filter.before, [0.0; 2]);
        }
        assert_eq!((strength.now(), bass.now()), (0.0, 0.0));
        // A sound that is only just there stays, on both sides of nothing.
        let sounds = [1e-29, -1e-29, 1e-30, 1e-31];
        assert_eq!(sounds.map(rest), [1e-29, -1e-29, 1e-30, 0.0]);
    }

    #[test]
    fn a_strength_sinks_to_a_third_in_its_time() {
        let mut strength = Strength::new(Vec::new(), 10.0, RATE);
        for _ in 0..48_000 {
            strength.hear(1.0);
        }
        assert!((strength.now() - 1.0).abs() < 1e-9);
        for _ in 0..480 {
            strength.hear(0.0);
        }
        assert!((strength.now() - (-1.0_f64).exp()).abs() < 1e-9);
        assert_eq!(ratio(20.0), 100.0);
    }
}
