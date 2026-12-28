//! What the band sounds like, as the values a motion can follow: samples in, a [`ws_model::Sound`]
//! 375 times a second out. The same code hears the network and a file, and it has no clock of its
//! own: the values depend on the samples and on nothing else.
//!
//! Why filters and not a Fourier transform: a transform looks at a stretch of the sound, and a
//! stretch long enough to tell deep tones apart (43 ms) is half full of a new hit only after half
//! of its length. A filter answers from the first sample of the hit on.

mod alike;
mod drums;
mod ear;
mod even;
mod excerpt;
mod filter;
mod pieces;
mod recorded;
mod whole;

pub use alike::{ALIKE, alike};
pub use ear::{Ear, later};
pub use excerpt::Excerpt;
pub use pieces::{Cut, loudness, power, seconds};
pub use recorded::Recorded;
pub use whole::Whole;
