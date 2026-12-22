//! Samples in, values out.

use crate::drums::{Drums, Noticed};
use crate::even::{Even, FORGET, Loudest, Mood};
use crate::filter::{Filter, Strength, between, loudness, ratio};
use ws_model::{Hit, Hits, Sound};

/// How often there are new values, in a second. A picture stays for 17 ms or 20 ms; a hit should
/// not wait for its values as well.
const STEPS: f64 = 375.0;
/// The quietest sound that is still music with its full motion, in decibels under full scale. What
/// is quieter moves the texts less and less. In the first song that was recorded the band plays at
/// -20 and what is there before it comes in at -50; that has to look calm.
const QUIET: f64 = -30.0;
/// The mood of a chorus, in decibels under full scale, until one was heard: the choruses of that
/// first song come up to it.
const USUAL: f64 = -24.0;
/// `low`, `mid` and `high` against the whole: a part that is further under it than this is not
/// really there, however long it lasts.
const PARTS: [f64; 3] = [-6.0, -6.0, -20.0];
/// `high` is not that far under the quietest music, or a soft beginning would hiss.
const QUIET_HIGH: f64 = -12.0;

/// Listens to one sound, sample by sample.
#[derive(Debug, Clone)]
pub struct Ear {
    /// Samples between two values.
    step: usize,
    /// Until the next values.
    left: usize,
    seconds: f64,
    whole: Strength,
    loudest: Loudest,
    /// `mid` and `high`; `low` is one of the parts the drums are told by.
    parts: [Strength; 2],
    level: Strength,
    drums: Drums,
    even: [Even; 4],
    mood: Mood,
    sound: Sound,
}

impl Ear {
    /// The fewest samples a second it can use: the high tones need them.
    pub const LEAST_RATE: u32 = 32_000;

    pub fn new(rate: u32) -> Ear {
        let rate = f64::from(rate);
        let step = (rate / STEPS).round();
        let seconds = step / rate;
        let part = |from, to| Strength::new(between(from, to, rate), 3.0, rate);
        Ear {
            step: step as usize,
            left: step as usize,
            seconds,
            whole: Strength::new(vec![Filter::above(30.0, 0.7, rate)], 10.0, rate),
            loudest: Loudest::new(0.0, FORGET, seconds),
            parts: [part(150.0, 2_000.0), part(2_000.0, 12_000.0)],
            level: Strength::new(loudness(rate), 10.0, rate),
            drums: Drums::new(rate, seconds, ratio(QUIET)),
            even: [(); 4].map(|()| Even::new(seconds)),
            mood: Mood::new(ratio(USUAL), ratio(QUIET), seconds),
            sound: Sound::SILENCE,
        }
    }

    /// Seconds from one value to the next.
    pub fn step(&self) -> f64 {
        self.seconds
    }

    /// Takes one sample, both channels together; full scale is -1 to 1. Every now and then there
    /// are new values: those of the moment of this sample.
    pub fn hear(&mut self, sample: f32) -> Option<Sound> {
        let sample = f64::from(sample);
        self.whole.hear(sample);
        self.level.hear(sample);
        for part in &mut self.parts {
            part.hear(sample);
        }
        self.drums.hear(sample);
        self.left -= 1;
        if self.left > 0 {
            return None;
        }
        self.left = self.step;

        let loudest = self.loudest.hear(self.whole.now(), ratio(QUIET));
        let [mid, high] = self.parts.each_ref().map(Strength::now);
        let level = self.level.now();
        let least = PARTS.map(|under| loudest * ratio(under));
        let strengths = [self.drums.low(), mid, high, level];
        let high = least[2].max(ratio(QUIET + QUIET_HIGH));
        let least = [least[0], least[1], high, ratio(QUIET)];
        let mut values = [0.0; 4];
        for i in 0..4 {
            values[i] = self.even[i].hear(strengths[i], least[i]);
        }
        let [low, mid, high, level_value] = values;
        let [kick, snare] = self.drums.step(loudest);
        let before = later(&self.sound, self.seconds);
        self.sound = Sound {
            low,
            mid,
            high,
            level: level_value,
            mood: self.mood.hear(level),
            kick: self.with(before.kick, kick),
            snare: self.with(before.snare, snare),
        };
        Some(self.sound)
    }

    /// The hits with a new one, if there is one.
    fn with(&self, Hits([a, b, c, d]): Hits, new: Option<Noticed>) -> Hits {
        match new {
            None => Hits([a, b, c, d]),
            Some(Noticed { steps, strength }) => {
                let seconds = steps as f64 * self.seconds;
                Hits([Some(Hit { seconds, strength }), a, b, c])
            }
        }
    }
}

/// The same sound seen so many seconds later: the hits are that much older.
pub fn later(sound: &Sound, seconds: f64) -> Sound {
    let older = |hits: Hits| {
        Hits(hits.0.map(|hit| {
            hit.map(|hit| Hit {
                seconds: hit.seconds + seconds,
                ..hit
            })
        }))
    };
    Sound {
        kick: older(sound.kick),
        snare: older(sound.snare),
        ..*sound
    }
}
