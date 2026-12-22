//! What a picture is made of: a song with its phrases, the timeline of each phrase, and the
//! style. Everything here is a plain value or a pure function; drawing is in `ws-engine`.

pub mod score;
pub mod song;
pub mod sound;
pub mod style;
pub mod timeline;

pub use score::{Playing, Score, Stage};
pub use song::{Phrase, Song, SongError, Track};
pub use sound::{Band, Sound};
pub use style::{Colour, Style, StylePatch, Theme};
pub use timeline::{At, Drive, Ease, Key, Lane, Look, Moment, Part, Property};
