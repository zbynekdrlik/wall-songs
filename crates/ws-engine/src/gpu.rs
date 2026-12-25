//! Drawing a scene on the graphics card. How the picture comes back is in [`crate::ring`].
//!
//! One renderer serves every song: a [`Loader`] puts their letters on the card, and
//! [`Renderer::change`] says which of them are drawn.

use crate::card::Card;
use crate::content::Content;
use crate::glow::{self, Glow, begin, begin_on_black};
use crate::letters::{Letters, Loader};
use crate::pipelines::{LIGHT, OUT, Pipelines};
use crate::ring::{Drawn, GpuError, Ring, target};
use crate::scene::Scene;
use crate::still::Still;

pub struct Renderer {
    pipelines: Pipelines,
    loader: Loader,
    /// Of the song that is drawn.
    letters: Letters,
    glow: Glow,
    light: wgpu::TextureView,
    light_group: wgpu::BindGroup,
    ring: Ring,
    card: Card,
}

impl Renderer {
    /// Opens the graphics card and loads the letters of `content`.
    pub fn new(content: &Content, width: u32, height: u32) -> Result<Renderer, GpuError> {
        let card = Card::open()?;
        let device = &card.device;
        let ring = Ring::new(&card, OUT, width, height);
        let usage = wgpu::TextureUsages::TEXTURE_BINDING;
        let light = target(&card, "light", LIGHT, [width, height], usage);
        let light = light.create_view(&Default::default());

        let half = glow::half(width, height);
        let pipelines = Pipelines::new(device, [width, height], half);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let glow = Glow::new(device, &pipelines, &sampler, half);
        let loader = Loader {
            layout: pipelines.glyphs.clone(),
            sampler,
            card: card.clone(),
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
        let renderer = Renderer {
            pipelines,
            loader,
            letters,
            glow,
            light,
            light_group,
            ring,
            card,
        };
        renderer.ring.check()?;
        Ok(renderer)
    }

    /// The graphics card and the interface it is driven through.
    pub fn adapter(&self) -> &str {
        &self.card.name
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

    /// Starts drawing a scene of the song whose letters are in use, and does not wait for the picture.
    /// `None` when every buffer of the ring still carries an earlier picture: then nothing is
    /// drawn.
    pub fn draw(&mut self, scene: &Scene) -> Result<Option<Drawn>, GpuError> {
        let Some(room) = self.ring.room()? else {
            return Ok(None);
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
            self.card.queue.write_buffer(buffer, from, bytes);
        }

        let pipelines = &self.pipelines;
        let draw = |pass: &mut wgpu::RenderPass, pipeline, glyphs| {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.letters.group, &[]);
            pass.draw(0..4, glyphs);
        };
        let mut encoder = self.card.device.create_command_encoder(&Default::default());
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
            let mut pass = begin(&mut encoder, &self.ring.view);
            pass.set_pipeline(&pipelines.out);
            pass.set_bind_group(0, &self.light_group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.ring.send(encoder, room).map(Some)
    }

    /// The picture of a scene for a file: the same drawing, but this waits for it.
    pub fn still(&mut self, scene: &Scene) -> Result<Still, GpuError> {
        let drawn = self
            .draw(scene)?
            .ok_or_else(|| GpuError::NoPicture("every buffer is in use".into()))?;
        drawn.try_into()
    }
}
