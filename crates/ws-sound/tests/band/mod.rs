//! A made-up band: every instrument is a formula, so the tests know exactly when each drum hits
//! and nothing of a real recording is in the repository.
#![allow(dead_code, reason = "every test uses a part of the band")]

use std::f32::consts::TAU;

pub const RATE: u32 = 48_000;

fn samples(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

fn time(sample: usize) -> f32 {
    sample as f32 / RATE as f32
}

/// The same noise in every run.
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Noise {
        Noise(seed.wrapping_mul(2_654_435_761) | 1)
    }

    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Keeps what is above `hertz` (6 dB an octave for every pass).
fn above(sound: &mut [f32], hertz: f32, passes: usize) {
    let keep = (-TAU * hertz / RATE as f32).exp();
    for _ in 0..passes {
        let mut low = 0.0;
        for sample in sound.iter_mut() {
            low += (*sample - low) * (1.0 - keep);
            *sample -= low;
        }
    }
}

/// Keeps what is below `hertz`.
fn below(sound: &mut [f32], hertz: f32, passes: usize) {
    let keep = (-TAU * hertz / RATE as f32).exp();
    for _ in 0..passes {
        let mut low = 0.0;
        for sample in sound.iter_mut() {
            low += (*sample - low) * (1.0 - keep);
            *sample = low;
        }
    }
}

fn loudest(sound: &mut [f32]) {
    let peak = sound.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
    sound.iter_mut().for_each(|s| *s /= peak);
}

/// Every sound below has its loudest sample at 1.
pub fn sine(hertz: f32, seconds: f32) -> Vec<f32> {
    let sample = |i| (TAU * hertz * time(i)).sin();
    (0..samples(seconds)).map(sample).collect()
}

pub fn noise(seconds: f32, seed: u32) -> Vec<f32> {
    let mut noise = Noise::new(seed);
    (0..samples(seconds)).map(|_| noise.next()).collect()
}

/// The tone of a bass drum: it falls from 160 to 50 Hz.
fn tone() -> Vec<f32> {
    let mut phase = 0.0;
    let tone = (0..samples(0.35)).map(|i| {
        let t = time(i);
        phase += TAU * (50.0 + 110.0 * (-t / 0.018).exp()) / RATE as f32;
        phase.sin() * (-t / 0.11).exp() * (t / 0.001).min(1.0) * ((0.35 - t) / 0.05).min(1.0)
    });
    tone.collect()
}

/// A bass drum with the click of the beater.
pub fn kick() -> Vec<f32> {
    let mut click = noise(0.35, 11);
    above(&mut click, 1_500.0, 1);
    below(&mut click, 6_000.0, 1);
    let mut drum: Vec<f32> = tone()
        .into_iter()
        .zip(click)
        .enumerate()
        .map(|(i, (tone, click))| tone + 0.5 * click * (-time(i) / 0.004).exp())
        .collect();
    loudest(&mut drum);
    drum
}

/// A snare: two tones of the skin and the noise of the wires.
pub fn snare() -> Vec<f32> {
    let mut wires = noise(0.3, 12);
    above(&mut wires, 1_200.0, 2);
    below(&mut wires, 9_000.0, 1);
    loudest(&mut wires);
    let mut drum: Vec<f32> = wires
        .iter()
        .enumerate()
        .map(|(i, wires)| {
            let t = time(i);
            let skin = (TAU * 190.0 * t).sin() + 0.6 * (TAU * 335.0 * t).sin();
            0.5 * skin * (-t / 0.045).exp() + 0.9 * wires * (-t / 0.07).exp()
        })
        .collect();
    loudest(&mut drum);
    drum
}

/// Every drum of a drum machine begins like this: a short tick, high above the rest of it.
fn tick(second: f32) -> f32 {
    let tone = |hertz: f32| (TAU * hertz * second).sin();
    let tones = tone(5_000.0) + 0.35 * (tone(2_500.0) + tone(9_500.0));
    0.22 * tones * (-second / 0.007).exp()
}

/// The bass drum of a drum machine.
pub fn machine_kick() -> Vec<f32> {
    let drum = tone();
    let mut drum: Vec<f32> = (0..).zip(drum).map(|(i, s)| s + tick(time(i))).collect();
    loudest(&mut drum);
    drum
}

/// The snare of a drum machine: deeper than a real one, with a ring above the skin and a hiss that
/// is far under it.
pub fn machine_snare() -> Vec<f32> {
    let mut wires = noise(0.3, 16);
    above(&mut wires, 1_500.0, 2);
    let mut drum: Vec<f32> = wires
        .iter()
        .enumerate()
        .map(|(i, wires)| {
            let t = time(i);
            let skin = (TAU * 175.0 * t).sin() + 0.7 * (TAU * 340.0 * t).sin();
            let ring = (TAU * 560.0 * t).sin() + (TAU * 870.0 * t).sin();
            let tone = (skin + 0.35 * ring) * (-t / 0.05).exp() * (t / 0.002).min(1.0);
            tone + tick(t) + 0.3 * wires * (-t / 0.12).exp()
        })
        .collect();
    loudest(&mut drum);
    drum
}

/// A closed hi-hat; with a longer `ring` an open one.
pub fn hat(ring: f32) -> Vec<f32> {
    let mut metal = noise(ring * 5.0, 13);
    above(&mut metal, 7_000.0, 3);
    fade(&mut metal, ring);
    metal
}

/// A crash cymbal.
pub fn crash() -> Vec<f32> {
    let mut metal = noise(2.5, 14);
    above(&mut metal, 3_000.0, 3);
    fade(&mut metal, 0.7);
    metal
}

fn fade(sound: &mut [f32], ring: f32) {
    for (i, sample) in sound.iter_mut().enumerate() {
        *sample *= (-time(i) / ring).exp();
    }
    loudest(sound);
}

/// A note of the bass guitar: harmonics that fade, a soft start.
pub fn bass(hertz: f32, seconds: f32) -> Vec<f32> {
    let sample = |i| {
        let t = time(i);
        let tones = (1..=8).map(|n| {
            let n = n as f32;
            (TAU * hertz * n * t).sin() / n * (-t * n / 2.5).exp()
        });
        let end = ((seconds - t) / 0.01).min(1.0);
        tones.sum::<f32>() * (t / 0.008).min(1.0) * end
    };
    let mut note: Vec<f32> = (0..samples(seconds)).map(sample).collect();
    loudest(&mut note);
    note
}

/// Synthesizer strings: a chord that swells for half a second, with a slow wave in it.
pub fn pad(chord: &[f32], seconds: f32) -> Vec<f32> {
    let sample = |i| {
        let t = time(i);
        let voices = chord
            .iter()
            .flat_map(|hertz| [hertz * 0.998, hertz * 1.003]);
        let tones = voices.map(|hertz| {
            let harmonics = 1..=12;
            harmonics
                .map(|n| (TAU * hertz * n as f32 * t).sin() / (n * n) as f32)
                .sum::<f32>()
        });
        let swell = (t / 0.5).min(1.0) * ((seconds - t) / 0.3).min(1.0);
        tones.sum::<f32>() * swell * (1.0 + 0.2 * (TAU * 0.7 * t).sin())
    };
    let mut chord: Vec<f32> = (0..samples(seconds)).map(sample).collect();
    loudest(&mut chord);
    chord
}

/// Somebody sings one note: a voice with vibrato and a sharp "s" before it.
pub fn voice(hertz: f32, seconds: f32) -> Vec<f32> {
    let mut hiss = noise(seconds, 15);
    above(&mut hiss, 5_000.0, 2);
    let mut phase = 0.0;
    let mut sung: Vec<f32> = hiss
        .iter()
        .enumerate()
        .map(|(i, hiss)| {
            let t = time(i);
            phase += TAU * hertz * (1.0 + 0.012 * (TAU * 5.5 * t).sin()) / RATE as f32;
            let tones = (1..=20).map(|n| {
                let n = n as f32;
                let formant = |at: f32, width: f32| (-((n * hertz - at) / width).powi(2)).exp();
                let strength = formant(600.0, 250.0) + 0.6 * formant(1_300.0, 300.0);
                (strength + 0.4 * formant(2_800.0, 400.0)) * (phase * n).sin()
            });
            let note = ((t - 0.1) / 0.05).clamp(0.0, 1.0) * ((seconds - t) / 0.1).min(1.0);
            let s = (t / 0.03).min(1.0) * ((0.14 - t) / 0.03).clamp(0.0, 1.0);
            tones.sum::<f32>() * note + 0.9 * hiss * s
        })
        .collect();
    loudest(&mut sung);
    sung
}

/// A strummed guitar chord: six strings, one shortly after the other.
pub fn guitar(chord: &[f32], seconds: f32) -> Vec<f32> {
    let mut strum = vec![0.0; samples(seconds)];
    for (string, hertz) in chord.iter().enumerate() {
        let start = samples(0.006 * string as f32);
        for (i, sample) in strum.iter_mut().skip(start).enumerate() {
            let t = time(i);
            let tones = (1..=14).map(|n| {
                let n = n as f32;
                (TAU * hertz * n * t).sin() / n * (-t * (1.0 + n) / 1.2).exp()
            });
            *sample += tones.sum::<f32>() * (t / 0.002).min(1.0);
        }
    }
    let end = strum.len();
    for (i, sample) in strum.iter_mut().rev().take(end.min(480)).enumerate() {
        *sample *= i as f32 / 480.0;
    }
    loudest(&mut strum);
    strum
}

/// Sounds put together, each with its start in seconds and its strength.
#[derive(Clone, Default)]
pub struct Mix(pub Vec<f32>);

impl Mix {
    pub fn silence(seconds: f32) -> Mix {
        Mix(vec![0.0; samples(seconds)])
    }

    pub fn add(&mut self, at: f32, gain: f32, sound: &[f32]) {
        for (sum, sample) in self.0.iter_mut().skip(samples(at)).zip(sound) {
            *sum += gain * sample;
        }
    }

    /// The same sound at every one of these times.
    pub fn each(&mut self, times: &[f32], gain: f32, sound: &[f32]) {
        for at in times {
            self.add(*at, gain, sound);
        }
    }

    pub fn louder(&self, gain: f32) -> Vec<f32> {
        self.0.iter().map(|sample| sample * gain).collect()
    }
}

/// `count` times, `step` seconds apart, the first one at `first`.
pub fn times(first: f32, step: f32, count: usize) -> Vec<f32> {
    (0..count).map(|i| first + step * i as f32).collect()
}

/// A piece of made-up music and when its drums hit, in seconds.
pub struct Piece {
    pub name: &'static str,
    pub sound: Vec<f32>,
    pub kicks: Vec<f32>,
    pub snares: Vec<f32>,
}

/// Four bars of 120 beats a minute after another, each piece 16 seconds long.
pub fn pieces() -> Vec<Piece> {
    let beats = times(0.5, 0.5, 30);
    let (odd, even) = (times(0.5, 1.0, 15), times(1.0, 1.0, 15));
    let eighths = times(0.5, 0.25, 60);
    let chord = [110.0, 138.6, 164.8, 220.0, 277.2, 329.6];
    let silence = || Mix::silence(16.0);
    let walk = |mix: &mut Mix, gain| {
        for (i, at) in eighths.iter().enumerate() {
            let hertz = [55.0, 41.2, 36.7, 49.0][i / 16 % 4];
            mix.add(*at, gain, &bass(hertz, 0.24));
        }
    };
    let long = |mix: &mut Mix, gain| {
        for (i, hertz) in [41.2, 55.0, 49.0, 61.7].iter().enumerate() {
            mix.add(0.3 + 4.0 * i as f32, gain, &bass(*hertz, 3.9));
        }
    };
    let mut all = Vec::new();
    let mut piece = |name, mix: Mix, kicks: &[f32], snares: &[f32]| {
        all.push(Piece {
            name,
            sound: mix.0,
            kicks: kicks.to_vec(),
            snares: snares.to_vec(),
        });
    };

    let mut mix = silence();
    mix.each(&beats, 0.5, &kick());
    let kicks = mix.clone();
    piece("a bass drum", mix, &beats, &[]);
    for (name, gain) in [
        ("a bass drum over long bass notes, 6 dB quieter", 0.25),
        ("a bass drum over long bass notes, as loud", 0.5),
    ] {
        let mut mix = kicks.clone();
        long(&mut mix, gain);
        piece(name, mix, &beats, &[]);
    }
    for (name, gain) in [
        ("a bass drum over a bass in eighths, 8 dB quieter", 0.2),
        ("a bass drum over a bass in eighths, 3 dB quieter", 0.35),
    ] {
        let mut mix = kicks.clone();
        walk(&mut mix, gain);
        piece(name, mix, &beats, &[]);
    }

    let mut mix = silence();
    mix.each(&even, 0.5, &snare());
    let snares = mix.clone();
    piece("a snare", mix, &[], &even);
    let mut mix = snares.clone();
    mix.each(&eighths, 0.15, &hat(0.03));
    let hats = mix.clone();
    piece("a snare and closed hi-hats", mix, &[], &even);
    let mut mix = snares;
    mix.each(&eighths, 0.3, &hat(0.12));
    piece("a snare and loud open hi-hats", mix, &[], &even);
    let mut mix = hats;
    mix.each(&[0.5, 4.5, 8.5, 12.5], 0.4, &crash());
    piece("a snare, hi-hats and crash cymbals", mix, &[], &even);

    let mut mix = silence();
    mix.each(&odd, 0.5, &kick());
    mix.each(&even, 0.4, &snare());
    mix.each(&eighths, 0.12, &hat(0.03));
    piece("a drum kit", mix, &odd, &even);

    // Every second snare is played half as high.
    let mut mix = silence();
    mix.each(&odd, 0.5, &kick());
    for (at, gain) in even.iter().zip([0.4, 0.2].into_iter().cycle()) {
        mix.add(*at, gain, &snare());
    }
    mix.each(&eighths, 0.12, &hat(0.03));
    piece("a drum kit with loud and soft snares", mix, &odd, &even);

    let mut mix = silence();
    let (fourths, before) = (times(2.0, 2.0, 7), times(1.875, 2.0, 7));
    let snares: Vec<f32> = before.into_iter().chain(fourths).collect();
    mix.each(&beats, 0.5, &machine_kick());
    mix.each(&snares, 0.45, &machine_snare());
    mix.each(&eighths, 0.05, &hat(0.03));
    piece("a drum machine", mix, &beats, &snares);

    // Its snare is half as loud as the bass drum, and a bass guitar goes on under both.
    let mut mix = silence();
    mix.each(&odd, 0.5, &machine_kick());
    mix.each(&even, 0.25, &machine_snare());
    mix.each(&eighths, 0.05, &hat(0.03));
    mix.each(&eighths, 0.25, &bass(55.0, 0.24));
    piece("a drum machine with a soft snare", mix, &odd, &even);

    let mut mix = silence();
    mix.each(&odd, 0.45, &kick());
    mix.each(&even, 0.35, &snare());
    mix.each(&eighths, 0.1, &hat(0.03));
    mix.each(&[0.5, 8.5], 0.3, &crash());
    walk(&mut mix, 0.2);
    mix.each(&odd, 0.2, &guitar(&chord, 0.95));
    mix.each(&times(0.8, 1.3, 11), 0.25, &voice(330.0, 1.0));
    mix.add(0.0, 0.15, &pad(&[220.0, 277.2, 329.6], 16.0));
    piece("the whole band", mix, &odd, &even);

    // A verse before the snare comes in: the hi-hats hiss, and the bass guitar has a body.
    let mut mix = silence();
    mix.each(&odd, 0.45, &kick());
    mix.each(&eighths, 0.1, &hat(0.03));
    walk(&mut mix, 0.2);
    mix.each(&odd, 0.2, &guitar(&chord, 0.95));
    piece("the band without a snare", mix, &odd, &[]);
    let mut mix = silence();
    mix.each(&beats, 0.45, &kick());
    mix.each(&eighths, 0.12, &hat(0.12));
    walk(&mut mix, 0.2);
    mix.each(&odd, 0.2, &guitar(&chord, 0.95));
    mix.add(0.0, 0.15, &pad(&[220.0, 277.2, 329.6], 16.0));
    piece("the band without a snare, with strings", mix, &beats, &[]);

    let mut mix = silence();
    mix.add(0.0, 0.5, &pad(&[110.0, 220.0, 277.2, 329.6], 8.0));
    mix.add(8.0, 0.5, &pad(&[82.4, 164.8, 207.6, 246.9], 8.0));
    piece("slow strings", mix, &[], &[]);
    let mut mix = silence();
    mix.add(0.0, 0.2, &pad(&[110.0, 220.0, 277.2, 329.6], 16.0));
    mix.each(&times(0.8, 1.3, 11), 0.4, &voice(330.0, 1.0));
    piece("strings and a voice", mix, &[], &[]);
    let mut mix = silence();
    mix.each(&beats, 0.4, &guitar(&chord, 0.48));
    piece("a guitar", mix, &[], &[]);
    let mut mix = silence();
    walk(&mut mix, 0.4);
    piece("a bass guitar", mix, &[], &[]);
    all
}

/// What became of the hits of one drum.
#[derive(Debug, Default)]
pub struct Score {
    /// How long after each hit it was noticed, in milliseconds, the shortest first.
    pub noticed: Vec<f32>,
    /// How far from the hit the sound says it was, in milliseconds.
    pub off: Vec<f32>,
    pub missed: usize,
    /// When something was taken for a hit that was none, in seconds.
    pub invented: Vec<f32>,
}

impl Score {
    /// `told` are the moments a hit was noticed and the moments it is said to have been.
    pub fn new(hits: &[f32], told: &[(f32, f32)]) -> Score {
        let mut score = Score::default();
        let mut told = told.to_vec();
        for hit in hits {
            let found = told
                .iter()
                .position(|(noticed, _)| (*hit..hit + 0.05).contains(noticed));
            match found {
                Some(i) => {
                    let (noticed, said) = told.remove(i);
                    score.noticed.push((noticed - hit) * 1000.0);
                    score.off.push((said - hit) * 1000.0);
                }
                None => score.missed += 1,
            }
        }
        score.invented = told.iter().map(|(noticed, _)| *noticed).collect();
        score.noticed.sort_by(f32::total_cmp);
        score.off.sort_by(f32::total_cmp);
        score
    }
}
