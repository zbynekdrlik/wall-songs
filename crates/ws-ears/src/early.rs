//! The sound that drives the motions can come before the band is heard: the band puts it so on a
//! track of its own. It is kept back here for as long, in front of everything else. What comes
//! after it has both sounds at the same moment and does not have to know: the values, the
//! recording, and the films that are made of it.

use dlink::Block;
use std::collections::VecDeque;
use std::ops::Range;

/// The samples of the motions that wait for the band.
pub struct Early {
    channels: Range<usize>,
    /// As many for each of the channels as they come too early.
    waiting: Vec<VecDeque<f64>>,
    /// The block as it goes on, the channels one after the other.
    input: Vec<f64>,
}

impl Early {
    /// `channels` come `ms` too early. There is nothing to do when they do not.
    pub fn new(channels: Range<usize>, ms: u16, rate: u32) -> Option<Early> {
        let samples = usize::from(ms) * rate as usize / 1_000;
        // One more fits in, so that nothing is made on the thread of the device.
        let waiting = || {
            let mut waiting = VecDeque::with_capacity(samples + 1);
            waiting.resize(samples, 0.0);
            waiting
        };
        (samples != 0).then(|| Early {
            waiting: channels.clone().map(|_| waiting()).collect(),
            channels,
            input: Vec::new(),
        })
    }

    /// The input of the block, with what these channels had before. The others are as they were.
    pub fn back(&mut self, block: &Block<'_>) -> &[f64] {
        self.input.clear();
        for channel in 0..block.inputs() {
            self.input.extend_from_slice(block.input(channel));
        }
        let frames = block.frames();
        for (channel, waiting) in self.channels.clone().zip(&mut self.waiting) {
            let samples = &mut self.input[channel * frames..][..frames];
            for sample in samples {
                waiting.push_back(*sample);
                *sample = waiting.pop_front().unwrap_or(0.0);
            }
        }
        &self.input
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channels_of_the_motions_wait_and_the_others_do_not() {
        // 3 ms at 1,000 samples a second, for the second and third of four channels.
        let mut early = Early::new(1..3, 3, 1_000).unwrap();
        let mut heard: Vec<Vec<f64>> = vec![Vec::new(); 4];
        // Blocks that are longer and shorter than what waits.
        let mut number = 0;
        for frames in [2, 5, 1, 4] {
            let sample = |channel: usize, i: usize| (100 * channel + number + i + 1) as f64;
            let input: Vec<f64> = (0..4)
                .flat_map(|channel| (0..frames).map(move |i| sample(channel, i)))
                .collect();
            number += frames;
            let back = early.back(&Block::new(frames, &input, &mut []));
            for (heard, samples) in heard.iter_mut().zip(back.chunks_exact(frames)) {
                heard.extend(samples);
            }
        }
        for (channel, heard) in heard.iter().enumerate() {
            let late = if (1..3).contains(&channel) { 3 } else { 0 };
            let first = (100 * channel + 1) as f64;
            let expected: Vec<f64> = (0..12)
                .map(|i| {
                    if i < late {
                        0.0
                    } else {
                        first + (i - late) as f64
                    }
                })
                .collect();
            assert_eq!(*heard, expected, "channel {channel}");
        }
    }

    #[test]
    fn what_comes_with_the_band_does_not_wait() {
        assert!(Early::new(0..2, 0, 96_000).is_none());
        let samples = |ms, rate| Early::new(0..1, ms, rate).unwrap().waiting[0].len();
        assert_eq!(samples(177, 96_000), 16_992);
        assert_eq!(samples(1_000, 192_000), 192_000);
    }
}
