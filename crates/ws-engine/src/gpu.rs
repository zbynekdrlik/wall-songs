//! Drawing a scene on the graphics card and getting the picture back.
//!
//! The drawing thread submits the work and goes on: [`Renderer::draw`] returns a [`Drawn`], and
//! whoever wants the pixels waits for them with [`Drawn::wait`], on any thread. The pictures on
//! the way share a ring of [`RING`] buffers; a buffer comes back when its picture is dropped.
//!
//! One renderer serves every song: a [`Loader`] puts their letters on the card, and
//! [`Renderer::change`] says which of them are drawn.

use crate::content::Content;
use crate::glow::{self, Glow, begin, begin_on_black};
use crate::letters::{Letters, Loader};
use crate::pipelines::{LIGHT, OUT, Pipelines};
use crate::scene::Scene;
use crate::still::Still;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Pictures that can be on their way from the graphics card at once.
pub const RING: usize = 4;

/// A picture takes a few milliseconds. A card that needs this long has hung or was reset.
pub(crate) const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GpuError {
    #[error("no usable graphics card: {0}")]
    NoCard(String),
    #[error("the graphics card failed: {0}")]
    Failed(String),
    #[error("the picture did not come back from the graphics card: {0}")]
    NoPicture(String),
}

/// The first failure the graphics card reported outside of a call.
#[derive(Clone, Default)]
struct Trouble(Arc<Mutex<Option<String>>>);

impl Trouble {
    fn set(&self, what: String) {
        let mut trouble = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        trouble.get_or_insert(what);
    }

    fn check(&self) -> Result<(), GpuError> {
        let trouble = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match &*trouble {
            Some(what) => Err(GpuError::Failed(what.clone())),
            None => Ok(()),
        }
    }
}

pub struct Renderer {
    adapter: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    trouble: Trouble,
    width: u32,
    height: u32,
    pipelines: Pipelines,
    loader: Loader,
    /// Of the song that is drawn.
    letters: Letters,
    glow: Glow,
    light: wgpu::TextureView,
    light_group: wgpu::BindGroup,
    out: wgpu::Texture,
    out_view: wgpu::TextureView,
    /// Buffers that carry no picture now, and the way back for the others.
    free: Receiver<wgpu::Buffer>,
    back: Sender<wgpu::Buffer>,
}

/// A build with debug assertions asks for the debugging of Vulkan, and wgpu then gives names to
/// things on the card. The loader 1.4.341 looks for the card of each name without a lock: when
/// another thread opens a card at that moment, the program ends with a memory fault. Without it
/// the tests have the same card as the wall.
fn asked() -> wgpu::InstanceDescriptor {
    let mut asked = wgpu::InstanceDescriptor::new_without_display_handle();
    // As in a release build.
    asked.flags = wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL;
    asked
}

impl Renderer {
    /// Opens the graphics card and loads the letters of `content`.
    pub fn new(content: &Content, width: u32, height: u32) -> Result<Renderer, GpuError> {
        pollster::block_on(Renderer::open(content, width, height))
    }

    async fn open(content: &Content, width: u32, height: u32) -> Result<Renderer, GpuError> {
        // For a diagnosis: WGPU_DEBUG, WGPU_VALIDATION, WGPU_BACKEND and the like.
        let instance = wgpu::Instance::new(asked().with_env());
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        };
        let adapter = instance
            .request_adapter(&options)
            .await
            .map_err(|e| GpuError::NoCard(e.to_string()))?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| GpuError::NoCard(format!("{}: {e}", info.name)))?;
        let trouble = Trouble::default();
        let errors = trouble.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| errors.set(e.to_string())));
        let lost = trouble.clone();
        device.set_device_lost_callback(move |reason, text| {
            lost.set(format!("it was lost ({reason:?}) {text}"));
        });

        let target = |label, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let light = target("light", LIGHT, wgpu::TextureUsages::TEXTURE_BINDING)
            .create_view(&Default::default());
        let out = target("out", OUT, wgpu::TextureUsages::COPY_SRC);
        let out_view = out.create_view(&Default::default());

        let half = glow::half(width, height);
        let pipelines = Pipelines::new(&device, [width, height], half);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let glow = Glow::new(&device, &pipelines, &sampler, half);
        let loader = Loader {
            device: device.clone(),
            queue: queue.clone(),
            layout: pipelines.glyphs.clone(),
            sampler,
        };
        let letters = loader.load(content)?;
        let light_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("light"),
            layout: &pipelines.out.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&light),
            }],
        });
        let (back, free) = channel();
        for _ in 0..RING {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("picture on its way back"),
                size: u64::from(stride(width)) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            back.send(buffer).expect("the ring was just made");
        }
        let renderer = Renderer {
            adapter: format!("{} ({:?})", info.name, info.backend),
            pipelines,
            loader,
            letters,
            glow,
            device,
            queue,
            trouble,
            width,
            height,
            light,
            light_group,
            out,
            out_view,
            free,
            back,
        };
        renderer.trouble.check()?;
        Ok(renderer)
    }

    /// The graphics card and the interface it is driven through.
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// What puts the letters of other songs on this graphics card, on any thread.
    pub fn loader(&self) -> Loader {
        self.loader.clone()
    }

    /// From the next picture on the scenes are those of another song. This costs nothing: its
    /// letters are on the card already. Returns the letters of the song before, for whoever wants
    /// to come back to it or to let go of it on another thread.
    pub fn change(&mut self, letters: Letters) -> Letters {
        std::mem::replace(&mut self.letters, letters)
    }

    /// Starts drawing a scene of the song whose letters are in use, and returns at once.
    /// `None` when every buffer of the ring still carries an earlier picture: then nothing is
    /// drawn.
    pub fn draw(&mut self, scene: &Scene) -> Result<Option<Drawn>, GpuError> {
        self.trouble.check()?;
        let Ok(buffer) = self.free.try_recv() else {
            return Ok(None);
        };
        let slot = Slot {
            buffer,
            back: self.back.clone(),
        };
        let shadows = scene.shadows.len() as u32;
        let glyphs = shadows + scene.glyphs.len() as u32;
        let letters_from = size_of_val(&scene.shadows[..]) as u64;
        for (buffer, from, bytes) in [
            (
                &self.letters.glyphs,
                0,
                bytemuck::cast_slice(&scene.shadows),
            ),
            (
                &self.letters.glyphs,
                letters_from,
                bytemuck::cast_slice(&scene.glyphs),
            ),
            (&self.letters.sparks, 0, bytemuck::cast_slice(&scene.sparks)),
        ] {
            self.queue.write_buffer(buffer, from, bytes);
        }

        let pipelines = &self.pipelines;
        let draw = |pass: &mut wgpu::RenderPass, pipeline, glyphs| {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.letters.group, &[]);
            pass.draw(0..4, glyphs);
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let glows = scene.glows();
        if glows {
            self.glow.spread(&mut encoder, pipelines, |pass| {
                draw(pass, &pipelines.light, shadows..glyphs);
            });
        }
        {
            let start = if scene.black { begin_on_black } else { begin };
            let mut pass = start(&mut encoder, &self.light);
            draw(&mut pass, &pipelines.letters, 0..shadows);
            if glows {
                self.glow.lay(&mut pass, pipelines);
            }
            draw(&mut pass, &pipelines.letters, shadows..glyphs);
            pass.set_pipeline(&pipelines.sparks);
            pass.set_vertex_buffer(0, self.letters.sparks.slice(..));
            pass.draw(0..4, 0..scene.sparks.len() as u32);
        }
        {
            let mut pass = begin(&mut encoder, &self.out_view);
            pass.set_pipeline(&pipelines.out);
            pass.set_bind_group(0, &self.light_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            self.out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride(self.width)),
                    rows_per_image: None,
                },
            },
            self.out.size(),
        );
        let Some(submission) = self.queue.submit([encoder.finish()]) else {
            self.trouble.check()?;
            return Err(GpuError::Failed("it refused the work".into()));
        };
        let (mapped, ready) = channel();
        slot.buffer
            .map_async(wgpu::MapMode::Read, .., move |result| {
                // Nobody listens any more when the picture was given up.
                let _ = mapped.send(result);
            });
        Ok(Some(Drawn {
            slot,
            submission,
            ready,
            device: self.device.clone(),
            width: self.width,
            height: self.height,
        }))
    }

    /// The picture of a scene for a file: the same drawing, but this waits for it.
    pub fn still(&mut self, scene: &Scene) -> Result<Still, GpuError> {
        let drawn = self
            .draw(scene)?
            .ok_or_else(|| GpuError::NoPicture("every buffer is in use".into()))?;
        let picture = drawn.wait()?;
        let row = self.width as usize * 4;
        Ok(Still {
            width: self.width,
            height: self.height,
            rgba: picture
                .rgba()
                .chunks_exact(picture.stride())
                .flat_map(|line| &line[..row])
                .copied()
                .collect(),
        })
    }
}

/// A buffer that finds its way back to the ring.
struct Slot {
    buffer: wgpu::Buffer,
    back: Sender<wgpu::Buffer>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.buffer.unmap();
        // The renderer may be gone already; then the buffer goes with it.
        let _ = self.back.send(self.buffer.clone());
    }
}

/// A picture the graphics card works on.
pub struct Drawn {
    slot: Slot,
    submission: wgpu::SubmissionIndex,
    ready: Receiver<Result<(), wgpu::BufferAsyncError>>,
    device: wgpu::Device,
    width: u32,
    height: u32,
}

impl Drawn {
    /// Waits until the picture is finished. Drawing goes on meanwhile on its own thread.
    pub fn wait(self) -> Result<Picture, GpuError> {
        let lost = |what: String| GpuError::NoPicture(what);
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(self.submission.clone()),
                timeout: Some(PATIENCE),
            })
            .map_err(|e| lost(e.to_string()))?;
        // Another thread may have collected the news of the finished picture; then it is only
        // about to be told here.
        self.ready
            .recv_timeout(PATIENCE)
            .map_err(|e| lost(e.to_string()))?
            .map_err(|e| lost(e.to_string()))?;
        let view = self
            .slot
            .buffer
            .get_mapped_range(..)
            .map_err(|e| lost(e.to_string()))?;
        Ok(Picture {
            view,
            width: self.width,
            height: self.height,
            _slot: self.slot,
        })
    }
}

/// A finished picture in the memory it came back in: RGBA, 8 bits, sRGB, the colour not
/// multiplied by the alpha.
pub struct Picture {
    // Dropped before the slot, which gives the buffer back.
    view: wgpu::BufferView,
    pub width: u32,
    pub height: u32,
    _slot: Slot,
}

impl Picture {
    pub fn rgba(&self) -> &[u8] {
        &self.view
    }

    /// Bytes from the start of one row to the next.
    pub fn stride(&self) -> usize {
        stride(self.width) as usize
    }
}

/// wgpu copies rows only to multiples of 256 bytes.
fn stride(width: u32) -> u32 {
    (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::InstanceFlags;

    #[test]
    fn nothing_on_the_card_gets_a_name() {
        let flags = asked().flags;
        assert!(
            !flags.intersects(InstanceFlags::DEBUG | InstanceFlags::VALIDATION),
            "{flags:?}"
        );
    }
}
