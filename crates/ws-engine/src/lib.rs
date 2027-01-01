//! The engine. A picture is a pure function of content, style, time and sound:
//!
//! ```text
//! Content::prepare(song, theme, fonts)      once, when a song or a style changes
//! content.scene(stage, sound) -> Scene      pure, for every picture
//! loader.load(content) -> Letters           once for every song, on any thread
//! renderer.change(letters)                  when another song is on
//! renderer.draw(scene) / renderer.still     the same drawing for the stream and for a file
//! ```
//!
//! What is behind the texts is a picture of its own: [`Mixer`] lays loops over each other, and
//! what it draws itself by the sound of the band.

mod content;
mod fonts;
mod glow;
mod gpu;
mod letters;
mod mixer;
mod pipelines;
mod scene;
mod space;

pub use content::{Content, PrepareError};
pub use fonts::built_in_fonts;
pub use gpu::Renderer;
pub use gpu_card::{Drawn, GpuError, Picture, RING, Still};
pub use lettering::{Fonts, Offer};
pub use letters::{Letters, Loader};
pub use mixer::{Laid, Lit, Mixer, Sheet, Source};
pub use scene::{Glyph, SHUTTER, Scene, Spark};

/// The wall as the songs are written for it: positions and sizes are in these units, from the
/// middle of the picture, up is positive.
pub const CANVAS: [f32; 2] = [1920.0, 1080.0];
