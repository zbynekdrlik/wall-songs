//! The programs of the graphics card, each made once.

use crate::CANVAS;
use crate::field::REACH;
use crate::scene::{COVER_EDGE, Spark};

/// Linear light needs more than 8 bits.
pub const LIGHT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub const OUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub struct Pipelines {
    /// The two that read the letters share one bind group.
    pub glyphs: wgpu::BindGroupLayout,
    pub light: wgpu::RenderPipeline,
    pub letters: wgpu::RenderPipeline,
    pub sparks: wgpu::RenderPipeline,
    pub smaller: wgpu::RenderPipeline,
    pub larger: wgpu::RenderPipeline,
    pub lay: wgpu::RenderPipeline,
    pub out: wgpu::RenderPipeline,
}

/// What one of them is.
struct Program<'a> {
    module: &'a wgpu::ShaderModule,
    layout: Option<&'a wgpu::PipelineLayout>,
    vertex: &'a str,
    fragment: &'a str,
    /// Numbers for the shader: of both stages, and of the fragment alone.
    canvas: bool,
    constants: &'a [(&'a str, f64)],
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    /// Rectangles, or the whole picture.
    strip: bool,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
}

fn both(component: wgpu::BlendComponent) -> Option<wgpu::BlendState> {
    Some(wgpu::BlendState {
        color: component,
        alpha: component,
    })
}

fn one_and_one(operation: wgpu::BlendOperation) -> wgpu::BlendComponent {
    wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation,
    }
}

impl Program<'_> {
    fn build(self, device: &wgpu::Device) -> wgpu::RenderPipeline {
        let canvas = [
            ("CANVAS_WIDTH", f64::from(CANVAS[0])),
            ("CANVAS_HEIGHT", f64::from(CANVAS[1])),
        ];
        let canvas: &[_] = if self.canvas { &canvas } else { &[] };
        let topology = if self.strip {
            wgpu::PrimitiveTopology::TriangleStrip
        } else {
            wgpu::PrimitiveTopology::TriangleList
        };
        let constants = [canvas, self.constants].concat();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.fragment),
            layout: self.layout,
            vertex: wgpu::VertexState {
                module: self.module,
                entry_point: Some(self.vertex),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: canvas,
                    ..Default::default()
                },
                buffers: self.buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: self.module,
                entry_point: Some(self.fragment),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: self.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

impl Pipelines {
    /// `size` is that of the picture, `half` that of the largest picture of the light.
    pub fn new(device: &wgpu::Device, size: [u32; 2], half: [u32; 2]) -> Pipelines {
        let letters = device.create_shader_module(wgpu::include_wgsl!("letters.wgsl"));
        let sparks = device.create_shader_module(wgpu::include_wgsl!("sparks.wgsl"));
        let screen = device.create_shader_module(wgpu::include_wgsl!("screen.wgsl"));

        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let glyphs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glyphs"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    2,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            bind_group_layouts: &[Some(&glyphs)],
            ..Default::default()
        });

        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let glyph = |vertex, fragment, [width, height]: [u32; 2], blend| {
            Program {
                module: &letters,
                layout: Some(&layout),
                vertex,
                fragment,
                canvas: true,
                constants: &[
                    ("WIDTH", f64::from(width)),
                    ("HEIGHT", f64::from(height)),
                    ("REACH", f64::from(REACH)),
                    ("COVER_EDGE", f64::from(COVER_EDGE)),
                ],
                buffers: &[],
                strip: true,
                format: LIGHT,
                blend,
            }
            .build(device)
        };
        let step = |fragment, format, blend| {
            Program {
                module: &screen,
                layout: None,
                vertex: "whole",
                fragment,
                canvas: false,
                constants: &[],
                buffers: &[],
                strip: false,
                format,
                blend,
            }
            .build(device)
        };
        let star = wgpu::VertexBufferLayout {
            array_stride: size_of::<Spark>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32, 2 => Float32, 3 => Float32x4
            ],
        };
        Pipelines {
            light: glyph(
                "light_corner",
                "light",
                half,
                both(one_and_one(wgpu::BlendOperation::Max)),
            ),
            letters: glyph("letter_corner", "letter", size, over),
            sparks: Program {
                module: &sparks,
                layout: None,
                vertex: "corner",
                fragment: "star",
                canvas: true,
                constants: &[],
                buffers: &[Some(star)],
                strip: true,
                format: LIGHT,
                blend: over,
            }
            .build(device),
            smaller: step("smaller", LIGHT, None),
            larger: step(
                "larger",
                LIGHT,
                both(one_and_one(wgpu::BlendOperation::Add)),
            ),
            lay: step("lay", LIGHT, over),
            out: step("out", OUT, None),
            glyphs,
        }
    }
}
