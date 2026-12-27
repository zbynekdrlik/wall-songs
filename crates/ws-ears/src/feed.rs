//! The way of the sound from the thread of the Dante device to another one. That of the device must
//! not wait and makes nothing in the memory, so it only copies the samples into a [`Piece`] that is
//! there already and hands it over.

use dlink::Block;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

/// The wish of nobody.
pub const NOBODY: u64 = 0;
/// The largest sample of 24 bits.
pub const FULL: f64 = 8_388_607.0;

/// A block of sound.
#[derive(Default)]
pub struct Piece {
    /// The number of its first sample since the device was started.
    pub number: u64,
    /// When that sample was played, by [`clock`](ws_wire::clock).
    pub at: i64,
    /// All channels in turn, 24 bits.
    pub samples: Vec<i32>,
}

/// The end of the thread of the device.
pub struct Feed {
    wanted: Arc<AtomicU64>,
    empty: Receiver<Piece>,
    full: SyncSender<Piece>,
    channels: Range<usize>,
    number: u64,
}

/// The other end.
pub struct Pieces {
    full: Receiver<Piece>,
    empty: SyncSender<Piece>,
}

/// These channels of the device go over while `wanted` is not [`NOBODY`]. As many as `count` pieces
/// may wait.
pub fn feed(wanted: Arc<AtomicU64>, channels: Range<usize>, count: usize) -> (Feed, Pieces) {
    let (give, empty) = sync_channel(count);
    let (full, pieces) = sync_channel(count);
    for _ in 0..count {
        // There is a place for every one.
        let _ = give.try_send(Piece::default());
    }
    let feed = Feed {
        wanted,
        empty,
        full,
        channels,
        number: 0,
    };
    let pieces = Pieces {
        full: pieces,
        empty: give,
    };
    (feed, pieces)
}

impl Feed {
    /// So many samples are missing before the next block: the other thread sees a hole there.
    pub fn skip(&mut self, samples: u64) {
        self.number += samples;
    }

    /// Takes a block whose first sample was played at `at`.
    pub fn take(&mut self, at: i64, block: &Block<'_>) {
        let number = self.number;
        self.number += block.frames() as u64;
        if self.wanted.load(Ordering::Relaxed) == NOBODY {
            return;
        }
        // Without an empty one the other thread is far behind; it sees the hole by the numbers.
        let Ok(mut piece) = self.empty.try_recv() else {
            return;
        };
        (piece.number, piece.at) = (number, at);
        piece.samples.clear();
        for i in 0..block.frames() {
            let sample = |channel| (block.input(channel)[i].clamp(-1.0, 1.0) * FULL).round() as i32;
            piece.samples.extend(self.channels.clone().map(sample));
        }
        // There is a place for every piece.
        let _ = self.full.try_send(piece);
    }
}

impl Pieces {
    /// The next one. `Disconnected` when the device is gone.
    pub fn next(&self, within: Duration) -> Result<Piece, RecvTimeoutError> {
        self.full.recv_timeout(within)
    }

    /// Everyone has to come back.
    pub fn give_back(&self, piece: Piece) {
        let _ = self.empty.try_send(piece);
    }
}
