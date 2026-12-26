//! A long stretch of a recording as one WAV file that is never made as a whole: a song has tens of
//! megabytes, and a player asks for the bytes from the place on to which a person has jumped.

use crate::excerpt::{Excerpt, sample};
use crate::pieces::Cut;
use std::ops::Range;

/// The bytes before the sound, and those of one moment of it: two sides of 16 bits.
const HEAD: u64 = 44;
const FRAME: u64 = 4;
/// So many moments before a piece are read as well: a filter that begins with the piece would be
/// heard as a click.
const BEFORE: u64 = 2_400;

pub struct Whole {
    cuts: Vec<Cut>,
    frames: u64,
}

impl Whole {
    /// Of pieces of files that follow each other.
    pub fn of(cuts: Vec<Cut>) -> Whole {
        let seconds: f64 = cuts.iter().map(|cut| cut.to - cut.from).sum();
        let frames = (seconds * f64::from(Excerpt::RATE)).round() as u64;
        Whole { cuts, frames }
    }

    /// How many bytes the file has.
    pub fn size(&self) -> u64 {
        HEAD + self.frames * FRAME
    }

    /// Some of its bytes. Only what they are made of is read.
    pub fn bytes(&self, wanted: Range<u64>) -> Result<Vec<u8>, String> {
        let end = wanted.end.min(self.size());
        let from = wanted.start.max(HEAD) - HEAD;
        let first = from / FRAME;
        let last = end.saturating_sub(HEAD).div_ceil(FRAME);
        let head = self.head().into_iter().skip(wanted.start as usize);
        // The first moment can begin before what is wanted.
        let sound = self.sound(first, last.saturating_sub(first))?;
        let sound = sound.into_iter().skip((from % FRAME) as usize);
        let long = end.saturating_sub(wanted.start) as usize;
        Ok(head.chain(sound).take(long).collect())
    }

    fn head(&self) -> Vec<u8> {
        let sound = (self.frames * FRAME) as u32;
        let rate = Excerpt::RATE;
        let mut head = Vec::new();
        let mut put = |name: &[u8], numbers: &[&[u8]]| {
            head.extend(name);
            head.extend(numbers.concat());
        };
        put(b"RIFF", &[&(sound + HEAD as u32 - 8).to_le_bytes()]);
        put(b"WAVEfmt ", &[&16_u32.to_le_bytes()]);
        // Whole numbers on two channels.
        put(&[], &[&1_u16.to_le_bytes(), &2_u16.to_le_bytes()]);
        let a_second = rate * FRAME as u32;
        put(&[], &[&rate.to_le_bytes(), &a_second.to_le_bytes()]);
        put(&[], &[&(FRAME as u16).to_le_bytes(), &16_u16.to_le_bytes()]);
        put(b"data", &[&sound.to_le_bytes()]);
        head
    }

    /// So many moments from the first one on.
    fn sound(&self, first: u64, count: u64) -> Result<Vec<u8>, String> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let before = first.min(BEFORE);
        let seconds = |frame: u64| frame as f64 / f64::from(Excerpt::RATE);
        let heard = self.between(seconds(first - before), seconds(first + count));
        let heard = Excerpt::read(&heard)?;
        let heard = heard.frames().iter().skip(before as usize).copied();
        // The files are cut at their own samples, so the last moment can be missing.
        let heard = heard.chain(std::iter::repeat([0.0; 2]));
        let heard = heard.take(count as usize).flatten();
        Ok(heard.flat_map(|one| sample(one).to_le_bytes()).collect())
    }

    /// The pieces between two seconds of all of it.
    fn between(&self, from: f64, to: f64) -> Vec<Cut> {
        let mut begins = 0.0;
        let cuts = self.cuts.iter().filter_map(|cut| {
            let length = cut.to - cut.from;
            let (from, to) = ((from - begins).max(0.0), (to - begins).min(length));
            begins += length;
            (from < to).then(|| Cut {
                file: cut.file.clone(),
                from: cut.from + from,
                to: cut.from + to,
            })
        });
        cuts.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{SampleFormat, WavSpec, WavWriter};
    use std::path::{Path, PathBuf};

    /// A tone that is never the same twice, so that a moment too early or too late is seen.
    fn file(name: &str, rate: u32, seconds: f64) -> PathBuf {
        let name = format!("wall-songs-{}-whole-{name}.wav", std::process::id());
        let path = std::env::temp_dir().join(name);
        let spec = WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        };
        let mut wav = WavWriter::create(&path, spec).unwrap();
        for number in 0..(seconds * f64::from(rate)) as u32 {
            let time = f64::from(number) / f64::from(rate);
            let tone = (time * (300.0 + 500.0 * time) * std::f64::consts::TAU).sin() * 0.5;
            wav.write_sample(tone as f32).unwrap();
            wav.write_sample(-tone as f32).unwrap();
        }
        wav.finalize().unwrap();
        path
    }

    fn cut(file: &Path, from: f64, to: f64) -> Cut {
        Cut {
            file: file.into(),
            from,
            to,
        }
    }

    #[test]
    fn a_file_is_the_same_whole_and_in_pieces() {
        let (first, second) = (file("a", 48_000, 1.0), file("b", 48_000, 1.0));
        let cuts = vec![cut(&first, 0.25, 1.0), cut(&second, 0.0, 0.5)];
        let expected = Excerpt::read(&cuts).unwrap().wav(9.0).unwrap();
        let whole = Whole::of(cuts);
        assert_eq!(whole.size(), 44 + 4 * 60_000);
        let all = whole.bytes(0..u64::MAX).unwrap();
        assert!(all == expected, "as hound writes it");
        // A player asks from anywhere, also from the middle of a sample.
        for from in [0, 10, 43, 44, 45, 47, 144_044, 200_003, 240_040] {
            for length in [0, 1, 3, 4, 44, 9_001] {
                let to = (from + length).min(whole.size());
                let piece = whole.bytes(from..from + length).unwrap();
                let its = &all[from as usize..to as usize];
                assert!(piece == its, "{length} from {from}");
            }
        }
        assert!(whole.bytes(500_000..500_010).unwrap().is_empty());
        for file in [first, second] {
            std::fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn pieces_of_a_file_with_more_samples_fit_together() {
        let file = file("fast", 96_000, 1.0);
        let whole = Whole::of(vec![cut(&file, 0.0, 1.0)]);
        let all = whole.bytes(0..whole.size()).unwrap();
        let mut joined = Vec::new();
        for from in (0..whole.size()).step_by(50_000) {
            joined.extend(whole.bytes(from..from + 50_000).unwrap());
        }
        assert_eq!(joined.len(), all.len());
        let samples = |bytes: &[u8]| {
            let (pairs, _) = bytes[44..].as_chunks();
            let samples = pairs
                .iter()
                .map(|&pair| i32::from(i16::from_le_bytes(pair)));
            samples.collect::<Vec<_>>()
        };
        let pairs = samples(&joined).into_iter().zip(samples(&all));
        let apart = pairs.map(|(one, other)| (one - other).abs()).max();
        assert!(apart.unwrap() <= 1, "{apart:?}");
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn only_the_pieces_that_are_wanted_are_read() {
        let (first, second) = (Path::new("a"), Path::new("b"));
        let whole = Whole::of(vec![cut(first, 0.25, 1.0), cut(second, 0.5, 1.0)]);
        let between = |from, to| {
            let cuts = whole.between(from, to).into_iter();
            let cuts = cuts.map(|cut| (cut.file.display().to_string(), cut.from, cut.to));
            cuts.collect::<Vec<_>>()
        };
        assert_eq!(between(0.0, 0.25), [("a".into(), 0.25, 0.5)]);
        assert_eq!(between(0.75, 1.0), [("b".into(), 0.5, 0.75)]);
        let both = [("a".into(), 0.75, 1.0), ("b".into(), 0.5, 0.75)];
        assert_eq!(between(0.5, 1.0), both);
        assert_eq!(between(1.25, 9.0), []);
    }

    #[test]
    fn without_its_file_there_is_no_sound() {
        let gone = PathBuf::from("/nowhere/a.wav");
        let whole = Whole::of(vec![cut(&gone, 0.0, 1.0)]);
        assert!(whole.bytes(44..50).is_err());
        assert_eq!(whole.bytes(0..4).unwrap(), b"RIFF");
    }
}
