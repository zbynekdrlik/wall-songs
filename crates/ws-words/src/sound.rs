//! The sound as the network wants it: how loud each of eighty bands is, a hundred times a second,
//! two of those together. It has learned from the numbers of Kaldi, so they are made as there.

use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

/// Samples a second that the network has learned from.
pub const RATE: u32 = 16_000;
/// Numbers for one step.
pub(crate) const WIDE: usize = 2 * BANDS;

const BANDS: usize = 80;
/// 25 milliseconds are looked at, every 10 milliseconds.
const LONG: usize = 400;
const HOP: usize = 160;
const FFT: usize = 512;
const BINS: usize = FFT / 2 + 1;
/// Below it there is nothing but noise of the numbers.
const FLOOR: f64 = f32::EPSILON as f64;

/// A sound of 48,000 samples a second as one of [`RATE`]. What is too high for that is taken out
/// first, else it would come back as another tone.
pub fn to_rate(sound: &[f32]) -> Vec<f32> {
    const DOWN: usize = 3;
    /// On each side of the middle.
    const REACH: isize = 48;
    let weigh = |i: isize| {
        let x = i as f64;
        let cut = 0.94 / DOWN as f64;
        let wave = match i {
            0 => cut,
            _ => (std::f64::consts::PI * cut * x).sin() / (std::f64::consts::PI * x),
        };
        let window = (std::f64::consts::FRAC_PI_2 * x / (REACH + 1) as f64).cos();
        wave * window * window
    };
    let weights: Vec<f64> = (-REACH..=REACH).map(weigh).collect();
    let whole: f64 = weights.iter().sum();
    let weights: Vec<f32> = weights.iter().map(|one| (one / whole) as f32).collect();
    let at = |middle: usize| {
        let near = weights.iter().zip(-REACH..=REACH);
        let near = near.filter_map(|(weight, i)| {
            let sample = sound.get(middle.checked_add_signed(i)?)?;
            Some(weight * sample)
        });
        near.sum()
    };
    (0..sound.len()).step_by(DOWN).map(at).collect()
}

pub(crate) struct Ear {
    fft: Arc<dyn RealToComplex<f64>>,
    window: Vec<f64>,
    /// For each band its first bin and how much it takes of that one and those after it.
    bands: Vec<(usize, Vec<f64>)>,
}

impl Ear {
    pub fn new() -> Ear {
        let turn = 2.0 * std::f64::consts::PI / (LONG - 1) as f64;
        let hann = |i: usize| 0.5 - 0.5 * (turn * i as f64).cos();
        Ear {
            fft: RealFftPlanner::new().plan_fft_forward(FFT),
            window: (0..LONG).map(|i| hann(i).powf(0.85)).collect(),
            bands: bands(),
        }
    }

    /// [`WIDE`] numbers for each step. Each band is seen against itself over the whole sound.
    pub fn features(&mut self, sound: &[f32]) -> Vec<f32> {
        let count = sound
            .len()
            .checked_sub(LONG)
            .map_or(0, |rest| rest / HOP + 1);
        // Two and two go together.
        let count = count - count % 2;
        let mut features = Vec::with_capacity(count * BANDS);
        let mut wave = self.fft.make_input_vec();
        let mut waves = self.fft.make_output_vec();
        for piece in sound.windows(LONG).step_by(HOP).take(count) {
            let piece: Vec<f64> = piece.iter().map(|one| f64::from(*one) * 32_768.0).collect();
            let middle = piece.iter().sum::<f64>() / LONG as f64;
            wave.fill(0.0);
            let mut before = piece[0] - middle;
            for ((to, one), window) in wave.iter_mut().zip(&piece).zip(&self.window) {
                let one = one - middle;
                *to = (one - 0.97 * before) * window;
                before = one;
            }
            let done = self.fft.process(&mut wave, &mut waves);
            done.expect("the buffers are those of the plan");
            for (from, weights) in &self.bands {
                let power = waves[*from..].iter().map(|one| one.norm_sqr());
                let loud: f64 = weights.iter().zip(power).map(|(a, b)| a * b).sum();
                features.push(loud.max(FLOOR).ln());
            }
        }
        for band in 0..BANDS {
            let its = || features.iter().skip(band).step_by(BANDS);
            let mean = its().sum::<f64>() / count as f64;
            let apart = its().map(|one| (one - mean).powi(2));
            let spread = (apart.sum::<f64>() / (count as f64 - 1.0) + 1e-7).sqrt();
            for one in features.iter_mut().skip(band).step_by(BANDS) {
                *one = (*one - mean) / spread;
            }
        }
        features.into_iter().map(|one| one as f32).collect()
    }
}

/// Triangles that stand one beside another on the scale by which people hear how high a tone is.
fn bands() -> Vec<(usize, Vec<f64>)> {
    let mel = |hertz: f64| 1127.0 * (1.0 + hertz / 700.0).ln();
    let (low, high) = (mel(20.0), mel(f64::from(RATE) / 2.0));
    let wide = (high - low) / (BANDS + 1) as f64;
    let bin = |i: usize| mel(i as f64 * f64::from(RATE) / FFT as f64);
    let band = |i: usize| {
        let left = low + wide * i as f64;
        let weigh = |bin: f64| {
            let (up, down) = ((bin - left) / wide, (left + 2.0 * wide - bin) / wide);
            up.min(down).max(0.0)
        };
        let weights: Vec<f64> = (0..BINS).map(|i| weigh(bin(i))).collect();
        let first = weights.iter().position(|one| *one > 0.0).unwrap_or(0);
        let last = weights.iter().rposition(|one| *one > 0.0).unwrap_or(0);
        (first, weights[first..=last].to_vec())
    };
    (0..BANDS).map(band).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// How loud a tone is after it was brought to [`RATE`], away from the ends.
    fn loud(hertz: f64) -> f64 {
        let sample = |i: u32| (TAU * hertz * f64::from(i) / 48_000.0).sin() as f32;
        let sound = to_rate(&(0..48_000).map(sample).collect::<Vec<_>>());
        assert_eq!(sound.len(), RATE as usize);
        let middle = &sound[100..15_900];
        let power = middle
            .iter()
            .map(|one| f64::from(*one).powi(2))
            .sum::<f64>();
        (2.0 * power / middle.len() as f64).sqrt()
    }

    #[test]
    fn a_tone_keeps_its_strength_and_one_that_is_too_high_is_gone() {
        for hertz in [50.0, 1_000.0, 4_000.0, 6_500.0] {
            assert!((loud(hertz) - 1.0).abs() < 0.01, "{hertz}: {}", loud(hertz));
        }
        for hertz in [8_500.0, 9_000.0, 15_000.0, 17_000.0, 23_000.0] {
            assert!(loud(hertz) < 0.01, "{hertz}: {}", loud(hertz));
        }
    }

    #[test]
    fn every_third_sample_stays_in_its_place() {
        let mut sound = vec![0.0; 301];
        sound[150] = 1.0;
        let less = to_rate(&sound);
        assert_eq!(less.len(), 101);
        let most = less.iter().copied().fold(0.0, f32::max);
        assert_eq!(less[50], most);
        assert!((less.iter().sum::<f32>() - 1.0 / 3.0).abs() < 0.01);
        assert!((most * 3.0 - 0.94).abs() < 0.01, "{most}");
        assert!(to_rate(&[]).is_empty());
    }
}
