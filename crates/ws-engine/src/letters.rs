//! The letters of a song on the graphics card, and how they get there while another song is
//! drawn.
//!
//! The queue of the card is shared with the drawing thread, so two things would be felt there:
//! `Queue::write_texture` holds a lock every picture needs for as long as it copies the letters
//! in memory, and one large copy on the card makes the next picture wait for all of it. Here the
//! letters are written into a buffer of their own, without any lock, and the card copies them in
//! small bands. The next band is handed over only when the last one is done, so on a card of its
//! own hardware a picture never waits for more than one.

use crate::content::Content;
use crate::scene::{Glyph, SPARKS, Spark};
use gpu_card::{Card, GpuError, PATIENCE};
use lettering::Atlas;
use wgpu::util::DeviceExt;

/// Rows of the texture in one band: a megabyte, a tenth of a millisecond for the card.
const BAND: u32 = 128;

/// The letters of one song on the graphics card, ready to be drawn. A clone is the same letters;
/// they leave the card with the last one.
#[derive(Clone)]
pub struct Letters {
    /// Where a picture's glyphs are written to, with the shadows first, and its sparks.
    pub(crate) glyphs: wgpu::Buffer,
    pub(crate) sparks: wgpu::Buffer,
    /// The glyphs and the texture with the letters, as the shader reads them.
    pub(crate) group: wgpu::BindGroup,
    _card: Card,
}

/// Puts letters on the graphics card of a [`Renderer`](crate::Renderer). It can be sent to
/// another thread and used there while the renderer draws.
#[derive(Clone)]
pub struct Loader {
    pub(crate) layout: wgpu::BindGroupLayout,
    pub(crate) sampler: wgpu::Sampler,
    pub(crate) card: Card,
}

impl Loader {
    /// Loads the letters of a song and waits until they are on the card. An error is only about
    /// this song: the renderer goes on.
    pub fn load(&self, content: &Content) -> Result<Letters, GpuError> {
        self.apart(|| self.put(content))
    }

    /// Keeps what goes wrong on this thread away from the renderer, which would stop.
    fn apart<T>(&self, work: impl FnOnce() -> Result<T, GpuError>) -> Result<T, GpuError> {
        let scopes = [
            wgpu::ErrorFilter::OutOfMemory,
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::Internal,
        ]
        .map(|filter| self.card.device.push_error_scope(filter));
        let done = work();
        let errors: Vec<String> = scopes
            .into_iter()
            .rev()
            .filter_map(|scope| pollster::block_on(scope.pop()))
            .map(|error| error.to_string())
            .collect();
        match errors.first() {
            Some(error) => Err(GpuError::Failed(error.clone())),
            None => done,
        }
    }

    fn put(&self, content: &Content) -> Result<Letters, GpuError> {
        // Never empty, also for a song without a text.
        let most = content.most_glyphs().max(1);
        let buffer = |label, bytes: usize, usage| {
            self.card.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let glyphs = buffer(
            "glyphs",
            2 * most * size_of::<Glyph>(),
            wgpu::BufferUsages::STORAGE,
        );
        let sparks = buffer(
            "sparks",
            most * SPARKS * size_of::<Spark>(),
            wgpu::BufferUsages::VERTEX,
        );
        let field = self.field(content.atlas())?;
        let group = self
            .card
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("letters"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&field),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: glyphs.as_entire_binding(),
                    },
                ],
            });
        Ok(Letters {
            glyphs,
            sparks,
            group,
            _card: self.card.clone(),
        })
    }

    /// The distance fields as a texture.
    fn field(&self, atlas: &Atlas) -> Result<wgpu::TextureView, GpuError> {
        let (width, height) = (atlas.width as u32, atlas.height as u32);
        let texture = self.card.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("field"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let field: &[u8] = bytemuck::cast_slice(&atlas.distance);
        // `MAP_WRITE` is what makes it a buffer that is written to directly.
        let source = self
            .card
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("field on its way"),
                contents: field,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            });
        let row = (field.len() / atlas.height) as u32;
        for top in (0..height).step_by(BAND as usize) {
            let mut encoder = self.card.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &source,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: u64::from(top) * u64::from(row),
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: top, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width,
                    height: BAND.min(height - top),
                    depth_or_array_layers: 1,
                },
            );
            let submission = self.card.submit(encoder);
            // Without a submission it was refused; the scope or the renderer knows why.
            if submission.is_none() {
                return Err(GpuError::Failed("it refused the letters".into()));
            }
            self.card
                .device
                .poll(wgpu::PollType::Wait {
                    submission_index: submission,
                    timeout: Some(PATIENCE),
                })
                .map_err(|e| GpuError::Failed(e.to_string()))?;
        }
        Ok(texture.create_view(&Default::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Renderer, built_in_fonts};
    use ws_model::{Playing, Song, Sound, Theme};

    #[test]
    fn letters_that_do_not_fit_are_an_error_and_the_renderer_goes_on() {
        let song = "number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"A\"";
        let theme = include_str!("../../../assets/sample/theme.toml");
        let content = Content::prepare(
            Song::from_toml(song).unwrap(),
            &Theme::from_toml(theme).unwrap(),
            &built_in_fonts(),
        );
        let content = content.unwrap();
        let mut renderer = Renderer::new(&content, 320, 180).unwrap();
        let scene = content.scene(&[Some(Playing::new(0, 1.0)), None], &Sound::SILENCE);
        let before = renderer.still(&scene).unwrap();

        // Higher than any graphics card promises to take.
        let height = 40_000;
        let mut atlas = Atlas::new(&[], Vec::new()).unwrap();
        (atlas.width, atlas.height) = (256, height);
        atlas.distance.resize(256 * height, atlas.distance[0]);
        let loader = renderer.loader();
        let error = loader.apart(|| loader.field(&atlas)).err().unwrap();
        assert!(error.to_string().contains(&height.to_string()), "{error}");

        assert!(renderer.still(&scene).unwrap() == before);
        renderer.change(loader.load(&content).unwrap());
        assert!(renderer.still(&scene).unwrap() == before);
    }
}
