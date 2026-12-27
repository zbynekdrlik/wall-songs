//! Finds when each word of a known text is sung in a recording.
//!
//! The words do not have to be recognised, only found. A network says for every fiftieth of a
//! second how much it sounds like each letter ([`Listener::hear`]), and of all the ways in which
//! the letters of the whole song can go through that, one after another, the likeliest is taken
//! ([`Heard::find`]). Nothing here knows of songs, beats or files of wall-songs.
//!
//! The network is `mrfakename/w2v-bert-2.0-music-lyrics-ctc` (MIT), which has learned to hear
//! lyrics in a full mix. Its files are not in this repository; `docs/words.md` says where they
//! come from.

mod lines;
mod network;
mod path;
mod sound;

pub use lines::{Line, Sung};
pub use sound::{RATE, to_rate};

use candle_core::Tensor;
use lines::Alphabet;
use network::Network;
use sound::Ear;
use std::path::{Path, PathBuf};

/// One step of the network is so many samples: fifty of them are a second.
const STEP: usize = 320;
/// The network has learned from pieces of up to thirty seconds. Of each one the middle counts,
/// and so much on both sides is only there to be heard with it.
const KEEP: usize = 26 * RATE as usize;
const SIDE: usize = 2 * RATE as usize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {problem}")]
    File { path: PathBuf, problem: String },
    #[error("the network: {0}")]
    Network(#[from] candle_core::Error),
}

/// The network, ready to hear.
pub struct Listener {
    network: Network,
    alphabet: Alphabet,
}

impl Listener {
    /// Reads `model.safetensors`, `config.json` and `vocab.json` of this folder.
    pub fn open(folder: &Path) -> Result<Listener, Error> {
        let alphabet = Alphabet::open(&folder.join("vocab.json"))?;
        let network = Network::open(folder)?;
        Ok(Listener { network, alphabet })
    }

    /// Listens to a whole recording, at [`RATE`]. Before each piece it asks `goes_on` with how
    /// much of it is done, from 0 to 1; `None` when that said no.
    pub fn hear(
        &self,
        sound: &[f32],
        mut goes_on: impl FnMut(f64) -> bool,
    ) -> Result<Option<Heard<'_>>, Error> {
        let mut ear = Ear::new();
        let mut parts = Vec::new();
        for start in (0..sound.len()).step_by(KEEP) {
            if !goes_on(start as f64 / sound.len() as f64) {
                return Ok(None);
            }
            let low = start.saturating_sub(SIDE);
            let high = sound.len().min(start + KEEP + SIDE);
            let features = ear.features(&sound[low..high]);
            let from = (start - low) / STEP;
            let steps = features.len() / sound::WIDE;
            let count = (KEEP / STEP).min(steps.saturating_sub(from));
            // At the end there can be less than one step.
            if count > 0 {
                let said = self.network.hear(features)?;
                parts.push(said.narrow(0, from, count)?);
            }
        }
        let said = match parts.is_empty() {
            true => Vec::new(),
            false => Tensor::cat(&parts, 0)?.flatten_all()?.to_vec1()?,
        };
        Ok(Some(Heard {
            alphabet: &self.alphabet,
            said,
            wide: self.network.letters(),
        }))
    }
}

/// How much every step of a recording sounds like each letter.
pub struct Heard<'a> {
    alphabet: &'a Alphabet,
    /// The logarithm of it, step after step.
    said: Vec<f32>,
    /// So many letters.
    wide: usize,
}

impl Heard<'_> {
    /// Finds these lines, which are sung one after another, each within its seconds. `None` when
    /// they do not fit in there.
    pub fn find(&self, lines: &[Line]) -> Option<Vec<Sung>> {
        self.alphabet.find(&self.said, self.wide, lines)
    }
}

fn problem(path: &Path) -> impl Fn(&dyn std::fmt::Display) -> Error + '_ {
    |problem| Error::File {
        path: path.into(),
        problem: problem.to_string(),
    }
}

#[cfg(test)]
mod tests;
