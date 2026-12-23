//! The engine. A picture is a pure function of content, style, time and sound:
//!
//! ```text
//! Content::prepare(song, theme, fonts)      once, when a song or a style changes
//! content.scene(stage, sound) -> Scene      pure, for every picture
//! loader.load(content) -> Letters           once for every song, on any thread
//! renderer.change(letters)                  when another song is on
//! renderer.draw(scene) / renderer.still     the same drawing for the stream and for a file
//! ```

mod atlas;
mod card;
mod content;
mod field;
mod fonts;
mod glow;
mod gpu;
mod layout;
mod letters;
mod pipelines;
mod scene;
mod space;
mod still;

pub use content::{Content, PrepareError};
pub use fonts::Fonts;
pub use gpu::{Drawn, GpuError, Picture, RING, Renderer};
pub use letters::{Letters, Loader};
pub use scene::{Glyph, SHUTTER, Scene, Spark};
pub use still::Still;

/// The wall as the songs are written for it: positions and sizes are in these units, from the
/// middle of the picture, up is positive.
pub const CANVAS: [f32; 2] = [1920.0, 1080.0];
