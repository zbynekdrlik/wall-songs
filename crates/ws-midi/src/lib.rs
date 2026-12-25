//! Notes with the moment they arrived, from a MIDI port or from a list. What a note means is not
//! known here. Nothing is ever sent.

mod class;
mod note;
mod player;
mod port;
mod system;
mod worker;

pub use note::{Heard, Note, Sink};
pub use player::{Played, play};
pub use port::{Inputs, Port, listen};
pub use system::System;
pub use worker::Worker;
