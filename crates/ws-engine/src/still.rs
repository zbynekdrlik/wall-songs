//! A picture as a file.

use std::io::Write;

/// A finished picture without padding: RGBA, 8 bits, sRGB, straight alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Still {
    /// The pixel in column `x` and row `y`, counted from the top left corner.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * self.width as usize + x as usize) * 4;
        [0, 1, 2, 3].map(|channel| self.rgba[at + channel])
    }

    /// The same picture on a wall that is black where nothing is drawn.
    pub fn on_black(mut self) -> Still {
        for pixel in self.rgba.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
        self
    }

    pub fn write_png(&self, to: impl Write) -> Result<(), png::EncodingError> {
        let mut encoder = png::Encoder::new(to, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder.write_header()?.write_image_data(&self.rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_black_a_colour_is_as_dark_as_it_is_transparent() {
        let still = |rgba: &[u8]| Still {
            width: 3,
            height: 1,
            rgba: rgba.to_vec(),
        };
        let drawn = still(&[255, 100, 3, 255, 255, 100, 3, 128, 255, 100, 3, 0]);
        let black = still(&[255, 100, 3, 255, 128, 50, 2, 255, 0, 0, 0, 255]);
        assert_eq!(drawn.on_black(), black);
    }
}
