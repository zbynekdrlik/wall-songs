//! Loud and quiet songs made even: every strength is seen against the loudest of the last while.

use crate::filter::{decibels, keep, ratio, towards};

/// How fast the loudest is forgotten, in decibels a second: after a loud song one that is 10 dB
/// quieter has its full motion again in 10 seconds.
pub const FORGET: f64 = 1.0;
/// The mood remembers for minutes: a verse is quiet because the chorus was loud.
const FORGET_MOOD: f64 = 1.0 / 30.0;
/// What is this far under the loudest is nothing at all, in decibels.
const DEPTH: f64 = 18.0;
/// The same for the mood. Over a few seconds a band is never that much quieter than itself.
const DEPTH_MOOD: f64 = 12.0;
/// How long a value needs to fall to a third, in seconds. Between two pictures, 17 ms, a hit
/// loses a tenth of its strength, so none is missed.
const FALL: f64 = 0.15;
/// The sound of this time makes the loudness of the mood, and most of a change of that takes the
/// same time again, in seconds. One beat of the drums after a soft verse is not a chorus yet.
const MOOD: f64 = 1.0;
/// A stop of the band belongs to the part of the song it is in. For so long, in seconds, a silence
/// changes no mood.
const STOP: f64 = 2.0;
/// What counts as a silence, in decibels under what is as good as nothing for the mood. The
/// softest strings between two drums are none.
const SILENCE: f64 = -6.0;

/// The loudest strength of the last while.
#[derive(Debug, Clone)]
pub struct Loudest {
    keep: f64,
    now: f64,
}

impl Loudest {
    /// It forgets `forget` decibels a second; `step` is the time between two strengths.
    pub fn new(start: f64, forget: f64, step: f64) -> Loudest {
        Loudest {
            keep: ratio(-forget * step),
            now: start,
        }
    }

    /// Never less than `least`.
    pub fn hear(&mut self, strength: f64, least: f64) -> f64 {
        self.now = (self.now * self.keep).max(strength).max(least);
        self.now
    }
}

/// 1 for the loudest, 0 for what is `depth` decibels under it.
fn value(strength: f64, loudest: f64, depth: f64) -> f64 {
    // Nothing at all is infinitely far under.
    (1.0 + decibels(strength / loudest) / depth).max(0.0)
}

/// A strength as a value from 0 to 1: up at once, down slowly.
#[derive(Debug, Clone)]
pub struct Even {
    loudest: Loudest,
    keep: f64,
    value: f64,
}

impl Even {
    pub fn new(step: f64) -> Even {
        Even {
            loudest: Loudest::new(0.0, FORGET, step),
            keep: keep(FALL, step),
            value: 0.0,
        }
    }

    pub fn hear(&mut self, strength: f64, least: f64) -> f32 {
        let loudest = self.loudest.hear(strength, least);
        let value = value(strength, loudest, DEPTH);
        self.value = value.max(towards(self.value, value, self.keep));
        self.value as f32
    }
}

/// How full the band sounds over a few seconds, against the last minutes.
///
/// It is the middle of the decibels and not of the strengths: the bass drum has nearly all of the
/// strength, in the verse as in the chorus, but what makes a chorus is that it does not get quiet
/// between the hits.
#[derive(Debug, Clone)]
pub struct Mood {
    loudest: Loudest,
    keep: f64,
    /// What is quieter than this is as good as nothing.
    quietest: f64,
    decibels: f64,
    value: f64,
    /// Steps of silence until now, and how many of them are only a stop.
    silent: usize,
    stop: usize,
}

impl Mood {
    /// `usual` is that of a chorus until one was heard, `quiet` the strength of the quietest
    /// sound that is still music.
    pub fn new(usual: f64, quiet: f64, step: f64) -> Mood {
        let quietest = quiet * ratio(-DEPTH);
        Mood {
            loudest: Loudest::new(usual, FORGET_MOOD, step),
            keep: keep(MOOD, step),
            quietest,
            decibels: decibels(quietest),
            value: 0.0,
            silent: 0,
            stop: (STOP / step).round() as usize,
        }
    }

    pub fn hear(&mut self, strength: f64) -> f32 {
        if strength > self.quietest * ratio(SILENCE) {
            self.silent = 0;
        } else if self.silent < self.stop {
            self.silent += 1;
            return self.value as f32;
        }
        let now = decibels(strength.max(self.quietest));
        self.decibels = towards(self.decibels, now, self.keep);
        let middle = ratio(self.decibels);
        let loudest = self.loudest.hear(middle, self.quietest);
        let value = value(middle, loudest, DEPTH_MOOD);
        self.value = towards(self.value, value, self.keep);
        self.value as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 0.01;

    #[test]
    fn a_value_is_the_distance_from_the_loudest() {
        let value = |decibels: f64| {
            let mut even = Even::new(STEP);
            // With the loudest given, nothing is forgotten.
            even.hear(ratio(decibels), 1.0)
        };
        assert_eq!(value(0.0), 1.0);
        assert!((value(-9.0) - 0.5).abs() < 1e-6);
        assert_eq!(value(-18.0), 0.0);
        assert_eq!(value(-60.0), 0.0);
        assert_eq!(Even::new(STEP).hear(0.0, 1.0), 0.0);
        assert_eq!(value(6.0), 1.0, "louder than ever before");
    }

    #[test]
    fn it_rises_at_once_and_falls_slowly() {
        let mut even = Even::new(STEP);
        assert_eq!(even.hear(0.0, 1.0), 0.0);
        assert_eq!(even.hear(1.0, 1.0), 1.0);
        let falling: Vec<f32> = (0..30).map(|_| even.hear(0.0, 1.0)).collect();
        assert!((falling[14] - (-1.0_f32).exp()).abs() < 1e-4, "150 ms");
        assert!((falling[29] - (-2.0_f32).exp()).abs() < 1e-4, "300 ms");
        assert_eq!(even.hear(1.0, 1.0), 1.0);
    }

    #[test]
    fn the_mood_changes_over_seconds_and_remembers_for_minutes() {
        let loud = ratio(-10.0);
        let mut mood = Mood::new(ratio(-18.0), ratio(-42.0), STEP);
        let mut after = |seconds: u32, strength: f64| {
            let values = (0..seconds * 100).map(|_| mood.hear(strength));
            values.last().unwrap()
        };
        assert_eq!(after(10, 0.0), 0.0);
        // Louder than ever before, but it takes its time.
        let begins = after(2, loud);
        assert!((0.45..0.55).contains(&begins), "{begins}");
        assert!(after(20, loud) > 0.999);
        // 6 dB quieter, half of the depth.
        let verse = after(10, loud * ratio(-6.0));
        assert!((0.48..0.56).contains(&verse), "{verse}");
        // After three minutes 6 dB are forgotten: it is a quiet song.
        assert!((after(90, loud * ratio(-6.0)) - 0.75).abs() < 0.05);
        assert!(after(90, loud * ratio(-6.0)) > 0.99);
        // Until something louder was heard, what is usual counts.
        let mut mood = Mood::new(ratio(-18.0), ratio(-42.0), STEP);
        let quiet = (0..1_000).map(|_| mood.hear(ratio(-24.0))).last();
        assert!((quiet.unwrap() - 0.5).abs() < 0.05, "{quiet:?}");
    }

    #[test]
    fn the_mood_is_the_middle_between_the_hits_and_what_is_between_them() {
        // Half of the time a hit, and between the hits something that is much quieter.
        let settled = |between: f64| {
            let mut mood = Mood::new(1.0, ratio(-30.0), STEP);
            let sound = [1.0, ratio(between)].into_iter().cycle();
            let values: Vec<f32> = sound.take(1_000).map(|s| mood.hear(s)).collect();
            values[999]
        };
        // The middle is 6 dB down, half of the depth; the loudest is forgotten a little.
        let middles = [-12.0, -6.0].map(settled);
        assert!((0.5..0.54).contains(&middles[0]), "{middles:?}");
        assert!((0.75..0.79).contains(&middles[1]), "{middles:?}");
        // At the start it is as far down as nothing: 18 dB under the quietest music.
        let mut mood = Mood::new(1.0, ratio(-30.0), STEP);
        assert!((mood.decibels + 48.0).abs() < 1e-9);
        assert_eq!(mood.hear(0.0), 0.0);
        assert!((mood.decibels + 48.0).abs() < 1e-9);
    }

    #[test]
    fn a_silence_changes_the_mood_only_when_it_is_no_stop() {
        // What is as good as nothing is at -48 dB, a silence begins 6 dB under it.
        let changes = |strength: f64| {
            let mut mood = Mood::new(1.0, ratio(-30.0), STEP);
            let before = (0..1_000).map(|_| mood.hear(1.0)).last().unwrap();
            let after = (1..400).find(|_| mood.hear(strength) != before);
            // One sound, and the next stop has all of its time again.
            mood.hear(1.0);
            let before = mood.hear(0.0);
            let again = (2..400).find(|_| mood.hear(0.0) != before);
            (after, again)
        };
        assert_eq!(changes(ratio(-53.9)), (Some(1), Some(201)));
        let limit = ratio(-30.0) * ratio(-DEPTH) * ratio(SILENCE);
        assert_eq!(changes(limit), (Some(201), Some(201)));
    }

    #[test]
    fn the_loudest_is_forgotten_by_one_decibel_a_second() {
        let mut loudest = Loudest::new(0.5, 1.0, STEP);
        assert_eq!(loudest.hear(1.0, 0.001), 1.0);
        for _ in 0..1_000 {
            loudest.hear(0.0, 0.001);
        }
        assert!((loudest.now - 0.1).abs() < 1e-9, "{}", loudest.now);
        for _ in 0..3_000 {
            loudest.hear(0.0, 0.001);
        }
        assert_eq!(loudest.now, 0.001);
        assert!(
            Loudest::new(0.5, 1.0, STEP).hear(0.0, 0.0) > 0.49,
            "the start"
        );
    }
}
