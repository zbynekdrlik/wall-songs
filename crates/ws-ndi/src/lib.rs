//! Pictures out over NDI.
//!
//! [`Stream`] is the NDI source. [`Outbox`] is the thread that feeds it: the drawing thread hands
//! a picture over and goes on at once, however long the output takes.

mod outbox;
mod stream;

pub use outbox::{Outbox, Refused};
pub use stream::{Frame, NdiError, Stream};
