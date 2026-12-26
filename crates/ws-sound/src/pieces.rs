//! Samples out of sound files, a whole one or pieces read without the rest: a recording has
//! gigabytes, and a person waits for the few seconds of one phrase.

use hound::{SampleFormat, WavIntoSamples, WavReader};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

/// A stretch of a WAV file, in seconds from its start.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    pub file: PathBuf,
    pub from: f64,
    pub to: f64,
}

/// How long a WAV file is. One that is still being written is as long as its header says: up to
/// there it is whole.
pub fn seconds(file: &Path) -> Result<f64, String> {
    let open = open(file)?;
    Ok(f64::from(open.duration()) / f64::from(open.spec().sample_rate))
}

pub fn open(file: &Path) -> Result<WavReader<BufReader<File>>, String> {
    WavReader::open(file).map_err(|e| named(file, e))
}

pub fn named(file: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", file.display())
}

/// The samples of a file from where it stands: all channels in turn, from -1 to 1.
pub enum Samples<R> {
    Float(WavIntoSamples<R, f32>),
    /// With the largest one there can be.
    Int(WavIntoSamples<R, i32>, f32),
}

impl<R: Read> Samples<R> {
    pub fn of(file: WavReader<R>) -> Samples<R> {
        let spec = file.spec();
        match spec.sample_format {
            SampleFormat::Float => Samples::Float(file.into_samples()),
            SampleFormat::Int => {
                let full = 2_f32.powi(i32::from(spec.bits_per_sample) - 1);
                Samples::Int(file.into_samples(), full)
            }
        }
    }
}

impl<R: Read> Iterator for Samples<R> {
    type Item = hound::Result<f32>;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Samples::Float(samples) => samples.next(),
            Samples::Int(samples, full) => {
                let sample = samples.next()?;
                Some(sample.map(|sample| sample as f32 / *full))
            }
        }
    }
}

/// Pieces of files that follow each other, as one sound.
pub struct Joined<I> {
    /// Samples a second.
    pub rate: u32,
    pub channels: usize,
    pub samples: I,
}

/// Opens the pieces. Only they are read, whatever is around them.
pub fn join(
    cuts: &[Cut],
) -> Result<Joined<impl Iterator<Item = hound::Result<f32>> + use<>>, String> {
    let mut kind = None;
    let mut pieces = Vec::new();
    for Cut { file, from, to } in cuts {
        let mut open = open(file)?;
        let spec = open.spec();
        let its = (spec.sample_rate, usize::from(spec.channels));
        if *kind.get_or_insert(its) != its {
            return Err(named(file, "it is of another kind than the file before"));
        }
        let frame = |seconds: &f64| {
            let frame = (seconds * f64::from(spec.sample_rate)).round() as u32;
            frame.min(open.duration())
        };
        let (from, to) = (frame(from), frame(to));
        open.seek(from).map_err(|e| named(file, e))?;
        let count = to.saturating_sub(from) as usize * its.1;
        pieces.push(Samples::of(open).take(count));
    }
    let (rate, channels) = kind.ok_or("there is no sound")?;
    Ok(Joined {
        rate,
        channels,
        samples: pieces.into_iter().flatten(),
    })
}

/// How loud these pieces are, in so many equal parts: the largest sample of each, from 0 to 1.
pub fn loudness(cuts: &[Cut], parts: usize) -> Result<Vec<f32>, String> {
    let sound = join(cuts)?;
    let seconds: f64 = cuts.iter().map(|cut| cut.to - cut.from).sum();
    let samples = seconds * f64::from(sound.rate) * sound.channels as f64;
    let each = samples / parts as f64;
    let mut loud = vec![0.0_f32; parts];
    for (number, sample) in sound.samples.enumerate() {
        let sample = sample.map_err(|e| e.to_string())?;
        // The files are cut at whole samples, so the last one can be just behind the end.
        if let Some(most) = loud.get_mut((number as f64 / each) as usize) {
            *most = most.max(sample.abs());
        }
    }
    Ok(loud)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{WavSpec, WavWriter};

    /// 1000 samples a second on two channels: a second as loud as each number, on the right.
    fn file(name: &str, seconds: &[f32]) -> PathBuf {
        let name = format!("wall-songs-{}-{name}.wav", std::process::id());
        let path = std::env::temp_dir().join(name);
        let spec = WavSpec {
            channels: 2,
            sample_rate: 1_000,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        };
        let mut wav = WavWriter::create(&path, spec).unwrap();
        for loud in seconds {
            for number in 0..1_000 {
                wav.write_sample(0.0_f32).unwrap();
                let sample = if number == 500 { -loud } else { 0.0 };
                wav.write_sample(sample).unwrap();
            }
        }
        wav.finalize().unwrap();
        path
    }

    #[test]
    fn the_loudness_is_told_in_equal_parts_over_all_pieces() {
        let first = file("first", &[0.1, 0.2, 0.3]);
        let second = file("second", &[0.4, 0.5]);
        let cut = |file: &PathBuf, from, to| Cut {
            file: file.clone(),
            from,
            to,
        };
        let both = [cut(&first, 1.0, 3.0), cut(&second, 0.0, 2.0)];
        assert_eq!(loudness(&both, 4).unwrap(), [0.2, 0.3, 0.4, 0.5]);
        assert_eq!(loudness(&both, 2).unwrap(), [0.3, 0.5]);
        assert_eq!(loudness(&both[1..], 4).unwrap(), [0.0, 0.4, 0.0, 0.5]);
        assert_eq!(loudness(&both, 0).unwrap(), []);
        assert!(loudness(&[], 4).is_err());
        for file in [first, second] {
            std::fs::remove_file(file).unwrap();
        }
    }
}
