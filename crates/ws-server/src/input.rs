//! What comes from outside. Everything goes one way ([`crate::notes`]): to the drawing, to the
//! log and into the recording.

use crate::choices::Choose;
use std::sync::Arc;
use std::time::Instant;
use ws_api::Source;
use ws_midi::Note;
use ws_model::Track;
use ws_rig::ableset::Place;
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
    /// Where in a song AbleSet is; it goes on from there until the next one of these. `None` when
    /// nothing plays.
    Place(Option<Place>),
    /// AbleSet does not answer, so nobody knows whether a song plays and where in it.
    Away,
    /// The operator did something on the page `/live`.
    Tap(Tap),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tap {
    /// Starts this phrase of the song that is on.
    Phrase(Track, u16),
    /// Shows this slide of the song that is on. Presenter does not know about it.
    Slide(Slide),
    /// Where the song that is on has its text from, until the next song.
    Source(Source),
    /// No text, whatever comes, until this is taken back; then the next one is on.
    Hide(bool),
    /// An opaque black picture.
    Black(bool),
    /// The type of animation.
    Type(Choose),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arrived {
    pub at: Instant,
    pub input: Input,
}

/// Takes what arrived. It returns at once.
pub type Inlet = Arc<dyn Fn(Arrived) + Send + Sync>;
