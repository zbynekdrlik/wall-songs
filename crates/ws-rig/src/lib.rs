//! Clients of the other programs that run the songs. They only listen and ask, never change
//! anything there, but for the colour scene and the tempo of the lights ([`lights`]) and for
//! whether Presenter writes into a Resolume ([`presenter::walls`]). They know nothing about
//! drawing: a program tells what is on, what that means for the wall is decided in `ws-server`.
//!
//! One module a program. Each has a function that runs until it is dropped, keeps the
//! connection open by itself and tells everything that is new through a callback.

pub mod ableset;
mod http;
pub mod lights;
pub mod link;
pub mod presenter;
