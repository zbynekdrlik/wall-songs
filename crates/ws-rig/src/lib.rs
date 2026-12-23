//! Clients of the other programs that run the songs. They only listen and ask, never change
//! anything there, and they know nothing about drawing: a program tells what is on, what that
//! means for the wall is decided in `ws-server`.
//!
//! One module a program. Each has a function that runs until it is dropped, keeps the
//! connection open by itself and tells everything that is new through a callback.

pub mod ableset;
mod http;
pub mod link;
pub mod presenter;
