//! The hits of the bass drum and of the snare.
//!
//! A drum is told from the rest of the band by what it adds to the sound, and to which parts of
//! it, within a few milliseconds:
//!
//! - The bass drum adds deep tones, and at the same moment the click of its beater. The bass
//!   guitar plays the same tones, but it begins softly; a guitar adds more above them.
//! - The snare hisses over a wide range and has a body. Cymbals hiss only at the top, a guitar and
//!   a voice do not hiss. The click of a bass drum hisses too, but it is short and nothing rings
//!   with it.
//!
//! Where something else is loud already, a part of a drum cannot be heard. That is no reason
//! against the drum, but then it has to be stronger.

use crate::even::{FORGET, Loudest};
use crate::filter::{Bass, Strength, between, ratio};
use std::collections::VecDeque;

/// What is added is compared with the loudest of the time from 60 to 25 ms before: a drum has
/// that long to show itself.
const BEFORE: [f64; 2] = [0.060, 0.025];
/// So long after the first sign it is decided what it was. The click of a bass drum comes before
/// its tone and sounds like a snare at first.
const WAIT: f64 = 0.008;
/// A hiss that is still there after this time is no click.
const STAYS: f64 = 0.016;
/// The same drum does not hit again sooner.
const REST: f64 = 0.090;
/// How far under the quietest music (see [`Drums::new`]) a bass drum and the hiss of a snare can
/// be, in decibels. What is much weaker is a soft instrument and no hit.
const QUIETEST: [f64; 2] = [-3.0, -18.0];

/// The strengths a drum is told by.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Parts {
    /// Up to 130 Hz.
    low: f64,
    /// 90 to 200 Hz: a bass drum begins high and falls.
    knock: f64,
    /// 170 to 420 Hz: the skin of the snare.
    body: f64,
    /// 420 to 1500 Hz: above its skin a snare rings, a bass drum has nearly nothing there.
    ring: f64,
    /// 1.5 to 3.5 kHz.
    crack: f64,
    /// 3.5 to 7 kHz: the wires of the snare.
    wires: f64,
    /// From 8 kHz up: cymbals.
    air: f64,
}

impl Parts {
    fn each(self, other: Parts, f: impl Fn(f64, f64) -> f64) -> Parts {
        Parts {
            low: f(self.low, other.low),
            knock: f(self.knock, other.knock),
            body: f(self.body, other.body),
            ring: f(self.ring, other.ring),
            crack: f(self.crack, other.crack),
            wires: f(self.wires, other.wires),
            air: f(self.air, other.air),
        }
    }

    /// What is there now and was not there before.
    fn over(self, before: Parts) -> Parts {
        self.each(before, |now, before| (now - before).max(0.0))
    }
}

fn loudest<'a>(all: impl Iterator<Item = &'a Parts>) -> Parts {
    all.fold(Parts::default(), |top, parts| top.each(*parts, f64::max))
}

fn least<'a>(all: impl Iterator<Item = &'a Parts>) -> Parts {
    let least = all.copied().reduce(|low, parts| low.each(parts, f64::min));
    least.unwrap_or_default()
}

fn mean<'a>(all: impl ExactSizeIterator<Item = &'a Parts>) -> Parts {
    let count = all.len() as f64;
    let sum = all.fold(Parts::default(), |sum, parts| {
        sum.each(*parts, |a, b| a + b)
    });
    sum.each(sum, |sum, _| sum / count)
}

/// A hit that was noticed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Noticed {
    /// Steps since it began.
    pub steps: usize,
    /// 0 to 1, against the loudest hits of the last while.
    pub strength: f32,
}

/// Watches for one drum.
#[derive(Debug, Clone)]
struct Watch {
    state: State,
    /// The loudest of its range, whoever played it.
    loudest: Loudest,
    /// The loudest of its hits.
    strongest: Loudest,
    /// Neither of them is ever less than this.
    quietest: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Waiting,
    /// Something began this many steps ago.
    Listening(usize),
    /// It was a hit; so many steps until the next one can come.
    Resting(usize),
}

impl Watch {
    fn new(quietest: f64, step: f64) -> Watch {
        Watch {
            state: State::Waiting,
            loudest: Loudest::new(0.0, FORGET, step),
            strongest: Loudest::new(0.0, FORGET, step),
            quietest,
        }
    }

    /// The loudest of its range, after this strength; not less than `least`.
    fn top(&mut self, now: f64, least: f64) -> f64 {
        self.loudest.hear(now, least.max(self.quietest))
    }

    /// `judge` gives what the hit added when that which began so many steps ago was one.
    fn step(
        &mut self,
        times: &Times,
        begins: bool,
        judge: impl Fn(usize) -> Option<f64>,
    ) -> Option<Noticed> {
        let strongest = self.strongest.hear(0.0, self.quietest);
        self.state = match self.state {
            State::Waiting if begins => State::Listening(0),
            State::Waiting | State::Resting(0) => State::Waiting,
            State::Resting(steps) => State::Resting(steps - 1),
            State::Listening(steps) => {
                let steps = steps + 1;
                let hit = if steps >= times.wait {
                    judge(steps)
                } else {
                    None
                };
                if let Some(added) = hit {
                    self.state = State::Resting(times.rest);
                    let strongest = self.strongest.hear(added, strongest);
                    // As a height of the wave, not as its square: 6 dB less is half.
                    let strength = (added / strongest).sqrt() as f32;
                    return Some(Noticed { steps, strength });
                }
                if steps >= times.last {
                    State::Waiting
                } else {
                    State::Listening(steps)
                }
            }
        };
        None
    }
}

/// Times in steps, from the first sign.
#[derive(Debug, Clone)]
struct Times {
    /// [`WAIT`].
    wait: usize,
    /// [`STAYS`].
    stays: usize,
    /// It was nothing when it was not a drum by then.
    last: usize,
    /// [`REST`].
    rest: usize,
}

/// The parts of the last steps, the newest last.
#[derive(Debug, Clone)]
struct Past {
    all: VecDeque<Parts>,
    /// [`BEFORE`] in steps.
    before: [usize; 2],
}

impl Past {
    fn push(&mut self, now: Parts) {
        self.all.push_back(now);
        if self.all.len() > self.before[0] + 1 {
            self.all.pop_front();
        }
    }

    /// The loudest of the time before a drum that shows itself now.
    fn before(&self) -> Parts {
        let old = self.all.len().saturating_sub(self.before[1]);
        loudest(self.all.range(..old))
    }

    /// The newest and so many before it.
    fn since(&self, steps: usize) -> impl ExactSizeIterator<Item = &Parts> {
        self.all.range(self.all.len() - 1 - steps..)
    }
}

/// The parts of the sound for both drums.
#[derive(Debug, Clone)]
pub struct Drums {
    low: Bass,
    /// `knock`, `body`, `ring`, `crack`, `wires`, `air`.
    others: [Strength; 6],
    times: Times,
    past: Past,
    kick: Watch,
    snare: Watch,
}

impl Drums {
    /// `quiet` is the strength of the quietest sound that is still music.
    pub fn new(rate: f64, step: f64, quiet: f64) -> Drums {
        let steps = |seconds: f64| (seconds / step).round() as usize;
        let part = |from, to, ms| Strength::new(between(from, to, rate), ms, rate);
        let before = BEFORE.map(steps);
        let [kick, snare] = QUIETEST.map(|under| Watch::new(quiet * ratio(under), step));
        Drums {
            low: Bass::new(28.0, 130.0, 3.0, rate),
            others: [
                part(90.0, 200.0, 3.0),
                part(170.0, 420.0, 3.0),
                part(420.0, 1_500.0, 3.0),
                part(1_500.0, 3_500.0, 2.0),
                part(3_500.0, 7_000.0, 2.0),
                part(8_000.0, 14_000.0, 2.0),
            ],
            times: Times {
                last: before[1],
                wait: steps(WAIT),
                stays: steps(STAYS),
                rest: steps(REST),
            },
            past: Past {
                all: VecDeque::new(),
                before,
            },
            kick,
            snare,
        }
    }

    pub fn hear(&mut self, sample: f64) {
        self.low.hear(sample);
        for part in &mut self.others {
            part.hear(sample);
        }
    }

    /// The strength of the bass.
    pub fn low(&self) -> f64 {
        self.low.now()
    }

    /// Goes one step on; `loudest` is that of the whole sound. Returns the bass drum and the
    /// snare when one of them was noticed just now.
    pub fn step(&mut self, loudest_whole: f64) -> [Option<Noticed>; 2] {
        let [knock, body, ring, crack, wires, air] = self.others.each_ref().map(Strength::now);
        let now = Parts {
            low: self.low.now(),
            knock,
            body,
            ring,
            crack,
            wires,
            air,
        };
        self.past.push(now);
        let past = &self.past;
        let before = past.before();
        let added = now.over(before);

        // A drum is one of the loud things in its range. How far it is under the whole sound at
        // most, so that a song without drums has none.
        let top = self.kick.top(now.low, loudest_whole * ratio(-12.0));
        let begins = added.low.max(added.knock) > 0.05 * top;
        let kick = self.kick.step(&self.times, begins, |steps| {
            kick(loudest(past.since(steps)).over(before), before, top)
        });
        let top = self.snare.top(now.wires, loudest_whole * ratio(-24.0));
        let begins = added.wires > 0.1 * top;
        let stays = self.times.stays;
        let snare = self.snare.step(&self.times, begins, |steps| {
            let peak = loudest(past.since(steps));
            let body = peak.over(before);
            let lasts = steps >= stays && least(past.since(stays)).wires > peak.wires * ratio(-6.0);
            if !lasts && body.ring < loudest_whole * ratio(-16.0) {
                return None;
            }
            snare(mean(past.since(steps)).over(before), body, before, top)
        });
        [kick, snare]
    }
}

/// How much the bass drum gave that added this; `None` when it was something else.
fn kick(added: Parts, before: Parts, top: f64) -> Option<f64> {
    // What was there already goes up and down by itself.
    let heard = |part: f64, before: f64, share: f64| if part > share * before { part } else { 0.0 };
    let low = heard(added.low, before.low, 0.5);
    let knock = heard(added.knock, before.knock, 0.8);
    let thump = low.max(knock);
    let click = heard(added.crack, before.crack, 0.25);
    let enough = added.low * ratio(-30.0);
    let least = if click > enough && added.knock.max(before.knock) > added.low * ratio(-7.0) {
        0.15
    } else if added.crack.max(before.crack) > enough {
        // The click may be hidden behind something else.
        0.45
    } else {
        return None;
    };
    // A deep snare knocks as well, but there is little under its knock.
    let deep = added.low > added.knock * ratio(-14.0) && thump > added.body * ratio(1.0);
    (deep && thump > least * top).then_some(thump)
}

/// The same for the snare. `body` is what was added at the loudest moment, the others are the
/// mean, because a hiss goes up and down by itself.
fn snare(added: Parts, body: Parts, before: Parts, top: f64) -> Option<f64> {
    let Parts {
        crack, wires, air, ..
    } = added;
    let loud = wires > 0.15 * top && wires > 0.7 * before.wires;
    // Cymbals have much more at the top.
    let wide = crack > air * ratio(-17.0) || before.crack > air * ratio(-14.0);
    // Tones have less the higher they are.
    let hiss = wires > crack * ratio(-9.0) && air > wires * ratio(-12.0);
    // The click of a bass drum hisses too.
    let not_kick = wires > body.low.max(body.knock) * ratio(-17.0);
    let skin = body.body > wires * ratio(-12.0) || before.body > wires * ratio(-8.0);
    (loud && wide && hiss && not_kick && skin).then_some(wires)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// In decibels: low, knock, body, crack, wires, air.
    fn parts(decibels: [f64; 6]) -> Parts {
        let [low, knock, body, crack, wires, air] = decibels.map(ratio);
        Parts {
            low,
            knock,
            body,
            // The rules of one drum do not ask for it.
            ring: 0.0,
            crack,
            wires,
            air,
        }
    }

    /// Nothing that could be heard, in decibels.
    const NO: f64 = -90.0;
    const NOTHING: [f64; 6] = [NO; 6];

    /// Changes one part.
    fn with(mut decibels: [f64; 6], changes: &[(usize, f64)]) -> [f64; 6] {
        for (part, value) in changes {
            decibels[*part] = *value;
        }
        decibels
    }

    const LOW: usize = 0;
    const KNOCK: usize = 1;
    const BODY: usize = 2;
    const CRACK: usize = 3;
    const WIRES: usize = 4;
    const AIR: usize = 5;

    fn near(a: Option<f64>, b: Option<f64>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-9,
            (a, b) => a == b,
        }
    }

    #[test]
    fn a_bass_drum_is_a_deep_tone_with_a_click() {
        const DRUM: [f64; 6] = [0.0, -3.0, -10.0, -20.0, -30.0, -30.0];
        // What it adds, what was there before, the loudest of its range, how much it gives.
        let cases: [(&[_], &[_], f64, Option<f64>); 27] = [
            (&[], &[], 0.0, Some(0.0)),
            (&[(KNOCK, 2.0)], &[], 0.0, Some(2.0)),
            // Against the loudest of its range.
            (&[], &[], 8.1, Some(0.0)),
            (&[], &[], 8.4, None),
            // The click is hidden: then it has to be louder.
            (&[(CRACK, NO)], &[(CRACK, -20.0)], 3.4, Some(0.0)),
            (&[(CRACK, NO)], &[(CRACK, -20.0)], 3.6, None),
            (&[], &[(CRACK, -14.1)], 5.0, Some(0.0)),
            (&[], &[(CRACK, -13.9)], 5.0, None),
            // No click at all.
            (&[(CRACK, -29.9)], &[], 0.0, Some(0.0)),
            (&[(CRACK, -30.1)], &[], 0.0, None),
            (&[(CRACK, NO)], &[(CRACK, -29.9)], 0.0, Some(0.0)),
            (&[(CRACK, NO)], &[(CRACK, -30.1)], 0.0, None),
            // It begins higher than it goes on, or that is hidden.
            (&[(KNOCK, -6.9)], &[], 5.0, Some(0.0)),
            (&[(KNOCK, -7.1)], &[], 5.0, None),
            (&[(KNOCK, -7.1)], &[], 3.0, Some(0.0)),
            (&[(KNOCK, -20.0)], &[(KNOCK, -6.9)], 5.0, Some(0.0)),
            (&[(KNOCK, -20.0)], &[(KNOCK, -7.1)], 5.0, None),
            // Tones that go on count only when much is added to them.
            (&[], &[(LOW, 2.9)], 0.0, Some(0.0)),
            (&[], &[(LOW, 3.1)], 0.0, Some(-3.0)),
            (&[(KNOCK, 2.0)], &[(KNOCK, 2.9)], 0.0, Some(2.0)),
            (&[(KNOCK, 2.0)], &[(KNOCK, 3.1)], 0.0, Some(0.0)),
            // A guitar has more above.
            (&[(BODY, -1.1)], &[], 0.0, Some(0.0)),
            (&[(BODY, -0.9)], &[], 0.0, None),
            (&[(BODY, 0.9), (KNOCK, 2.0)], &[], 0.0, Some(2.0)),
            (&[(BODY, 1.1), (KNOCK, 2.0)], &[], 0.0, None),
            // A deep snare has nothing under its knock.
            (&[(LOW, -13.9), (KNOCK, 0.0)], &[], 0.0, Some(0.0)),
            (&[(LOW, -14.1), (KNOCK, 0.0)], &[], 0.0, None),
        ];
        for (added, before, top, expected) in cases {
            let what = format!("{added:?} over {before:?}, top {top}");
            let added = parts(with(DRUM, added));
            let got = kick(added, parts(with(NOTHING, before)), ratio(top));
            assert!(near(got, expected.map(ratio)), "{what}: {got:?}");
        }
        let no_bass = Parts {
            low: 0.0,
            ..parts(with(DRUM, &[(KNOCK, 0.0)]))
        };
        assert_eq!(kick(no_bass, Parts::default(), 1.0), None);
    }

    #[test]
    fn a_snare_is_a_wide_hiss_with_a_body() {
        const HISS: [f64; 6] = [NO, NO, NO, -3.0, 0.0, -3.0];
        const DRUM: [f64; 6] = [NO, NO, -6.0, NO, NO, NO];
        // What it adds all the time and at the loudest moment, what was there before, the loudest
        // of its range, and whether it is one.
        let cases: [(&[_], &[_], &[_], f64, bool); 22] = [
            (&[], &[], &[], 0.0, true),
            (&[], &[], &[], 8.1, true),
            (&[], &[], &[], 8.4, false),
            (&[], &[], &[(WIRES, 1.5)], 0.0, true),
            (&[], &[], &[(WIRES, 1.6)], 0.0, false),
            // A cymbal has much more at the top, unless the rest is hidden.
            (&[(AIR, 10.0), (CRACK, -6.9)], &[], &[], 0.0, true),
            (&[(AIR, 10.0), (CRACK, -7.1)], &[], &[], 0.0, false),
            (
                &[(AIR, 10.0), (CRACK, NO)],
                &[],
                &[(CRACK, -3.9)],
                0.0,
                true,
            ),
            (
                &[(AIR, 10.0), (CRACK, NO)],
                &[],
                &[(CRACK, -4.1)],
                0.0,
                false,
            ),
            // Tones have less the higher they are.
            (&[(CRACK, 8.9)], &[], &[], 0.0, true),
            (&[(CRACK, 9.1)], &[], &[], 0.0, false),
            (&[(AIR, -11.9)], &[], &[], 0.0, true),
            (&[(AIR, -12.1)], &[], &[], 0.0, false),
            // The click of a bass drum.
            (&[], &[(LOW, 16.9)], &[], 0.0, true),
            (&[], &[(LOW, 17.1)], &[], 0.0, false),
            (&[], &[(KNOCK, 16.9)], &[], 0.0, true),
            (&[], &[(KNOCK, 17.1)], &[], 0.0, false),
            // The skin, or what may hide it.
            (&[], &[(BODY, -11.9)], &[], 0.0, true),
            (&[], &[(BODY, -12.1)], &[], 0.0, false),
            (&[], &[(BODY, NO)], &[(BODY, -7.9)], 0.0, true),
            (&[], &[(BODY, NO)], &[(BODY, -8.1)], 0.0, false),
            (&[], &[(BODY, NO)], &[], 0.0, false),
        ];
        for (added, loudest, before, top, expected) in cases {
            let what = format!("{added:?}, {loudest:?} over {before:?}, top {top}");
            let (added, loudest) = (parts(with(HISS, added)), parts(with(DRUM, loudest)));
            let got = snare(added, loudest, parts(with(NOTHING, before)), ratio(top));
            assert!(near(got, expected.then_some(1.0)), "{what}: {got:?}");
        }
    }

    const TIMES: Times = Times {
        wait: 3,
        stays: 4,
        last: 6,
        rest: 4,
    };

    #[test]
    fn what_begins_is_judged_after_the_wait_until_it_is_too_late() {
        let mut watch = Watch::new(0.0, 1e-9);
        let asked = RefCell::new(Vec::new());
        let mut step = |begins| {
            let judge = |steps| {
                asked.borrow_mut().push(steps);
                None
            };
            assert_eq!(watch.step(&TIMES, begins, judge), None);
        };
        step(false);
        for begins in [true, false, false, false, false, false, false, false, false] {
            step(begins);
        }
        assert_eq!(asked.take(), [3, 4, 5, 6]);
        // What goes on is asked again from its new beginning.
        for _ in 0..14 {
            step(true);
        }
        assert_eq!(asked.take(), [3, 4, 5, 6, 3, 4, 5, 6]);
    }

    #[test]
    fn after_a_hit_the_drum_rests() {
        let mut watch = Watch::new(0.0, 1e-9);
        let hits = (0..30).filter_map(|i| {
            let hit = watch.step(&TIMES, true, |_| Some(1.0))?;
            Some((i, hit.steps))
        });
        assert_eq!(hits.collect::<Vec<_>>(), [(3, 3), (12, 3), (21, 3)]);
    }

    #[test]
    fn a_hit_is_as_strong_as_it_is_high_against_the_strongest() {
        // One decibel is forgotten at every step.
        let strengths = |step: f64, second: f64| {
            let mut watch = Watch::new(0.0, step);
            let mut hits = (0..13).filter_map(|i| {
                let added = if i < 9 { 4.0 } else { second };
                watch.step(&TIMES, true, |_| Some(added))
            });
            [(); 2].map(|()| hits.next().unwrap().strength)
        };
        assert_eq!(strengths(1e-9, 1.0), [1.0, 0.5]);
        assert_eq!(strengths(1e-9, 16.0), [1.0, 1.0]);
        // Nine steps later 9 dB are forgotten; what is 12 dB quieter is 3 dB under the rest.
        let [first, second] = strengths(1.0, 4.0 * ratio(-12.0));
        assert_eq!(first, 1.0);
        assert!(
            (f64::from(second) - ratio(-3.0).sqrt()).abs() < 1e-6,
            "{second}"
        );
        // A soft song has no full hits, however long it lasts.
        let mut watch = Watch::new(4.0, 1e-9);
        let hits = (0..30).filter_map(|_| watch.step(&TIMES, true, |_| Some(1.0)));
        assert_eq!(hits.map(|hit| hit.strength).collect::<Vec<_>>(), [0.5; 3]);
        assert_eq!([3.0, 5.0].map(|now| watch.top(now, 1.0)), [4.0, 5.0]);
        assert!((watch.top(0.0, 9.0) - 9.0).abs() < 1e-6, "for a loud band");
    }

    #[test]
    fn a_drum_is_compared_with_the_time_before_it() {
        let low = |low| Parts {
            low,
            ..Parts::default()
        };
        let mut past = Past {
            all: VecDeque::new(),
            before: [5, 2],
        };
        let mut before = |now| {
            past.push(low(now));
            let since: Vec<f64> = past.since(0).map(|parts| parts.low).collect();
            assert_eq!(since, [now]);
            past.before().low
        };
        // From five to two steps before the newest one.
        let steps = [9.0, 1.0, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let expected = [0.0, 0.0, 9.0, 9.0, 9.0, 9.0, 2.0, 2.0, 1.0];
        assert_eq!(steps.map(&mut before), expected);
        let since: Vec<f64> = past.since(2).map(|parts| parts.low).collect();
        assert_eq!(since, [1.0, 1.0, 1.0]);

        let many = [low(1.0), low(4.0)];
        assert_eq!(loudest(many.iter()), low(4.0));
        assert_eq!(mean(many.iter()), low(2.5));
        assert_eq!(least(many.iter()), low(1.0));
        assert_eq!(least([].iter()), low(0.0));
        assert_eq!(low(4.0).over(low(1.0)), low(3.0));
        assert_eq!(low(1.0).over(low(4.0)), low(0.0), "never less than nothing");
    }
}
