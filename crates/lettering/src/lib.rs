//! Letters for a program that draws them itself: on a graphics card, or point by point.
//!
//! ```text
//! let fonts = Fonts::new(file)?;                 the font that is always there, then add(..)
//! let face = fonts.find("Anton", 400.0);         a family at one weight
//! let lines = shape(&face, &lines);              the glyphs of every word
//! let atlas = Atlas::new(&[face], glyphs)?;      their distance fields in one texture
//! let laid = lay(&lines, &face, 0, &atlas, &area, &Setting::default());
//! ```
//!
//! [`Laid`] says where every word, letter and glyph stands, and each glyph where its field is in
//! the atlas. A field serves every size, a soft edge, an outline and a glow.

mod atlas;
mod breaks;
mod field;
mod fonts;
mod layout;

pub use atlas::{Atlas, AtlasFull, GlyphKey, Spot};
pub use field::{EM, Field, MARGIN, REACH, field};
pub use fonts::{Face, Fonts, Offer, Shaped};
pub use layout::{
    Across, Area, Ends, Laid, LaidGlyph, Letter, Setting, ShapedWord, Upright, Word, lay, shape,
};
