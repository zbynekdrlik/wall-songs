//! Sound files: what they may be, and that they are heard like the live sound.

mod band;

use band::{Mix, RATE, bass, hat, kick, noise, pad, sine, snare, times, voice};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::path::PathBuf;
use ws_model::Sound;
use ws_sound::{ALIKE, Cut, Ear, Excerpt, Recorded, alike, seconds};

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

    fn cut(&self, from: f64, to: f64) -> Cut {
        let file = self.0.clone();
        Cut { file, from, to }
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

#[test]
fn a_piece_is_heard_as_if_there_were_nothing_around_it() {
    let samples = drums();
    let file = File::new("piece");
    for (channels, format) in [(1, FLOAT), (2, (SampleFormat::Int, 24))] {
        file.write(&samples, channels, RATE, format);
        let piece = Recorded::of(&[file.cut(1.2, 3.0)]).unwrap();
        assert!((piece.seconds() - 1.8).abs() < 1e-9, "{}", piece.seconds());
        let mut ear = Ear::new(RATE);
        let live = samples[57_600..144_000].iter();
        for (live, i) in live.filter_map(|s| ear.hear(*s)).zip(1..) {
            let at = f64::from(i) / 375.0 + 1e-6;
            assert!(same(&live, &piece.at(at), 1e-4), "{at}: {live:?}");
        }
    }
}

#[test]
fn files_that_follow_each_other_are_one_sound() {
    let samples = drums();
    let [whole, first, second] = ["whole", "first", "second"].map(File::new);
    whole.write(&samples, 2, RATE, FLOAT);
    first.write(&samples[..100_000], 2, RATE, FLOAT);
    second.write(&samples[100_000..], 2, RATE, FLOAT);
    let end = 100_000.0 / f64::from(RATE);
    let expected = Recorded::of(&[whole.cut(1.0, 3.5)]).unwrap();
    // What is after the end of a file is not there.
    let cuts = [first.cut(1.0, 9.0), second.cut(0.0, 3.5 - end)];
    assert_eq!(Recorded::of(&cuts).unwrap(), expected);
    let one = Excerpt::read(&[whole.cut(1.0, 3.5)]).unwrap();
    assert_eq!(Excerpt::read(&cuts).unwrap(), one);
    assert_eq!(one.seconds(), 2.5);

    second.write(&samples, 1, RATE, FLOAT);
    let other = Recorded::of(&cuts).unwrap_err();
    assert!(
        other.contains("ws-sound-second") && other.contains("another kind"),
        "{other}"
    );
    assert_eq!(Excerpt::read(&[]).unwrap_err(), "there is no sound");
    first.write(&[0.0; 100], 1, Ear::LEAST_RATE - 1, FLOAT);
    let few = Recorded::of(&[first.cut(0.0, 1.0)]).unwrap_err();
    assert!(few.contains("samples a second"), "{few}");
}

#[test]
fn a_file_that_is_being_written_is_as_long_as_it_says() {
    let file = File::new("written");
    let spec = WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(&file.0, spec).unwrap();
    let write = |writer: &mut WavWriter<_>, seconds| {
        for _ in 0..seconds * RATE * 2 {
            writer.write_sample(1_000_000).unwrap();
        }
    };
    write(&mut writer, 1);
    writer.flush().unwrap();
    write(&mut writer, 1);
    assert_eq!(seconds(&file.0).unwrap(), 1.0);
    let excerpt = Excerpt::read(&[file.cut(0.5, 2.0)]).unwrap();
    assert_eq!(excerpt.seconds(), 0.5);
    drop(writer);
    assert_eq!(seconds(&file.0).unwrap(), 2.0);
    std::fs::write(&file.0, "").unwrap();
    assert!(seconds(&file.0).unwrap_err().contains("ws-sound-written"));
}

/// The channels of a WAV file of the kind that a page gets.
fn listened(wav: &[u8]) -> [Vec<f32>; 2] {
    let file = WavReader::new(wav).unwrap();
    let spec = file.spec();
    let kind = (spec.channels, spec.sample_rate, spec.bits_per_sample);
    assert_eq!(kind, (2, 48_000, 16));
    let samples = file.into_samples::<i16>();
    let samples: Vec<f32> = samples.map(|s| f32::from(s.unwrap()) / 32_767.0).collect();
    [0, 1].map(|side| samples.iter().skip(side).step_by(2).copied().collect())
}

/// The strongest sample, and how often it goes from below to above, away from the ends.
fn tone_of(side: &[f32]) -> (f32, usize) {
    let middle = &side[4_800..side.len() - 4_800];
    let peak = middle.iter().fold(0.0, |peak: f32, s| peak.max(s.abs()));
    let up = middle
        .windows(2)
        .filter(|two| two[0] < 0.0 && two[1] >= 0.0);
    (peak, up.count())
}

#[test]
fn a_person_hears_both_sides_with_every_tone_in_its_place() {
    let file = File::new("sides");
    let wave = |hertz: f64, rate: u32, strength: f64, number: u32| {
        let turn = hertz * f64::from(number) / f64::from(rate) * std::f64::consts::TAU;
        (turn.sin() * strength) as f32
    };
    for rate in [44_100, 48_000, 96_000, 192_000] {
        let spec = WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        };
        let mut writer = WavWriter::create(&file.0, spec).unwrap();
        for number in 0..rate * 3 {
            writer
                .write_sample(wave(1_000.0, rate, 0.5, number))
                .unwrap();
            // On the right only something that nobody hears, and that must not come back lower.
            let right = if rate > 48_000 {
                wave(38_000.0, rate, 0.5, number)
            } else {
                0.0
            };
            writer.write_sample(right).unwrap();
        }
        writer.finalize().unwrap();
        let excerpt = Excerpt::read(&[file.cut(0.5, 2.5)]).unwrap();
        assert!((excerpt.seconds() - 2.0).abs() < 1e-4, "{rate}");
        let [left, right] = listened(&excerpt.wav(1.2).unwrap());
        assert_eq!((left.len(), right.len()), (57_600, 57_600), "{rate}");
        let (peak, waves) = tone_of(&left);
        assert!(
            (peak - 0.5).abs() < 0.005 && waves.abs_diff(1_000) <= 1,
            "{rate}: {peak} {waves}"
        );
        assert!(tone_of(&right).0 < 0.03, "{rate}: {:?}", tone_of(&right));
        assert!((excerpt.peak(1.2) - 0.5).abs() < 0.005, "{rate}");
    }
}

#[test]
fn one_channel_is_on_both_sides_and_of_many_the_first_two() {
    let file = File::new("one");
    file.write(&[0.25; 4_800], 1, RATE, FLOAT);
    let excerpt = Excerpt::read(&[file.cut(0.0, 1.0)]).unwrap();
    // It ends where the sound does.
    let [left, right] = listened(&excerpt.wav(9.0).unwrap());
    assert_eq!((left.len(), &left), (4_800, &right));
    assert!(left.iter().all(|s| (s - 0.25).abs() < 1e-3));

    let spec = WavSpec {
        channels: 3,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer = WavWriter::create(&file.0, spec).unwrap();
    for number in 0..4_800 {
        // Louder than a file can be.
        let first = if number < 2_400 { 0.0 } else { 1.5 };
        for sample in [first, -0.5, 0.75] {
            writer.write_sample(sample).unwrap();
        }
    }
    writer.finalize().unwrap();
    let excerpt = Excerpt::read(&[file.cut(0.0, 1.0)]).unwrap();
    let [left, right] = listened(&excerpt.wav(1.0).unwrap());
    assert_eq!((left[2_399], left[2_400]), (0.0, 1.0));
    assert!(right.iter().all(|s| (s + 0.5).abs() < 1e-3));
    assert_eq!((excerpt.peak(0.05), excerpt.peak(0.06)), (0.5, 1.5));
    let mono = excerpt.mono();
    assert_eq!((mono.len(), mono[2_399], mono[2_400]), (4_800, -0.25, 0.5));
    assert_eq!(excerpt.peak(0.0), 0.0);
}

/// The shortest pause between two hits of the drums, in seconds: of the band, and of other music.
const BAND: f64 = 0.29;
const OTHER: f64 = 0.33;

/// Ten seconds of drums that never hit twice after the same pause, so much later.
fn played(shortest: f64, later: f64, much: f32) -> Mix {
    let mut mix = Mix::silence(10.0);
    let pause = |n: u32| shortest + f64::from(n * 5 % 13) * 0.021;
    let mut at = 0.3 + later;
    for n in 0..22 {
        let drum = if n % 2 == 0 { kick() } else { snare() };
        mix.add(at as f32, 0.8 * much, &drum);
        at += pause(n);
    }
    mix
}

/// The same drums in the middle of the whole band.
fn hall(shortest: f64, later: f64) -> Vec<f32> {
    let mut mix = played(shortest, later, 0.4);
    mix.add(0.0, 0.3, &bass(55.0, 9.5));
    mix.add(0.5, 0.2, &pad(&[220.0, 277.0, 330.0], 9.0));
    for n in 0_u8..5 {
        mix.add(0.9 + 1.7 * f32::from(n), 0.2, &voice(260.0, 1.5));
    }
    mix.each(&times(0.4, 0.5, 18), 0.05, &hat(0.03));
    mix.0
}

#[test]
fn the_drums_tell_whether_the_hall_heard_the_band() {
    let files = [File::new("hall"), File::new("drums")];
    files[1].write(&played(BAND, 0.0, 1.0).0, 2, RATE, FLOAT);
    let pieces = [files.each_ref().map(|file| vec![file.cut(0.0, 10.0)])];
    let goes = |hall: &[f32]| {
        files[0].write(hall, 1, RATE, (SampleFormat::Int, 24));
        alike(&pieces).unwrap().unwrap()
    };
    // The two went through other devices.
    for later in [-0.05, 0.0, 0.02, 0.15] {
        let goes = goes(&hall(BAND, later));
        assert!(goes > 0.4, "{later} s later: {goes}");
    }
    // The largest differences that count, to the step.
    for later in [-0.06, 0.16] {
        let goes = goes(&played(BAND, later, 0.4).0);
        assert!(goes > 0.95, "{later} s later: {goes}");
    }
    for later in [-0.09, 0.19] {
        let goes = goes(&hall(BAND, later));
        assert!(
            goes < ALIKE,
            "{later} s later is not the same moment: {goes}"
        );
    }
    let other = goes(&hall(OTHER, 0.0));
    assert!(other < ALIKE, "other music: {other}");
    assert_eq!(goes(&[0.0; 480_000]), 0.0, "a hall without a sound");
    let same = goes(&played(BAND, 0.0, 0.3).0);
    assert!((0.9..=1.0).contains(&same), "the drums alone: {same}");
}

#[test]
fn without_drums_nobody_can_tell() {
    let files = [File::new("nobody-hall"), File::new("nobody-drums")];
    files[0].write(&hall(BAND, 0.0), 1, RATE, FLOAT);
    let goes = |drums: &[f32]| {
        files[1].write(drums, 1, RATE, FLOAT);
        alike(&[files.each_ref().map(|file| vec![file.cut(0.0, 10.0)])]).unwrap()
    };
    assert_eq!(goes(&[0.0; 480_000]), None);
    let hiss: Vec<f32> = noise(10.0, 3).iter().map(|sample| sample * 0.1).collect();
    assert_eq!(goes(&hiss[4_800..]), None, "an open microphone");
    let mut mix = Mix::silence(10.0);
    mix.add(4.0, 0.8, &snare());
    assert_eq!(goes(&mix.0), None, "somebody tries the snare once");
    assert_eq!(alike(&[]), Ok(None));
    let nothing = [vec![], vec![]];
    assert!(alike(&[nothing]).is_err());
}

#[test]
fn so_many_hits_and_so_strong_ones_are_needed() {
    let files = [File::new("few-hall"), File::new("few-drums")];
    let goes = |clicks: u32, strong: f32| {
        // Each gets louder in one step alone.
        let mut drums = vec![0.0; 96_000];
        for click in 1..=clicks {
            drums[click as usize * 6_000 + 100] = strong;
        }
        for file in &files {
            file.write(&drums, 2, RATE, FLOAT);
        }
        alike(&[files.each_ref().map(|file| vec![file.cut(0.0, 2.0)])]).unwrap()
    };
    assert_eq!(goes(7, 0.5), None);
    let same = goes(8, 0.5).unwrap();
    assert!((same - 1.0).abs() < 1e-6, "{same}");
    // Two decibels under and over what counts as a hit after silence.
    assert_eq!(goes(9, 0.016), None);
    assert!(goes(9, 0.0255).is_some());
}

#[test]
fn a_recording_without_high_tones_cannot_be_compared() {
    let files = [File::new("deep-hall"), File::new("deep-drums")];
    let pieces = [files.each_ref().map(|file| vec![file.cut(0.0, 2.0)])];
    for (rate, is_enough) in [(8_000, false), (24_000, false), (RATE, true)] {
        for file in &files {
            file.write(&vec![0.0; 2 * rate as usize], 1, rate, FLOAT);
        }
        assert_eq!(alike(&pieces).is_ok(), is_enough, "{rate}");
    }
}

#[test]
fn a_piece_without_a_drum_says_nothing_about_the_hall() {
    let files = [File::new("parts-hall"), File::new("parts-drums")];
    // The band begins without the drums: ten seconds that are lively in the hall alone.
    let quiet = vec![0.0; 480_000];
    files[0].write(
        &[hall(OTHER, 0.0), hall(BAND, 0.0)].concat(),
        1,
        RATE,
        FLOAT,
    );
    files[1].write(&[quiet, played(BAND, 0.0, 1.0).0].concat(), 1, RATE, FLOAT);
    let piece = |from: f64| {
        files
            .each_ref()
            .map(|file| vec![file.cut(from, from + 5.0)])
    };
    let goes = |pieces: &[[Vec<Cut>; 2]]| alike(pieces).unwrap();
    let played = [piece(10.0), piece(15.0)];
    let all = [piece(0.0), piece(5.0), piece(10.0), piece(15.0)];
    assert!(goes(&played).unwrap() > 0.4);
    assert_eq!(goes(&all), goes(&played));
    assert_eq!(goes(&all[..2]), None);
}
