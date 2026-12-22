//! The service `wall-songs`. The engine thread draws and the output thread sends, both on their
//! own clock; the web server only reads what they write on the [`Board`]. So a page can come,
//! go or hang and the picture does not notice. Songs are read, prepared and opened on a thread
//! of their own ([`stand`]), and the notes of Ableton come on another one ([`notes`]).

pub mod bench;
pub mod board;
pub mod command;
pub mod config;
pub mod cues;
pub mod decks;
pub mod engine;
pub mod event;
pub mod library;
pub mod logs;
pub mod mcp;
pub mod notes;
pub mod pace;
pub mod recording;
pub mod show;
pub mod stand;
pub mod texts;
pub mod times;
pub mod web;

pub use board::Board;
pub use config::Config;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
