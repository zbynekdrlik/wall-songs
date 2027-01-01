//! The sources that the switch of the wall turns and watches. The pictures themselves go out with
//! `ndi-stream`.
//!
//! [`Route`] is a source that only points to another one, and [`Sight`] says which sources there
//! are on this computer and whether their pictures come.

mod beat;
mod error;
mod pulse;
mod route;
mod sight;

pub use error::NdiError;
pub use route::Route;
pub use sight::{Seen, Sight};
