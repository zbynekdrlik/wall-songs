//! Pictures out over NDI.
//!
//! [`Stream`] is the NDI source. [`Outbox`] is the thread that feeds it: the drawing thread hands
//! a picture over and goes on at once, however long the output takes. [`Route`] is a source that
//! only points to another one, and [`Sight`] says which sources there are on this computer and
//! whether their pictures come.

mod beat;
mod name;
mod notes;
mod outbox;
mod ports;
mod pulse;
mod route;
mod sight;
mod stream;

pub use name::in_the_network;
pub use outbox::{Outbox, Refused};
pub use route::Route;
pub use sight::{Seen, Sight};
pub use stream::{Frame, NdiError, Stream};
