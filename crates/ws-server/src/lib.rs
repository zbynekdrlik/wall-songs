//! The service `wall-songs`. The engine thread draws and the output thread sends, both on their
//! own clock; the web server only reads what they write on the [`Board`]. So a page can come,
//! go or hang and the picture does not notice. Songs are read, prepared and opened on a thread
//! of their own ([`stand`]). What comes from outside ([`input`]) goes through one queue
//! ([`notes`]), and [`cues`] decides what is on because of it.

pub mod bench;
pub mod board;
pub mod change;
pub mod choices;
pub mod clip;
pub mod command;
pub mod config;
pub mod cues;
pub mod decks;
pub mod ears;
pub mod engine;
pub mod event;
pub mod files;
pub mod hearing;
pub mod input;
pub mod library;
pub mod link;
pub mod live;
pub mod mcp;
pub mod notes;
pub mod pace;
pub mod prepare;
pub mod presenter;
pub mod rate;
pub mod recording;
pub mod report;
pub mod resume;
pub mod run;
pub mod show;
pub mod stand;
pub mod tempo;
#[cfg(test)]
mod testing;
pub mod texts;
pub mod times;
pub mod web;

pub use board::Board;
pub use config::Config;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
