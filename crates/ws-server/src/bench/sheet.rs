//! What goes from a drawing to a person: the part of the picture that is wanted, all pictures on
//! one sheet, and the sheet as a file.

use super::{QUALITY, RATE, WIDTH};
use crate::config::Config;
use jpeg_encoder::ColorType;
use ws_engine::Still;
use ws_model::Wall;

/// The strip of a low wall is drawn as wide as this at most, in points.
const WIDEST: f64 = 960.0;
/// The widths go by this, so that two walls of nearly the same shape need one open card.
const STEP: f64 = 32.0;

/// All pictures of a phrase on one sheet, in reading order without gaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Film {
    pub jpeg: Vec<u8>,
    pub count: u32,
    /// How many stand next to each other; the last line may have fewer.
    pub columns: u32,
    /// Width and height of one picture.
    pub size: [u32; 2],
    /// How many are shown in a second.
    pub rate: u32,
}

impl Film {
    pub(super) fn of(sheet: &Sheet, count: usize) -> Result<Film, String> {
        Ok(Film {
            jpeg: jpeg(&sheet.still)?,
            count: count as u32,
            columns: sheet.columns as u32,
            size: sheet.size.map(|side| side as u32),
            rate: RATE,
        })
    }
}

/// The part of the picture that a wall shows: how large the whole picture is drawn, and what is
/// sent of it. It has about as many points as the whole picture of a row has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cut {
    pub drawn: [u32; 2],
    from: [u32; 2],
    pub size: [u32; 2],
}

impl Cut {
    pub fn of(config: &Config, wall: Wall) -> Cut {
        let shown = wall.shown();
        let whole = Wall::default().shown();
        let parts = [
            [shown.left / whole.right, shown.right / whole.right],
            [shown.top / whole.bottom, shown.bottom / whole.bottom],
        ];
        let parts = parts.map(|ends| ends.map(f64::from));
        let [wide, high] = parts.map(|[from, to]| to - from);
        let width = f64::from(WIDTH[1]) / (wide * high).sqrt();
        let width = (width.min(WIDEST / wide) / STEP).ceil() * STEP;
        let drawn = [width as u32, height(config, width as u32)];
        let mut cut = Cut {
            drawn,
            from: [0; 2],
            size: [0; 2],
        };
        for side in 0..2 {
            let [from, to] = parts[side].map(|part| (part * f64::from(drawn[side])).round() as u32);
            cut.from[side] = from;
            cut.size[side] = (to - from).max(1);
        }
        cut
    }

    /// All of a picture of this size.
    pub fn whole(size: [u32; 2]) -> Cut {
        Cut {
            drawn: size,
            from: [0; 2],
            size,
        }
    }

    /// That part of a picture.
    pub fn take(&self, still: Still) -> Still {
        if self.size == self.drawn {
            return still;
        }
        still.part(self.from, self.size)
    }
}

/// The height that belongs to a width in the shape of the wall. A graphics card has its limits,
/// and only a wall nobody has would reach them.
pub(super) fn height(config: &Config, width: u32) -> u32 {
    let height = f64::from(width) * f64::from(config.height) / f64::from(config.width);
    (height.round() as u32).clamp(16, 4096)
}

/// Pictures of one size in reading order on one large one.
pub(super) struct Sheet {
    pub(super) still: Still,
    /// How many stand next to each other.
    columns: usize,
    size: [usize; 2],
    gap: usize,
}

impl Sheet {
    pub(super) fn new(count: usize, columns: usize, size: [u32; 2], gap: usize) -> Sheet {
        let columns = columns.min(count);
        let rows = count.div_ceil(columns.max(1));
        let size = size.map(|size| size as usize);
        let all = |count: usize, one: usize| count * one + count.saturating_sub(1) * gap;
        let [width, height] = [all(columns, size[0]), all(rows, size[1])];
        let still = Still {
            width: width as u32,
            height: height as u32,
            rgba: [96, 96, 96, 255].repeat(width * height),
        };
        Sheet {
            still,
            columns,
            size,
            gap,
        }
    }

    /// All pictures of a film without gaps, so many next to each other that the sheet is about as
    /// wide as high: a browser has its limits for both.
    pub(super) fn of_film(count: usize, size: [u32; 2]) -> Sheet {
        let [width, height] = size.map(f64::from);
        let columns = (count as f64 * height / width).sqrt().ceil();
        Sheet::new(count, columns as usize, size, 0)
    }

    pub(super) fn put(&mut self, place: usize, picture: &Still) {
        let [width, height] = self.size.map(|size| size + self.gap);
        let (left, top) = (place % self.columns * width, place / self.columns * height);
        let line = self.still.width as usize;
        for (y, row) in picture.rgba.chunks_exact(self.size[0] * 4).enumerate() {
            let at = ((top + y) * line + left) * 4;
            self.still.rgba[at..at + row.len()].copy_from_slice(row);
        }
    }
}

pub(super) fn png(picture: &Still) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    let written = picture.write_png(&mut png);
    written.map_err(|e| e.to_string())?;
    Ok(png)
}

pub(super) fn jpeg(picture: &Still) -> Result<Vec<u8>, String> {
    let too_large = |_| format!("{} x {} is too large", picture.width, picture.height);
    let width = u16::try_from(picture.width).map_err(too_large)?;
    let height = u16::try_from(picture.height).map_err(too_large)?;
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, QUALITY)
        .encode(&picture.rgba, width, height, ColorType::Rgba)
        .map_err(|e| e.to_string())?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_is_what_the_wall_shows_and_about_as_many_points_for_every_wall() {
        let config = Config::default();
        let cut = |width, height| {
            let Cut { drawn, from, size } = Cut::of(&config, Wall { width, height });
            (drawn, from, size)
        };
        assert_eq!(cut(1920, 1080), ([480, 270], [0, 0], [480, 270]));
        assert_eq!(cut(2560, 380), ([960, 540], [0, 199], [960, 142]));
        assert_eq!(cut(1080, 1920), ([864, 486], [295, 0], [274, 486]));
        // A very low one is not drawn wider than that.
        assert_eq!(cut(4000, 200), ([960, 540], [0, 246], [960, 48]));
        // And a wall whose own picture has another shape.
        let config = Config {
            width: 1000,
            height: 250,
            ..config
        };
        let low = Cut::of(
            &config,
            Wall {
                width: 2560,
                height: 380,
            },
        );
        assert_eq!((low.drawn, low.size), ([960, 240], [960, 64]));
    }

    #[test]
    fn a_sheet_of_a_film_is_about_as_wide_as_high() {
        let columns = |count, size| Sheet::of_film(count, size).columns;
        assert_eq!(columns(250, [480, 270]), 12);
        assert_eq!(columns(250, [960, 142]), 7);
        assert_eq!(columns(1, [960, 142]), 1);
        assert_eq!(columns(3, [274, 486]), 3);
    }
}
