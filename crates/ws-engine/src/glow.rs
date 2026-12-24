//! The wide light. The light around the letters is drawn at half of the size, made smaller and
//! smaller, and put together again from the smallest one: every step doubles its reach and costs
//! a quarter of the one before.

use crate::pipelines::{LIGHT, Pipelines};

/// Each one doubles the reach; six of them fill a good part of the wall.
const LEVELS: u32 = 6;

pub struct Glow {
    levels: Vec<wgpu::TextureView>,
    /// Reads level `n`.
    reads: Vec<Reads>,
    /// Reads the narrow light and the wide one.
    lay: wgpu::BindGroup,
}

struct Reads {
    smaller: wgpu::BindGroup,
    larger: wgpu::BindGroup,
}

/// The size of the largest picture of the light.
pub fn half(width: u32, height: u32) -> [u32; 2] {
    [width, height].map(|size| size.div_ceil(2))
}

impl Glow {
    pub fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        sampler: &wgpu::Sampler,
        [width, height]: [u32; 2],
    ) -> Glow {
        // Down to a picture that is at least two pixels wide and high.
        let count = width.min(height).max(1).ilog2().clamp(1, LEVELS);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glow"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: LIGHT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let levels: Vec<_> = (0..count)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let group =
            |pipeline: &wgpu::RenderPipeline, views: &[&wgpu::TextureView]| {
                // Texture, sampler, second texture: as the shader numbers them.
                let mut entries = vec![wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                }];
                entries.extend(views.iter().zip([0, 2]).map(|(view, binding)| {
                    wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::TextureView(view),
                    }
                }));
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("glow"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &entries,
                })
            };
        let reads = levels
            .iter()
            .map(|level| Reads {
                smaller: group(&pipelines.smaller, &[level]),
                larger: group(&pipelines.larger, &[level]),
            })
            .collect();
        let wide = levels.get(1).unwrap_or(&levels[0]);
        let lay = group(&pipelines.lay, &[&levels[0], wide]);
        Glow { levels, reads, lay }
    }

    /// Spreads the light that `draw` puts on the largest level.
    pub fn spread(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &Pipelines,
        draw: impl FnOnce(&mut wgpu::RenderPass),
    ) {
        draw(&mut begin(encoder, &self.levels[0]));
        let mut step = |pipeline, group, level: usize, load| {
            let mut pass = pass(encoder, &self.levels[level], load);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        let last = self.levels.len() - 1;
        for level in 1..=last {
            let from = &self.reads[level - 1].smaller;
            step(&pipelines.smaller, from, level, EMPTY);
        }
        // Level 0 stays as it was drawn: it is the narrow light.
        for level in (1..last).rev() {
            let from = &self.reads[level + 1].larger;
            step(&pipelines.larger, from, level, wgpu::LoadOp::Load);
        }
    }

    /// Lays the light on a picture.
    pub fn lay(&self, pass: &mut wgpu::RenderPass, pipelines: &Pipelines) {
        pass.set_pipeline(&pipelines.lay);
        pass.set_bind_group(0, &self.lay, &[]);
        pass.draw(0..3, 0..1);
    }
}

const EMPTY: wgpu::LoadOp<wgpu::Color> = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);

/// A pass that draws on an opaque black picture.
pub fn begin_on_black<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    pass(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::BLACK))
}

/// A pass that draws on an empty, fully transparent picture.
pub fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    pass(encoder, target, EMPTY)
}

/// A pass that draws over what is there.
pub fn go_on<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    pass(encoder, target, wgpu::LoadOp::Load)
}

fn pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}
