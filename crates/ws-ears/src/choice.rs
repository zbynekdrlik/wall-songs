//! Which of two sounds drives the motions: the track that the band has for it, or the drums.
//!
//! A silence on the track does not say which: the band cuts its clips so that things stand still
//! where it wants. So it goes by the song. In one that had a sound on the track when it was played
//! last, the track drives from the first beat on. In any other the drums do until the track has a
//! sound, and from then on the track does until the next song.
//!
//! What drives takes the place of the drums in front of everything else. The values, the
//! recording and the films made of it have the same sound, and none of them has to know.

use crate::early::Early;
use dlink::Block;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use tracing::info;
use ws_wire::own::{Own, Playing};

/// A sample of the track is a sound from 60 dB under full scale on.
const SOUND: f64 = 0.001;
/// So many seconds with a sound belong to the song for sure. The service hears a moment late that
/// the next song has begun.
const SURE: f64 = 1.0;
/// When nobody knows the song, the drums drive after so many seconds of silence on the track.
const SILENT: f64 = 60.0;
/// The change from one to the other, in seconds. A track that comes early is noticed before it
/// waits, so it drives alone by the time the band is heard.
const FADE: f64 = 0.15;

/// What the thread of the device and the others tell each other.
#[derive(Default)]
pub struct Talk {
    /// See [`packed`].
    playing: AtomicU32,
    connected: AtomicBool,
    drives: AtomicBool,
    /// The song that had a sound, as if it were played.
    sounded: AtomicU32,
}

impl Talk {
    /// Which song it is, for the thread of the device.
    pub fn plays(&self, playing: Playing) {
        self.playing.store(packed(playing), Ordering::Relaxed);
    }

    pub fn playing(&self) -> Playing {
        unpacked(self.playing.load(Ordering::Relaxed))
    }

    /// Whether anybody sends the track.
    pub fn is_connected(&self, connected: bool) {
        if self.connected.swap(connected, Ordering::Relaxed) != connected {
            info!(connected, "the band's own track");
        }
    }

    pub fn told(&self) -> Own {
        Own {
            connected: self.connected.load(Ordering::Relaxed),
            drives: self.drives.load(Ordering::Relaxed),
            sounded: unpacked(self.sounded.load(Ordering::Relaxed)).song,
        }
    }
}

/// Which song it is in one number, so that nobody has to wait for the other: its own number, whether
/// it is known at all, and whether the track drives.
fn packed(playing: Playing) -> u32 {
    let [low, high] = playing.song.unwrap_or(0).to_le_bytes();
    let (is_known, own) = (playing.song.is_some(), playing.own);
    u32::from_le_bytes([low, high, u8::from(is_known), u8::from(own)])
}

fn unpacked(all: u32) -> Playing {
    let [low, high, is_known, own] = all.to_le_bytes();
    Playing {
        song: (is_known == 1).then_some(u16::from_le_bytes([low, high])),
        own: own == 1,
    }
}

/// The channels of the drums and of the track.
pub struct Choice {
    drums: Range<usize>,
    own: Range<usize>,
    early: Early,
    rate: f64,
    talk: Arc<Talk>,
    song: Option<u16>,
    is_own: bool,
    /// Samples of this song with a sound on the track.
    loud: usize,
    /// Samples since the last one.
    silent: usize,
    /// How much of what drives is the track, from 0 to 1.
    share: f64,
}

impl Choice {
    /// The track comes `early_ms` before the band is heard.
    pub fn new(
        [drums, own]: [Range<usize>; 2],
        early_ms: u16,
        rate: u32,
        talk: Arc<Talk>,
    ) -> Choice {
        Choice {
            early: Early::new(own.clone(), early_ms, rate),
            drums,
            own,
            rate: f64::from(rate),
            talk,
            song: None,
            is_own: false,
            loud: 0,
            silent: 0,
            share: 0.0,
        }
    }

    /// The input of the block, with what drives in the place of the drums. The drums themselves are
    /// in the first channel of the track, all of them together.
    pub fn choose(&mut self, block: &Block<'_>) -> &[f64] {
        let goal = f64::from(u8::from(self.drives(block)));
        let step = 1.0 / (FADE * self.rate);
        let frames = block.frames();
        let samples = self.early.back(block);
        for i in 0..frames {
            self.share += (goal - self.share).clamp(-step, step);
            let mut sum = 0.0;
            for (place, channel) in self.drums.clone().enumerate() {
                let own = self.own.start + place % self.own.len();
                let own = samples[own * frames + i];
                let drum = &mut samples[channel * frames + i];
                sum += *drum;
                *drum = (1.0 - self.share) * *drum + self.share * own;
            }
            samples[self.own.start * frames + i] = sum / self.drums.len() as f64;
        }
        samples
    }

    /// Whether the track drives from this block on.
    fn drives(&mut self, block: &Block<'_>) -> bool {
        let playing = self.talk.playing();
        if playing.song.is_some() && playing.song != self.song {
            (self.song, self.is_own, self.loud) = (playing.song, playing.own, 0);
        }
        let mut samples = self.own.clone().flat_map(|channel| block.input(channel));
        if samples.any(|sample| sample.abs() >= SOUND) {
            self.is_own = true;
            self.loud += block.frames();
            self.silent = 0;
        } else {
            self.silent += block.frames();
        }
        let after = |samples: usize, seconds: f64| samples as f64 >= seconds * self.rate;
        if playing.song.is_none() && after(self.silent, SILENT) {
            self.is_own = false;
        }
        let drives = self.is_own && self.talk.connected.load(Ordering::Relaxed);
        self.talk.drives.store(drives, Ordering::Relaxed);
        let song = self.song.filter(|_| after(self.loud, SURE));
        let sounded = packed(Playing { song, own: false });
        self.talk.sounded.store(sounded, Ordering::Relaxed);
        drives
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 1_000;
    const FRAMES: usize = 50;

    /// Two channels of the drums, one of the hall and two of the track. All but the track always
    /// have the same sample.
    struct Try {
        talk: Arc<Talk>,
        choice: Choice,
    }

    const DRUMS: [f64; 2] = [0.5, 0.25];
    const HALL: f64 = 0.125;

    impl Try {
        fn new(early_ms: u16) -> Try {
            let talk = Arc::new(Talk::default());
            talk.is_connected(true);
            let choice = Choice::new([0..2, 3..5], early_ms, RATE as u32, talk.clone());
            Try { talk, choice }
        }

        fn plays(&self, song: Option<u16>, own: bool) {
            self.talk.plays(Playing { song, own });
        }

        /// So many blocks with this on both channels of the track, and what the first channel of
        /// the drums and the first one of the track have after that.
        fn blocks(&mut self, count: usize, track: [f64; 2]) -> Vec<[f64; 2]> {
            let all = [DRUMS[0], DRUMS[1], HALL, track[0], track[1]];
            let input: Vec<f64> = all.iter().flat_map(|sample| [*sample; FRAMES]).collect();
            let mut heard = Vec::new();
            for _ in 0..count {
                let samples = self.choice.choose(&Block::new(FRAMES, &input, &mut []));
                assert_eq!(samples.len(), input.len());
                assert_eq!(samples[2 * FRAMES..3 * FRAMES], [HALL; FRAMES]);
                assert_eq!(
                    samples[3 * FRAMES..4 * FRAMES],
                    [0.375; FRAMES],
                    "the drums"
                );
                heard.extend((0..FRAMES).map(|i| [samples[i], samples[FRAMES + i]]));
            }
            heard
        }

        /// Which of the two drives alone in the end; `None` for a mix.
        fn is_own(&mut self, count: usize, track: f64) -> Option<bool> {
            let last = *self.blocks(count, [track, -track]).last().unwrap();
            let drives = self.talk.told().drives;
            match last {
                DRUMS => Some(false),
                [a, b] if [a, b] == [track, -track] => Some(true),
                _ => None,
            }
            .inspect(|is_own| assert_eq!(*is_own, drives))
        }
    }

    const LOUD: f64 = 0.75;

    #[test]
    fn the_drums_drive_until_the_track_has_a_sound() {
        let mut both = Try::new(0);
        both.plays(Some(143), false);
        assert_eq!(both.is_own(100, 0.0), Some(false));
        assert_eq!(both.is_own(1, 0.000_9), Some(false), "that is no sound");
        assert_eq!(both.is_own(1, 0.001), None);
        assert_eq!(
            both.is_own(3, 0.0),
            Some(true),
            "the band wants it to stand still"
        );
        assert_eq!(
            both.is_own(2_000, 0.0),
            Some(true),
            "for as long as the song goes on"
        );
        both.plays(None, false);
        both.plays(Some(143), false);
        assert_eq!(both.is_own(4, 0.0), Some(true), "it is the same song");
        both.plays(Some(144), false);
        assert_eq!(both.is_own(4, 0.0), Some(false));
        both.plays(Some(145), true);
        assert_eq!(both.is_own(4, 0.0), Some(true), "it had one the last time");
        both.plays(Some(0), false);
        assert_eq!(
            both.is_own(4, 0.0),
            Some(false),
            "0 is a number like others"
        );
    }

    #[test]
    fn without_a_song_the_drums_come_back_after_a_minute_of_silence() {
        let mut both = Try::new(0);
        assert_eq!(both.is_own(4, LOUD), Some(true));
        let minute = 60 * RATE / FRAMES;
        assert_eq!(both.is_own(minute - 1, 0.0), Some(true));
        assert!(both.talk.told().drives);
        both.blocks(1, [0.0; 2]);
        assert!(!both.talk.told().drives);
        assert_eq!(both.is_own(3, 0.0), Some(false));
        // A sound begins the minute anew.
        both.is_own(4, LOUD);
        both.is_own(minute - 1, 0.0);
        both.is_own(1, LOUD);
        assert_eq!(both.is_own(minute - 1, 0.0), Some(true));
    }

    #[test]
    fn a_track_that_nobody_sends_drives_nothing() {
        let mut both = Try::new(0);
        both.plays(Some(143), true);
        assert_eq!(both.is_own(4, 0.0), Some(true));
        both.talk.is_connected(false);
        assert_eq!(both.is_own(4, 0.0), Some(false));
        both.talk.is_connected(true);
        assert_eq!(both.is_own(4, 0.0), Some(true));
    }

    #[test]
    fn the_change_takes_a_moment_and_has_no_jump() {
        let mut both = Try::new(0);
        both.plays(Some(1), false);
        both.blocks(1, [0.0; 2]);
        let heard = both.blocks(4, [LOUD, LOUD]);
        // From 0.5 to 0.75 and from 0.25 to 0.75 in 150 samples.
        for (i, [left, right]) in heard.iter().enumerate() {
            let share = ((i + 1) as f64 / 150.0).min(1.0);
            assert!((left - (0.5 + 0.25 * share)).abs() < 1e-9, "{i}: {left}");
            assert!((right - (0.25 + 0.5 * share)).abs() < 1e-9, "{i}: {right}");
        }
        both.plays(Some(2), false);
        let back = both.blocks(4, [0.0; 2]);
        assert!((back[74][0] - 0.25).abs() < 1e-9, "{:?}", back[74]);
        assert_eq!(back[150], DRUMS);
    }

    #[test]
    fn a_track_that_comes_early_drives_alone_when_its_sound_is_heard() {
        let mut both = Try::new(200);
        both.plays(Some(1), false);
        both.blocks(1, [0.0; 2]);
        let heard = both.blocks(5, [LOUD, LOUD]);
        assert!(heard[0][0] < 0.5, "it changes at once, to a silence yet");
        assert_eq!((heard[199], heard[200]), ([0.0; 2], [LOUD; 2]));
    }

    #[test]
    fn a_song_has_a_track_after_a_second_with_a_sound() {
        let mut both = Try::new(0);
        both.plays(Some(1), false);
        let second = RATE / FRAMES;
        both.blocks(second - 1, [0.0, LOUD]);
        both.blocks(100, [0.0; 2]);
        assert_eq!(both.talk.told().sounded, None);
        both.blocks(1, [0.0, LOUD]);
        assert_eq!(both.talk.told().sounded, Some(1), "one channel is enough");
        both.blocks(100, [0.0; 2]);
        assert_eq!(both.talk.told().sounded, Some(1), "it stays");
        both.plays(Some(2), true);
        both.blocks(1, [0.0; 2]);
        let told = both.talk.told();
        let next = Own {
            connected: true,
            drives: true,
            sounded: None,
        };
        assert_eq!(told, next, "the next song has not had one yet");
    }

    #[test]
    fn one_channel_of_the_track_is_for_all_of_the_drums() {
        let talk = Arc::new(Talk::default());
        talk.is_connected(true);
        let mut choice = Choice::new([0..2, 2..3], 0, 10, talk);
        let input: Vec<f64> = [0.5, 0.25, LOUD].iter().flat_map(|s| [*s; 2]).collect();
        let samples = choice.choose(&Block::new(2, &input, &mut [])).to_vec();
        // At ten samples a second the change is over with the second one.
        assert_eq!([samples[1], samples[3]], [LOUD; 2]);
        assert_eq!(samples[4..], [0.375; 2]);
    }
}
