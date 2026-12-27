//! The real sound of the songs for a page, while somebody listens there: packets of Opus, 20 ms
//! each, for the service ([`ws_wire::hall`]).

use crate::feed::{FULL, Feed, NOBODY, Piece, Pieces, feed};
use dstack_resample::{ConvertError, Converter, Fixed};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender};
use std::time::Duration;
use tracing::{error, info};
use wstack_listen::encode::Encoder;
use wstack_listen::{FRAME, RATE, SIDES};

/// Pieces between the two threads: a fifth of a second and more. What is older is of no use.
const PIECES: usize = 200;
/// Nobody can hear more than this after a hole; the thread also looks whether the device is there.
const LOOK: Duration = Duration::from_millis(200);
const SOMEBODY: u64 = NOBODY + 1;

/// It outlives the device, which may start again and again.
#[derive(Clone)]
pub struct Hall {
    /// Those of the device.
    channels: Range<usize>,
    rate: u32,
    wanted: Arc<AtomicU64>,
    tell: SyncSender<Vec<u8>>,
}

impl Hall {
    /// The packets go to `tell`; when nobody takes them there, they are gone.
    pub fn new(channels: Range<usize>, rate: u32, tell: SyncSender<Vec<u8>>) -> Hall {
        Hall {
            channels,
            rate,
            wanted: Arc::default(),
            tell,
        }
    }

    pub fn want(&self, wanted: bool) {
        let wish = if wanted { SOMEBODY } else { NOBODY };
        if self.wanted.swap(wish, Ordering::Relaxed) != wish {
            info!(wanted, "the sound of the hall for a page");
        }
    }

    /// Starts the thread that makes the packets. It ends when the feed is gone.
    pub fn feed(&self) -> std::io::Result<Feed> {
        let (feed, pieces) = feed(self.wanted.clone(), self.channels.clone(), PIECES);
        let hall = self.clone();
        let run = move || {
            // The motions go on without it.
            if let Err(e) = hall.run(&pieces) {
                error!(error = e, "no page can listen to the hall");
            }
        };
        std::thread::Builder::new().name("hall".into()).spawn(run)?;
        Ok(feed)
    }

    fn run(&self, pieces: &Pieces) -> Result<(), String> {
        let mut maker = None;
        loop {
            match pieces.next(LOOK) {
                Ok(piece) => {
                    // What is before a hole does not belong to what is after it.
                    let goes_on = maker.filter(|maker: &Maker| maker.next == piece.number);
                    let mut goes_on = match goes_on {
                        Some(maker) => maker,
                        None => Maker::new(self.rate, self.channels.len(), piece.number)?,
                    };
                    goes_on.take(&piece, |packet| {
                        let _ = self.tell.try_send(packet);
                    })?;
                    maker = Some(goes_on);
                    pieces.give_back(piece);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }
}

/// Makes packets out of sound without a hole.
struct Maker {
    /// The number of the sample that comes next.
    next: u64,
    /// How many channels a piece has.
    channels: usize,
    /// As many samples of a side are converted at once.
    block: usize,
    converter: Converter,
    encoder: Encoder,
    /// Left and right, as they come.
    coming: [Vec<f64>; SIDES],
    converted: Vec<f64>,
    /// Left and right in turn, at the rate of the packets.
    ready: Vec<f32>,
}

impl Maker {
    fn new(rate: u32, channels: usize, next: u64) -> Result<Maker, String> {
        // As long as a packet.
        let block = rate as usize * FRAME / RATE as usize;
        let converter = Converter::new(rate, RATE, SIDES, block, Fixed::Input);
        let converter = converter.map_err(|e| e.to_string())?;
        Ok(Maker {
            next,
            channels,
            block,
            converted: vec![0.0; converter.output_frames_max() * SIDES],
            converter,
            encoder: Encoder::new().map_err(|e| e.to_string())?,
            coming: Default::default(),
            ready: Vec::new(),
        })
    }

    fn take(&mut self, piece: &Piece, mut tell: impl FnMut(Vec<u8>)) -> Result<(), String> {
        let frames = piece.samples.chunks_exact(self.channels);
        self.next = piece.number + frames.len() as u64;
        for frame in frames {
            for (side, coming) in self.coming.iter_mut().enumerate() {
                // One channel alone is for both sides.
                let sample = frame[side.min(self.channels - 1)];
                coming.push(f64::from(sample) / FULL);
            }
        }
        while self.coming[0].len() >= self.block {
            self.convert().map_err(|e| e.to_string())?;
        }
        while self.ready.len() >= FRAME * SIDES {
            let rest = self.ready.split_off(FRAME * SIDES);
            let packet = self
                .encoder
                .encode(&std::mem::replace(&mut self.ready, rest));
            tell(packet.map_err(|e| e.to_string())?);
        }
        Ok(())
    }

    fn convert(&mut self) -> Result<(), ConvertError> {
        let block = self.block;
        let input: Vec<f64> = self
            .coming
            .iter_mut()
            .flat_map(|side| side.drain(..block))
            .collect();
        let room = self.converter.output_frames_max();
        let (_, made) = self
            .converter
            .process(&input, block, &mut self.converted, room)?;
        let sides = &self.converted;
        let in_turn = (0..made).flat_map(|i| [0, room].map(|side| sides[side + i] as f32));
        self.ready.extend(in_turn);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dlink::Block;
    use opus::{Channels, Decoder};
    use std::f64::consts::TAU;
    use std::sync::mpsc::{Receiver, sync_channel};

    /// The hall behind one channel that drives the motions, with its feed and its packets.
    fn hall(sides: usize, rate: u32) -> (Hall, Feed, Receiver<Vec<u8>>) {
        let (tell, packets) = sync_channel(100);
        let hall = Hall::new(1..1 + sides, rate, tell);
        let feed = hall.feed().unwrap();
        (hall, feed, packets)
    }

    /// Hands so many samples over, in blocks of 5 ms: loud on the first channel, a tone of 1 kHz on
    /// the second one, nothing on the others.
    fn play(feed: &mut Feed, sides: usize, rate: u32, samples: usize) {
        let block = rate as usize / 200;
        for first in (0..samples).step_by(block) {
            let tone =
                |i: usize| 0.5 * (TAU * 1_000.0 * (first + i) as f64 / f64::from(rate)).sin();
            let loud = std::iter::repeat_n(1.0, block);
            let rest = std::iter::repeat_n(0.0, block * (sides - 1));
            let input: Vec<f64> = loud.chain((0..block).map(tone)).chain(rest).collect();
            feed.take(0, &Block::new(block, &input, &mut []));
        }
    }

    /// The loudest sample of the last packet, left and right, and how many packets there are.
    fn heard(packets: Receiver<Vec<u8>>) -> ([f32; 2], usize) {
        let mut decoder = Decoder::new(RATE, Channels::Stereo).unwrap();
        let (mut sound, mut count) = (vec![0.0; FRAME * SIDES], 0);
        for packet in packets {
            let frames = decoder.decode_float(&packet, &mut sound, false);
            assert_eq!(frames.unwrap(), FRAME);
            count += 1;
        }
        let of = |side: usize| sound.iter().skip(side).step_by(SIDES);
        let peak = |side| of(side).fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        ([peak(0), peak(1)], count)
    }

    #[test]
    fn a_page_hears_the_hall_as_loud_as_it_is() {
        for (sides, rate) in [(2, 48_000), (2, 96_000), (3, 44_100), (1, 96_000)] {
            let (hall, mut feed, packets) = hall(sides, rate);
            hall.want(true);
            play(&mut feed, sides, rate, rate as usize);
            drop((hall, feed));
            let ([left, right], count) = heard(packets);
            assert!((left - 0.5).abs() < 0.05, "{sides} at {rate}: {left}");
            let expected = if sides == 1 { left } else { 0.0 };
            assert!(
                (right - expected).abs() < 0.02,
                "{sides} at {rate}: {right}"
            );
            // A filter keeps the last moment back.
            assert!((48..=50).contains(&count), "{sides} at {rate}: {count}");
        }
    }

    #[test]
    fn nothing_is_made_while_nobody_listens() {
        let (hall, mut feed, packets) = hall(2, 48_000);
        play(&mut feed, 2, 48_000, 48_000);
        hall.want(true);
        hall.want(false);
        play(&mut feed, 2, 48_000, 48_000);
        drop((hall, feed));
        assert_eq!(heard(packets).1, 0);
    }

    #[test]
    fn what_was_before_a_hole_is_not_joined_with_what_comes_after_it() {
        let (hall, mut feed, packets) = hall(2, 48_000);
        hall.want(true);
        play(&mut feed, 2, 48_000, FRAME / 2);
        hall.want(false);
        play(&mut feed, 2, 48_000, FRAME);
        hall.want(true);
        play(&mut feed, 2, 48_000, FRAME / 2);
        drop((hall, feed));
        assert_eq!(heard(packets).1, 0, "two halves, but not of one packet");
    }

    #[test]
    fn a_packet_goes_on_over_several_blocks() {
        let (hall, mut feed, packets) = hall(2, 48_000);
        hall.want(true);
        play(&mut feed, 2, 48_000, FRAME / 2);
        play(&mut feed, 2, 48_000, FRAME / 2);
        drop((hall, feed));
        assert_eq!(heard(packets).1, 1);
    }
}
