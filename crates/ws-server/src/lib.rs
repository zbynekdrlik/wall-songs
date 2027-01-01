//! The service `wall-songs`. The engine thread draws and the output thread sends, both on their
//! own clock; the web server only reads what they write on the [`Board`]. So a page can come,
//! go or hang and the picture does not notice. Songs are read, prepared and opened on a thread
//! of their own ([`stand`]). What comes from outside ([`input`]) goes through one queue
//! ([`notes`]), and [`cues`] decides what is on because of it. All of this is one [`work`], which
//! the [`switch`] can stop and start while the page stays.

pub mod backcloth;
pub mod behind;
pub mod bench;
pub mod board;
pub mod change;
pub mod choices;
pub mod clip;
pub mod command;
pub mod config;
pub mod contract;
pub mod cues;
pub mod decks;
pub mod ears;
pub mod engine;
pub mod event;
pub mod files;
pub mod films;
pub mod first;
pub mod gallery;
pub mod glimpse;
pub mod guard;
pub mod hall;
pub mod hearing;
pub mod input;
pub mod library;
pub mod lights;
pub mod link;
pub mod live;
pub mod map;
pub mod mcp;
pub mod notes;
pub mod output;
pub mod own;
pub mod pace;
pub mod prepare;
pub mod presenter;
pub mod rate;
pub mod recording;
pub mod report;
pub mod resume;
pub mod run;
pub mod secrets;
pub mod settings;
pub mod show;
pub mod spout;
pub mod stand;
pub mod sung;
pub mod switch;
pub mod takes;
pub mod tempo;
#[cfg(test)]
mod testing;
pub mod texts;
pub mod times;
pub mod wall;
pub mod web;
pub mod words;
pub mod work;

pub use board::Board;
pub use config::Config;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
