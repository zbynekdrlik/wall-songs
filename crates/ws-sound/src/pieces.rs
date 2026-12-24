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
