//! What the drawing hears.

use std::collections::VecDeque;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use ws_api::SoundState;
use ws_engine::SHUTTER;
use ws_model::Sound;
use ws_sound::{Recorded, later};

/// Values older than this say nothing about now. They come every few milliseconds and are about
/// 15 ms old by then, the way through the Dante network.
const OLD: Duration = Duration::from_millis(200);
/// Under this a sound cannot be seen. A value goes down slowly and never quite ends.
const SILENT: f32 = 0.01;

/// What a picture hears: the sound of its moment, and that of one [`SHUTTER`] before, so that what
/// follows the loudness is blurred along its way.
pub type Sounds = [Sound; 2];

/// Where the sound of a picture comes from.
pub enum Source {
    /// From nowhere: a made-up drum takes its place.
    Nothing,
    /// From a file that is played beside the notes, from the moment they start.
    File(Recorded, Arc<OnceLock<Instant>>),
    /// From the program that listens to the band: values with their moments.
    Band(Receiver<(Instant, Sound)>),
}

pub struct Hearing {
    source: Source,
    /// The last values of the band. The first ones are one [`SHUTTER`] older than the newest.
    values: VecDeque<(Instant, Sound)>,
    level: f32,
    /// Whether there is any sound now, if only a soft one.
    heard: bool,
    /// The first and the last phrase that came since there was a sound.
    unheard: Option<(Instant, Instant)>,
}

impl Hearing {
    pub fn new(source: Source) -> Hearing {
        Hearing {
            source,
            values: VecDeque::new(),
            level: 0.0,
            heard: false,
            unheard: None,
        }
    }

    /// The sound at `now`. It is there or it is not, nobody waits for it.
    pub fn at(&mut self, now: Instant) -> Option<Sounds> {
        let shutter = Duration::from_secs_f64(SHUTTER);
        let sounds = match &self.source {
            Source::Nothing => None,
            Source::File(sound, start) => {
                let since = start
                    .get()
                    .map(|start| now.saturating_duration_since(*start));
                let since = since.map(|since| since.as_secs_f64());
                Some(since.map_or([Sound::SILENCE; 2], |since| {
                    [since, since - SHUTTER].map(|seconds| sound.at(seconds))
                }))
            }
            Source::Band(news) => {
                self.values.extend(news.try_iter());
                let newest = self.values.back().map(|(at, _)| *at);
                let far = |(at, _): &(Instant, Sound)| newest >= Some(*at + shutter);
                while self.values.get(1).is_some_and(far) {
                    self.values.pop_front();
                }
                let heard = |value: Option<&(Instant, Sound)>, now: Instant| {
                    let (at, sound) = value?;
                    let age = now.saturating_duration_since(*at);
                    (age < OLD).then(|| later(sound, age.as_secs_f64()))
                };
                let sounds = [
                    heard(self.values.back(), now),
                    heard(self.values.front(), now - shutter),
                ];
                Some(sounds.map(|sound| sound.unwrap_or(Sound::SILENCE)))
            }
        };
        let now = sounds.map_or(Sound::SILENCE, |[now, _]| now);
        self.level = now.level;
        // Soft strings move one part of the sound when the whole does not count as music yet.
        let values = [now.low, now.mid, now.high, now.level];
        self.heard = values.iter().any(|value| *value >= SILENT);
        if self.heard {
            self.unheard = None;
        }
        sounds
    }

    /// Ableton asked for a phrase. When it plays, there should be a sound too.
    pub fn phrase(&mut self, now: Instant) {
        if !self.heard {
            let first = self.unheard.map_or(now, |(first, _)| first);
            self.unheard = Some((first, now));
        }
    }

    /// Writes down what the last picture was drawn with. How the listening to the band goes is
    /// known better by [`crate::ears`].
    pub fn tell(&self, sound: &mut ws_api::Sound) {
        match self.source {
            Source::Nothing => sound.state = SoundState::MadeUp,
            Source::File(..) => sound.state = SoundState::File,
            Source::Band(_) => {}
        }
        sound.level = self.level;
        let unheard = self.unheard.map(|(first, last)| last - first);
        sound.unheard_s = unheard.map_or(0, |time| time.as_secs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, tone};
    use std::sync::mpsc::channel;
    use ws_model::{Hit, Hits};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_file_is_heard_from_the_moment_the_notes_begin() {
        let folder = Folder::new("hearing");
        let file = folder.write_sound("tone.wav", &tone(1.0, 2.0));
        let start = Arc::new(OnceLock::new());
        let source = Source::File(Recorded::read(&file).unwrap(), start.clone());
        let mut hearing = Hearing::new(source);
        let begin = Instant::now() + Duration::from_secs(5);
        let mut low = |ms| hearing.at(begin + MS(ms)).unwrap()[0].low;
        assert_eq!(low(1_500), 0.0, "nothing has begun");
        start.set(begin).unwrap();
        assert_eq!(low(900), 0.0);
        assert!(low(1_500) > 0.9, "{}", low(1_500));
        // The tone has just begun: a shutter before it was weaker.
        let [now, before] = hearing.at(begin + MS(1_020)).unwrap();
        let sound = Recorded::read(&file).unwrap();
        assert_eq!([now, before], [1.02, 1.02 - SHUTTER].map(|s| sound.at(s)));
        assert!(before.low < now.low, "{before:?} {now:?}");
        let mut low = |ms| hearing.at(begin + MS(ms)).unwrap()[0].low;
        assert_eq!(low(2_500), 0.0, "it is over");
        let before = hearing.at(begin - Duration::from_secs(1));
        assert_eq!(before, Some([Sound::SILENCE; 2]));
        assert_eq!(Hearing::new(Source::Nothing).at(begin), None);
    }

    #[test]
    fn of_the_band_the_newest_values_count_with_their_age() {
        let (tell, news) = channel();
        let mut hearing = Hearing::new(Source::Band(news));
        let start = Instant::now();
        let nothing = Some([Sound::SILENCE; 2]);
        assert_eq!(hearing.at(start), nothing, "nothing came yet");
        let hit = |seconds| Hit {
            seconds,
            strength: 1.0,
        };
        let sound = |level, seconds| Sound {
            level,
            kick: Hits([Some(hit(seconds)), None, None, None]),
            ..Sound::SILENCE
        };
        tell.send((start, sound(0.2, 0.5))).unwrap();
        tell.send((start + MS(10), sound(0.8, 0.01))).unwrap();
        let mut heard = |ms| hearing.at(start + MS(ms)).unwrap()[0];
        let now = heard(30);
        assert_eq!(now.level, 0.8);
        let seconds = now.kick.0[0].unwrap().seconds;
        assert!((seconds - 0.03).abs() < 1e-9, "{seconds}");
        // Nothing new: the same values, only older, until they are too old.
        assert_eq!(heard(209).level, 0.8);
        assert_eq!(heard(210), Sound::SILENCE);
        // A moment that is still to come is now.
        tell.send((start + MS(500), sound(0.3, 0.02))).unwrap();
        assert_eq!(heard(490), sound(0.3, 0.02));
        drop(tell);
        assert_eq!(heard(900), Sound::SILENCE, "the program is gone");
    }

    #[test]
    fn the_sound_of_a_shutter_before_is_known_too() {
        let (tell, news) = channel();
        let mut hearing = Hearing::new(Source::Band(news));
        let start = Instant::now();
        let sound = |level, seconds| Sound {
            level,
            snare: Hits([
                Some(Hit {
                    seconds,
                    strength: 1.0,
                }),
                None,
                None,
                None,
            ]),
            ..Sound::SILENCE
        };
        // A value every 5 ms, and a picture 12 ms after the last one.
        for step in 0..=20 {
            let level = step as f32 / 100.0;
            let value = sound(level, 0.005 * f64::from(step));
            tell.send((start + MS(5 * step as u64), value)).unwrap();
        }
        let [now, before] = hearing.at(start + MS(112)).unwrap();
        // The newest value that is at least 16.7 ms older than the last one is that of 80 ms.
        assert_eq!((now.level, before.level), (0.2, 0.16));
        let seconds = |sound: Sound| sound.snare.0[0].unwrap().seconds;
        assert!((seconds(now) - 0.112).abs() < 1e-6, "{now:?}");
        assert!((seconds(before) - 0.112 + SHUTTER).abs() < 1e-6);
        assert_eq!(hearing.values.len(), 5, "no more are kept");
        // After a pause the old ones say nothing about the time before.
        tell.send((start + MS(900), sound(0.5, 0.0))).unwrap();
        let [now, before] = hearing.at(start + MS(900)).unwrap();
        assert_eq!((now, before), (sound(0.5, 0.0), Sound::SILENCE));
    }

    #[test]
    fn it_tells_how_strong_the_sound_is_and_for_how_long_phrases_come_without_one() {
        let (tell, news) = channel();
        let mut hearing = Hearing::new(Source::Band(news));
        let start = Instant::now();
        let mut picture = |s, level, phrase| {
            let now = start + Duration::from_secs(s);
            let sound = Sound {
                level,
                ..Sound::SILENCE
            };
            tell.send((now, sound)).unwrap();
            hearing.at(now);
            if phrase {
                hearing.phrase(now);
            }
            let mut told = ws_api::Sound {
                state: SoundState::Hearing,
                ..Default::default()
            };
            hearing.tell(&mut told);
            assert_eq!((told.state, told.level), (SoundState::Hearing, level));
            told.unheard_s
        };
        assert_eq!(picture(1, 0.5, true), 0);
        assert_eq!(picture(2, 0.009, false), 0);
        // One phrase after the end of a song says nothing.
        assert_eq!(picture(3, 0.0, true), 0);
        assert_eq!(picture(60, 0.0, false), 0);
        assert_eq!(picture(63, 0.0, true), 60);
        assert_eq!(picture(70, 0.0, false), 60, "only phrases count");
        assert_eq!(picture(75, 0.0, true), 72);
        assert_eq!(picture(76, 0.01, true), 0, "there it is");
        assert_eq!(picture(77, 0.0, true), 0);
        assert_eq!(picture(79, 0.0, true), 2);
    }

    #[test]
    fn a_sound_too_soft_for_the_whole_is_heard_all_the_same() {
        let start = Instant::now();
        let unheard = |sound: Sound| {
            let (tell, news) = channel();
            let mut hearing = Hearing::new(Source::Band(news));
            for seconds in [0, 30] {
                let now = start + Duration::from_secs(seconds);
                tell.send((now, sound)).unwrap();
                hearing.at(now);
                hearing.phrase(now);
            }
            let mut told = ws_api::Sound::default();
            hearing.tell(&mut told);
            told.unheard_s
        };
        let silence = Sound::SILENCE;
        assert_eq!(unheard(silence), 30);
        // The mood goes on when nobody plays.
        assert_eq!(
            unheard(Sound {
                mood: 0.5,
                ..silence
            }),
            30
        );
        assert_eq!(
            unheard(Sound {
                low: 0.01,
                ..silence
            }),
            0
        );
        assert_eq!(
            unheard(Sound {
                mid: 0.01,
                ..silence
            }),
            0
        );
        assert_eq!(
            unheard(Sound {
                high: 0.01,
                ..silence
            }),
            0
        );
    }

    #[test]
    fn a_sound_that_is_not_the_band_says_so() {
        let folder = Folder::new("hearing-source");
        let file = folder.write_sound("tone.wav", &tone(0.0, 1.0));
        let file = Source::File(Recorded::read(&file).unwrap(), Arc::default());
        let state = |source| {
            let mut told = ws_api::Sound::default();
            Hearing::new(source).tell(&mut told);
            told.state
        };
        assert_eq!(state(Source::Nothing), SoundState::MadeUp);
        assert_eq!(state(file), SoundState::File);
        assert_eq!(state(Source::Band(channel().1)), SoundState::Starting);
    }
}
