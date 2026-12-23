//! Sound files: what they may be, and that they are heard like the live sound.

mod band;

use band::{Mix, RATE, kick, sine, snare, times};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::path::PathBuf;
use ws_model::Sound;
use ws_sound::{Ear, Recorded};

/// A file of its own; it is removed at the end.
struct File(PathBuf);

impl File {
    fn new(name: &str) -> File {
        let name = format!("ws-sound-{name}-{}.wav", std::process::id());
        File(std::env::temp_dir().join(name))
    }

    /// Every sample on each channel.
    fn write(&self, samples: &[f32], channels: u16, sample_rate: u32, format: (SampleFormat, u16)) {
        let (sample_format, bits_per_sample) = format;
        let spec = WavSpec {
            channels,
            sample_rate,
            bits_per_sample,
            sample_format,
        };
        let mut file = WavWriter::create(&self.0, spec).unwrap();
        let full = 2_f32.powi(i32::from(bits_per_sample) - 1);
        for sample in samples {
            for _ in 0..channels {
                match sample_format {
                    SampleFormat::Float => file.write_sample(*sample).unwrap(),
                    SampleFormat::Int => file.write_sample((sample * full) as i32).unwrap(),
                }
            }
        }
        file.finalize().unwrap();
    }

    fn read(&self) -> Result<Recorded, String> {
        Recorded::read(&self.0)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_file(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}

const FLOAT: (SampleFormat, u16) = (SampleFormat::Float, 32);

fn drums() -> Vec<f32> {
    let mut mix = Mix::silence(4.0);
    mix.each(&times(0.5, 1.0, 4), 0.5, &kick());
    mix.each(&times(1.0, 1.0, 3), 0.4, &snare());
    mix.0
}

/// All that is on, with the hits as they are at that moment.
fn same(a: &Sound, b: &Sound, much: f64) -> bool {
    let values = |s: &Sound| [s.low, s.mid, s.high, s.level, s.mood].map(f64::from);
    let hits = |s: &Sound| {
        let all = s.kick.0.into_iter().chain(s.snare.0);
        let all = all.map(|hit| hit.map_or([-9.0, 0.0], |hit| [hit.seconds, hit.strength.into()]));
        all.flatten().collect::<Vec<_>>()
    };
    let (a, b) = ((values(a), hits(a)), (values(b), hits(b)));
    let a = a.0.into_iter().chain(a.1);
    a.zip(b.0.into_iter().chain(b.1))
        .all(|(a, b)| (a - b).abs() < much)
}

#[test]
fn a_file_gives_at_every_moment_what_was_heard_live_up_to_then() {
    let samples = drums();
    let file = File::new("live");
    file.write(&samples, 1, RATE, FLOAT);
    let recorded = file.read().unwrap();
    let mut ear = Ear::new(RATE);
    let live: Vec<Sound> = samples.iter().filter_map(|s| ear.hear(*s)).collect();
    assert_eq!(live.len(), 1_500);
    assert!((recorded.seconds() - 4.0).abs() < 1e-9);
    for (live, i) in live.iter().zip(1..) {
        // Just after the values came, and just before the next ones: only the hits are older.
        let at = f64::from(i) / 375.0;
        let after = recorded.at(at + 1e-6);
        assert!(same(live, &after, 1e-5), "{at}: {live:?} {after:?}");
        let later = ws_sound::later(live, 0.002);
        let next = recorded.at(at + 0.002);
        assert!(same(&later, &next, 1e-5), "{at}: {later:?} {next:?}");
    }
    let hits = live.last().unwrap().kick.0;
    assert!(hits.iter().all(Option::is_some), "{hits:?}");
}

#[test]
fn before_the_start_and_after_the_end_it_is_quiet() {
    let file = File::new("ends");
    let mut mix = Mix::silence(1.0);
    mix.add(0.0, 0.5, &sine(60.0, 1.0));
    file.write(&mix.0, 1, RATE, FLOAT);
    let recorded = file.read().unwrap();
    for seconds in [-1.0, 0.0, 0.002, 1.01, 100.0] {
        assert_eq!(recorded.at(seconds), Sound::SILENCE, "{seconds} s");
    }
    assert!(recorded.at(0.99).low > 0.9);
    // The first values are there at the end of the first step, not one step later.
    let mut ear = Ear::new(RATE);
    let first = mix.0.iter().find_map(|sample| ear.hear(*sample)).unwrap();
    assert!(first.level > 0.0, "{first:?}");
    assert_eq!(recorded.at(ear.step()), first);
    file.write(&[], 1, RATE, FLOAT);
    let nothing = file.read().unwrap();
    assert_eq!(nothing.seconds(), 0.0);
    assert_eq!(nothing.at(0.0), Sound::SILENCE);
}

#[test]
fn it_reads_the_usual_kinds_of_files() {
    let samples = drums();
    let file = File::new("kinds");
    file.write(&samples, 1, RATE, FLOAT);
    let expected = file.read().unwrap();
    for format in [16, 24, 32] {
        for channels in [1, 2, 6] {
            file.write(&samples, channels, RATE, (SampleFormat::Int, format));
            let read = file.read().unwrap();
            for i in 1..40 {
                let at = f64::from(i) / 10.0;
                let (expected, read) = (expected.at(at), read.at(at));
                let what = format!("{format} bits, {channels} channels, {at} s");
                assert!(
                    same(&expected, &read, 0.01),
                    "{what}: {expected:?} {read:?}"
                );
            }
        }
    }
}

#[test]
fn the_channels_are_heard_together() {
    // The same tone, but on the second channel the other way round.
    let file = File::new("channels");
    let spec = WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer = WavWriter::create(&file.0, spec).unwrap();
    for sample in sine(60.0, 1.0) {
        writer.write_sample(sample).unwrap();
        writer.write_sample(-sample).unwrap();
    }
    writer.finalize().unwrap();
    assert_eq!(file.read().unwrap().at(0.9), Sound::SILENCE, "they cancel");
}

#[test]
fn what_cannot_be_used_is_told_with_the_name_of_the_file() {
    let file = File::new("rate");
    file.write(&[0.0; 100], 1, 31_999, FLOAT);
    let error = file.read().unwrap_err();
    assert!(error.starts_with(&file.0.display().to_string()), "{error}");
    assert!(error.contains("31999 samples a second"), "{error}");
    file.write(&[0.0; 100], 1, Ear::LEAST_RATE, FLOAT);
    assert!(file.read().is_ok());

    std::fs::write(&file.0, "no sound").unwrap();
    assert!(file.read().unwrap_err().contains("ws-sound-rate"));
    let missing = Recorded::read("/nowhere.wav".as_ref()).unwrap_err();
    assert!(missing.starts_with("/nowhere.wav: "), "{missing}");
}
