//! Pictures out over NDI.
//!
//! [`Stream`] is the NDI source. [`Outbox`] is the thread that feeds it: the drawing thread hands
//! a picture over and goes on at once, however long the output takes. [`Route`] is a source that
//! only points to another one, and [`Apart`] gives it a port of its own.

mod name;
mod outbox;
mod ports;
mod route;
mod stream;

pub use outbox::{Outbox, Refused};
pub use ports::Apart;
pub use route::Route;
pub use stream::{Frame, NdiError, Stream};
