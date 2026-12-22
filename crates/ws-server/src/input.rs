//! What comes from outside. Everything goes one way ([`crate::notes`]): to the drawing, to the
//! log and into the recording.

use std::sync::Arc;
use std::time::Instant;
use ws_midi::Note;
use ws_rig::presenter::{Presentation, Slide};

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A note of Ableton.
    Note(Note),
    /// Another slide is on in Presenter, or none. Its number is that of a song of the band.
    Slide(Slide),
    /// The presentation that is chosen in Presenter, before its first slide and again when more
    /// of it is known or something in it was changed.
    Live(Arc<Presentation>),
    /// The presentations of the songs to come: all of them, every time. They are kept ready.
    Ahead(Vec<Arc<Presentation>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arrived {
    pub at: Instant,
    pub input: Input,
}

/// Takes what arrived. It returns at once.
pub type Inlet = Arc<dyn Fn(Arrived) + Send + Sync>;
