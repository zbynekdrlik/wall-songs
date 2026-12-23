//! A sound file, heard once from its start to its end.

use crate::ear::{Ear, later};

use hound::{SampleFormat, WavReader};
use std::io::Read;
use std::path::Path;
use ws_model::{Hits, Sound};

/// The values of a whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    /// Seconds from one value to the next.
    step: f64,
    /// `low`, `mid`, `high`, `level` and `mood` after every step.
    values: Vec<[f32; 5]>,
    /// The hits of the bass drum and the snare whenever there is a new one, with the step it was
    /// noticed in. Kept apart from the values because an evening has 100 times more of those.
    hits: [Vec<(usize, Hits)>; 2],
}

impl Recorded {
    /// Reads a WAV file: any number of channels, 16, 24 or 32 bits.
    pub fn read(path: &Path) -> Result<Recorded, String> {
        let named = |e: String| format!("{}: {e}", path.display());
        let file = WavReader::open(path).map_err(|e| named(e.to_string()))?;
        Recorded::of(file).map_err(named)
    }

    fn of(file: WavReader<impl Read>) -> Result<Recorded, String> {
        let spec = file.spec();
        if spec.sample_rate < Ear::LEAST_RATE {
            let (rate, least) = (spec.sample_rate, Ear::LEAST_RATE);
            return Err(format!(
                "{rate} samples a second are not enough, it takes {least} or more"
            ));
        }
        let channels = usize::from(spec.channels);
        match spec.sample_format {
            SampleFormat::Float => {
                let samples = file.into_samples::<f32>();
                Recorded::hear(spec.sample_rate, channels, samples)
            }
            SampleFormat::Int => {
                let full = 2_f32.powi(i32::from(spec.bits_per_sample) - 1);
                let samples = file.into_samples::<i32>();
                let samples = samples.map(|sample| sample.map(|s| s as f32 / full));
                Recorded::hear(spec.sample_rate, channels, samples)
            }
        }
        .map_err(|e| e.to_string())
    }

    /// Hears samples, `channels` of them at a time.
    fn hear<E>(
        rate: u32,
        channels: usize,
        mut samples: impl Iterator<Item = Result<f32, E>>,
    ) -> Result<Recorded, E> {
        let mut ear = Ear::new(rate);
        let step = ear.step();
        let mut values = Vec::new();
        let mut hits = [Vec::new(), Vec::new()];
        let mut last = Sound::SILENCE;
        while let Some(first) = samples.next() {
            let mut sum = first?;
            for _ in 1..channels {
                sum += samples.next().transpose()?.unwrap_or(0.0);
            }
            let Some(sound) = ear.hear(sum / channels as f32) else {
                continue;
            };
            let expected = later(&last, step);
            let news = [(sound.kick, expected.kick), (sound.snare, expected.snare)];
            for (list, (hits, expected)) in hits.iter_mut().zip(news) {
                if hits != expected {
                    list.push((values.len(), hits));
                }
            }
            let Sound {
                low,
                mid,
                high,
                level,
                mood,
                ..
            } = sound;
            values.push([low, mid, high, level, mood]);
            last = sound;
        }
        Ok(Recorded { step, values, hits })
    }

    /// What was heard up to this moment, in seconds from the start of the file: the same as when
    /// the sound had been playing. Before the start and after the end it is quiet.
    pub fn at(&self, seconds: f64) -> Sound {
        // The first values belong to the end of the first step.
        let step = (seconds / self.step).floor() - 1.0;
        if step < 0.0 {
            return Sound::SILENCE;
        }
        let step = step as usize;
        let Some(&[low, mid, high, level, mood]) = self.values.get(step) else {
            return Sound::SILENCE;
        };
        let [kick, snare] = self.hits.each_ref().map(|list| {
            let known = list.partition_point(|(noticed, _)| *noticed <= step);
            let (noticed, hits) = *list.get(known.checked_sub(1)?)?;
            Some((seconds - (noticed + 1) as f64 * self.step, hits))
        });
        let older = |hits: Option<(f64, Hits)>| {
            let (seconds, kick) = hits.unwrap_or_default();
            let sound = Sound {
                kick,
                ..Sound::SILENCE
            };
            later(&sound, seconds).kick
        };
        Sound {
            low,
            mid,
            high,
            level,
            mood,
            kick: older(kick),
            snare: older(snare),
        }
    }

    /// Its length in seconds.
    pub fn seconds(&self) -> f64 {
        self.values.len() as f64 * self.step
    }
}
