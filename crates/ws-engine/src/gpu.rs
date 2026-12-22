//! Drawing a scene on the graphics card and getting the picture back.
//!
//! The drawing thread submits the work and goes on: [`Renderer::draw`] returns a [`Drawn`], and
//! whoever wants the pixels waits for them with [`Drawn::wait`], on any thread. The pictures on
//! the way share a ring of [`RING`] buffers; a buffer comes back when its picture is dropped.

use crate::CANVAS;
use crate::atlas::Atlas;
use crate::content::{Content, Glyph, Scene};
use crate::field::REACH;
use crate::still::Still;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use wgpu::util::DeviceExt;

/// Pictures that can be on their way from the graphics card at once.
pub const RING: usize = 4;

/// A picture takes a few milliseconds. A card that needs this long has hung or was reset.
const PATIENCE: Duration = Duration::from_secs(2);

/// Linear light needs more than 8 bits.
const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const OUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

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
    glyphs: wgpu::Buffer,
    field: wgpu::BindGroup,
    light: wgpu::TextureView,
    light_group: wgpu::BindGroup,
    out: wgpu::Texture,
    out_view: wgpu::TextureView,
    draw_light: wgpu::RenderPipeline,
    draw_letters: wgpu::RenderPipeline,
    draw_out: wgpu::RenderPipeline,
    /// Buffers that carry no picture now, and the way back for the others.
    free: Receiver<wgpu::Buffer>,
    back: Sender<wgpu::Buffer>,
}

impl Renderer {
    /// Opens the graphics card and loads the letters of `content`.
    pub fn new(content: &Content, width: u32, height: u32) -> Result<Renderer, GpuError> {
        pollster::block_on(Renderer::open(content.atlas(), width, height))
    }

    async fn open(atlas: &Atlas, width: u32, height: u32) -> Result<Renderer, GpuError> {
        // WGPU_BACKEND and the like can override the choice, for tests and for diagnosis.
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        let adapter = instance
            .request_adapter(&options)
            .await
            .map_err(|e| GpuError::NoCard(e.to_string()))?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("wall-songs"),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::NoCard(format!("{}: {e}", info.name)))?;
        let trouble = Trouble::default();
        let errors = trouble.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| errors.set(e.to_string())));
        let lost = trouble.clone();
        device.set_device_lost_callback(move |reason, text| {
            lost.set(format!("it was lost ({reason:?}) {text}"));
        });

        let field = load_field(&device, &queue, atlas);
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

        let pipelines = Pipelines::new(&device);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let field = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("field"),
            layout: &pipelines.letters.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&field),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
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
            glyphs: glyph_buffer(&device, 256),
            device,
            queue,
            trouble,
            width,
            height,
            field,
            light,
            light_group,
            out,
            out_view,
            draw_light: pipelines.light,
            draw_letters: pipelines.letters,
            draw_out: pipelines.out,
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

    /// Starts drawing a picture and returns at once. `None` when every buffer of the ring still
    /// carries an earlier picture: then nothing is drawn.
    pub fn draw(&mut self, scene: &Scene) -> Result<Option<Drawn>, GpuError> {
        self.trouble.check()?;
        let Ok(buffer) = self.free.try_recv() else {
            return Ok(None);
        };
        let slot = Slot {
            buffer,
            back: self.back.clone(),
        };
        let count = scene.glyphs.len() as u32;
        let bytes: &[u8] = bytemuck::cast_slice(&scene.glyphs);
        if self.glyphs.size() < bytes.len() as u64 {
            self.glyphs = glyph_buffer(&self.device, scene.glyphs.len().next_power_of_two());
        }
        self.queue.write_buffer(&self.glyphs, 0, bytes);

        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = begin(&mut encoder, &self.light);
            if count > 0 {
                pass.set_bind_group(0, &self.field, &[]);
                pass.set_vertex_buffer(0, self.glyphs.slice(..));
                pass.set_pipeline(&self.draw_light);
                pass.draw(0..4, 0..count);
                pass.set_pipeline(&self.draw_letters);
                pass.draw(0..4, 0..count);
            }
        }
        {
            let mut pass = begin(&mut encoder, &self.out_view);
            pass.set_pipeline(&self.draw_out);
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

fn glyph_buffer(device: &wgpu::Device, glyphs: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("glyphs"),
        size: (glyphs * size_of::<Glyph>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn load_field(device: &wgpu::Device, queue: &wgpu::Queue, atlas: &Atlas) -> wgpu::TextureView {
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("field"),
                size: wgpu::Extent3d {
                    width: atlas.width as u32,
                    height: atlas.height as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&atlas.distance),
        )
        .create_view(&Default::default())
}

/// A pass that draws on an empty, fully transparent picture.
fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

struct Pipelines {
    light: wgpu::RenderPipeline,
    letters: wgpu::RenderPipeline,
    out: wgpu::RenderPipeline,
}

impl Pipelines {
    fn new(device: &wgpu::Device) -> Pipelines {
        let module = device.create_shader_module(wgpu::include_wgsl!("text.wgsl"));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |filterable| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries,
            });
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                bind_group_layouts: &[Some(&group)],
                ..Default::default()
            })
        };
        let field = layout(&[
            entry(0, texture(true)),
            entry(
                1,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ]);
        let picture = layout(&[entry(0, texture(false))]);
        let glyph = wgpu::VertexBufferLayout {
            array_stride: size_of::<Glyph>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4
            ],
        };
        let sizes = [
            ("CANVAS_WIDTH", f64::from(CANVAS[0])),
            ("CANVAS_HEIGHT", f64::from(CANVAS[1])),
        ];
        let reach = [("REACH", f64::from(REACH))];
        let pipeline =
            |name, layout, vertex, topology, buffers: &[_], fragment, constants, target| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(name),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(vertex),
                        compilation_options: wgpu::PipelineCompilationOptions {
                            constants: if buffers.is_empty() { &[] } else { &sizes },
                            ..Default::default()
                        },
                        buffers,
                    },
                    primitive: wgpu::PrimitiveState {
                        topology,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(fragment),
                        compilation_options: wgpu::PipelineCompilationOptions {
                            constants,
                            ..Default::default()
                        },
                        targets: &[Some(target)],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let target = |format, blend| wgpu::ColorTargetState {
            format,
            blend,
            write_mask: wgpu::ColorWrites::ALL,
        };
        let strongest = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let strongest = wgpu::BlendState {
            color: strongest,
            alpha: strongest,
        };
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let strip = wgpu::PrimitiveTopology::TriangleStrip;
        let list = wgpu::PrimitiveTopology::TriangleList;
        let glyphs = [Some(glyph)];
        Pipelines {
            light: pipeline(
                "light",
                &field,
                "corner",
                strip,
                &glyphs,
                "light",
                &reach,
                target(LIGHT, Some(strongest)),
            ),
            letters: pipeline(
                "letters",
                &field,
                "corner",
                strip,
                &glyphs,
                "letter",
                &[],
                target(LIGHT, Some(over)),
            ),
            out: pipeline(
                "out",
                &picture,
                "whole",
                list,
                &[],
                "out",
                &[],
                target(OUT, None),
            ),
        }
    }
}
