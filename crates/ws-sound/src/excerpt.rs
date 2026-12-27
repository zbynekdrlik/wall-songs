//! A piece of a recording for a person to listen to, small enough for the internet.

use crate::filter::{Filter, under};
use crate::pieces::{Cut, join};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::io::Cursor;

/// The highest tone that is kept. Nobody hears higher ones, and with fewer samples a second they
/// would come back as tones that were never played.
const HIGHEST: f64 = 20_000.0;

/// A sample as a WAV file of 16 bits has it.
pub(crate) fn sample(value: f32) -> i16 {
    (value.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

/// Left and right, [`Excerpt::RATE`] times a second.
#[derive(Debug, Clone, PartialEq)]
pub struct Excerpt(Vec<[f32; 2]>);

impl Excerpt {
    /// Samples a second.
    pub const RATE: u32 = 48_000;

    /// Reads pieces of files that follow each other. One channel is heard on both sides, of more
    /// than two the first two are.
    pub fn read(cuts: &[Cut]) -> Result<Excerpt, String> {
        let mut sound = join(cuts)?;
        let step = f64::from(sound.rate) / f64::from(Excerpt::RATE);
        let mut filters: Option<[[Filter; 2]; 2]> =
            (step > 1.0).then(|| [(); 2].map(|()| under(HIGHEST, f64::from(sound.rate))));
        let mut frame = vec![0.0; sound.channels];
        // The next moment of all channels; `None` at the end.
        let mut next = || -> Result<Option<[f64; 2]>, String> {
            for sample in &mut frame {
                let Some(read) = sound.samples.next() else {
                    return Ok(None);
                };
                *sample = f64::from(read.map_err(|e| e.to_string())?);
            }
            let mut now = [frame[0], frame[1 % frame.len()]];
            for (sample, filters) in now.iter_mut().zip(filters.iter_mut().flatten()) {
                *sample = filters.iter_mut().fold(*sample, |s, f| f.pass(s));
            }
            Ok(Some(now))
        };
        let mut frames = Vec::new();
        let (mut before, mut number, mut place) = ([0.0; 2], 0.0, 0.0);
        while let Some(now) = next()? {
            // The new samples between the one before and this one lie on a line between them.
            while place <= number {
                let part = place - number + 1.0;
                frames.push([0, 1].map(|i| (before[i] + (now[i] - before[i]) * part) as f32));
                place = frames.len() as f64 * step;
            }
            before = now;
            number += 1.0;
        }
        Ok(Excerpt(frames))
    }

    pub(crate) fn frames(&self) -> &[[f32; 2]] {
        &self.0
    }

    /// Both sides together, [`Excerpt::RATE`] times a second.
    pub fn mono(&self) -> Vec<f32> {
        let frames = self.0.iter();
        frames.map(|[left, right]| (left + right) / 2.0).collect()
    }

    pub fn seconds(&self) -> f64 {
        self.0.len() as f64 / f64::from(Excerpt::RATE)
    }

    fn first(&self, seconds: f64) -> &[[f32; 2]] {
        let count = (seconds * f64::from(Excerpt::RATE)).round() as usize;
        &self.0[..count.min(self.0.len())]
    }

    /// The largest sample of its first seconds, from 0 to 1.
    pub fn peak(&self, seconds: f64) -> f32 {
        let samples = self.first(seconds).as_flattened().iter();
        samples.fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    /// Its first seconds as a WAV file of 16 bits.
    pub fn wav(&self, seconds: f64) -> Result<Vec<u8>, String> {
        let spec = WavSpec {
            channels: 2,
            sample_rate: Excerpt::RATE,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut file = Cursor::new(Vec::new());
        let written = WavWriter::new(&mut file, spec).and_then(|mut wav| {
            for one in self.first(seconds).as_flattened() {
                wav.write_sample(sample(*one))?;
            }
            wav.finalize()
        });
        written.map_err(|e| e.to_string())?;
        Ok(file.into_inner())
    }
}
