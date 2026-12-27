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
/// Below it there is nothing but noise of the numbers.
const FLOOR: f64 = f32::EPSILON as f64;

/// A sound of 48,000 samples a second as one of [`RATE`]. What is too high for that is taken out
/// first, else it would come back as another tone.
pub fn to_rate(sound: &[f32]) -> Vec<f32> {
    const DOWN: usize = 3;
    /// So far on each side of the middle nothing is left of the weights.
    const REACH: isize = 49;
    let weigh = |i: isize| {
        let x = i as f64;
        let cut = 0.94 / DOWN as f64;
        let wave = match i {
            0 => cut,
            _ => (std::f64::consts::PI * cut * x).sin() / (std::f64::consts::PI * x),
        };
        let window = (std::f64::consts::FRAC_PI_2 * x / REACH as f64).cos();
        (wave * window * window) as f32
    };
    let weights: Vec<f32> = (-REACH..=REACH).map(weigh).collect();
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
    /// The bins of each band, and how much it takes of them.
    bands: Vec<Vec<(usize, f64)>>,
}

impl Ear {
    pub fn new() -> Ear {
        let turn = 2.0 * std::f64::consts::PI / (LONG - 1) as f64;
        let hann = |i: usize| 0.5 - 0.5 * (turn * i as f64).cos();
        let fft = RealFftPlanner::new().plan_fft_forward(FFT);
        Ear {
            window: (0..LONG).map(|i| hann(i).powf(0.85)).collect(),
            bands: bands(fft.complex_len()),
            fft,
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
            // The window takes nothing of the first one, so what was before it does not matter.
            let mut before = 0.0;
            for ((to, one), window) in wave.iter_mut().zip(&piece).zip(&self.window) {
                let one = one - middle;
                *to = (one - 0.97 * before) * window;
                before = one;
            }
            let done = self.fft.process(&mut wave, &mut waves);
            done.expect("the buffers are those of the plan");
            for band in &self.bands {
                let its = band.iter().map(|(bin, much)| waves[*bin].norm_sqr() * much);
                let loud: f64 = its.sum();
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
fn bands(bins: usize) -> Vec<Vec<(usize, f64)>> {
    let mel = |hertz: f64| (1.0 + hertz / 700.0).ln();
    let (low, high) = (mel(20.0), mel(f64::from(RATE) / 2.0));
    let wide = (high - low) / (BANDS + 1) as f64;
    let band = |i: usize| {
        let left = low + wide * i as f64;
        let weigh = |bin: usize| {
            let its = mel(bin as f64 * f64::from(RATE) / FFT as f64);
            let (up, down) = ((its - left) / wide, (left + 2.0 * wide - its) / wide);
            let much = up.min(down);
            // Beside the triangle it would be less than nothing.
            much.is_sign_positive().then_some((bin, much))
        };
        (0..bins).filter_map(weigh).collect()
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
    #[test]
    fn two_looks_are_one_step_and_one_alone_is_none() {
        // It gets louder, so in no band are both the same.
        let sample = |i: u32| f64::from(i * i % 101) * f64::from(i * i) / 1e8;
        let sound: Vec<f32> = (0..720).map(|i| sample(i) as f32).collect();
        let mut ear = Ear::new();
        let step = ear.features(&sound[..560]);
        assert_eq!(step.len(), WIDE);
        assert_eq!(ear.features(&sound)[..], step[..]);
        assert!(ear.features(&sound[..559]).is_empty());
        // Of two numbers each is as far from the middle, which is the root of a half of what they
        // spread as a sample.
        let half = std::f32::consts::FRAC_1_SQRT_2;
        assert!(step.iter().all(|one| (one.abs() - half).abs() < 1e-4));
    }

    #[test]
    fn silence_is_as_loud_as_itself() {
        let features = Ear::new().features(&[0.0; 1_600]);
        assert_eq!(features, [0.0; 4 * WIDE]);
    }
}
