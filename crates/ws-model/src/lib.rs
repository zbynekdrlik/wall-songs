//! What a picture is made of: a song with its phrases, the motion of each phrase, and the style.
//! Everything here is a plain value or a pure function; drawing is in `ws-engine`.

pub mod background;
pub mod course;
pub mod ease;
pub mod lane;
pub mod live;
pub mod look;
pub mod motion;
pub mod moves;
pub mod random;
pub mod score;
pub mod song;
pub mod sound;
pub mod style;

pub use background::{Background, Calm, Light, Over, What};
pub use course::{Course, Step, begun};
pub use live::{Colours, Drawing, Flow};
pub use look::{Glitch, Look, Paint, Place};
pub use motion::Feel;
pub use moves::{Block, Blocks, Frame, Kind, Moment, Moves};
pub use score::{Playing, Score, Stage};
pub use song::{LedBy, Part, Phrase, SecondPlace, Song, SongError, Track};
pub use sound::{Band, Drum, Hit, Hits, Sound};
pub use style::{Area, Colour, Property, Style, StylePatch, Theme, ThemeError, Type, Wall};
