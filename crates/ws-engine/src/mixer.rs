//! Backgrounds: loops laid over each other, and one background over the one before. The loops are
//! textures that the graphics card reads by itself, so a picture costs it next to nothing.
//!
//! It has a graphics card of its own ([`Card`]): whatever goes wrong here, the texts go on.

use crate::card::Card;
use crate::glow::{begin_on_black, go_on};
use crate::ring::{Drawn, GpuError, Ring, target};
use crate::still::Still;
use wgpu::util::DeviceExt;
use ws_loops::{Facts, Kind, Picture};
use ws_model::{Colour, Colours, Drawing, Hit, Hits, Over, Sound};

const OUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A loop on the graphics card: the picture of it that was put there last.
pub struct Sheet {
    facts: Facts,
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
    _card: Card,
}

/// What a light of a background comes from.
pub enum Source<'a> {
    Sheet(&'a Sheet),
    /// It is drawn for this picture.
    Live(Drawing),
}

/// A light in a background.
pub struct Lit<'a> {
    pub from: Source<'a>,
    pub over: Over,
    pub strength: f32,
    /// How much larger a loop is at a hit of the bass drum.
    pub pulse: f32,
}

/// A background, and how much of it is there already.
pub struct Laid<'a> {
    pub loops: Vec<Lit<'a>>,
    pub there: f32,
    /// Those of its drawings.
    pub colours: Colours,
    /// How far its drawings have come, [`ws_model::Flow::way`]. The shader has it with fewer
    /// digits: after some ten thousand beats they would go on in jerks.
    pub way: f64,
    /// The drums do nothing to its drawings.
    pub calm: bool,
}

/// The same as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Live {
    size: [f32; 2],
    which: u32,
    way: f32,
    bands: [f32; 4],
    light: [f32; 4],
    second: [f32; 4],
    letters: [f32; 4],
    hits: [[f32; 4]; 4],
    mood: f32,
    _rest: [f32; 3],
}

fn live(size: [u32; 2], drawing: Drawing, laid: &Laid, sound: &Sound) -> Live {
    let colour = |Colour { r, g, b }| [r, g, b, 255].map(|part| f32::from(part) / 255.0);
    let Sound {
        low,
        mid,
        high,
        level,
        mood,
        kick,
        snare,
    } = *sound;
    // A hit that never was has no strength.
    let hits = |Hits(hits): Hits| {
        hits.map(|hit| {
            hit.map_or([0.0; 2], |Hit { seconds, strength }| {
                [seconds as f32, strength]
            })
        })
    };
    let (kick, snare) = match laid.calm {
        true => Default::default(),
        false => (hits(kick), hits(snare)),
    };
    Live {
        size: size.map(|side| side as f32),
        which: match drawing {
            Drawing::Aurora => 0,
            Drawing::Waves => 1,
            Drawing::Stars => 2,
            Drawing::Rings => 3,
            Drawing::Rays => 4,
            Drawing::Flight => 5,
        },
        way: laid.way as f32,
        bands: [low, mid, high, level],
        light: colour(laid.colours.light),
        second: colour(laid.colours.second),
        letters: colour(laid.colours.letters),
        hits: std::array::from_fn(|i| {
            let ([since, strong], [then, strength]) = (kick[i], snare[i]);
            [since, strong, then, strength]
        }),
        mood,
        _rest: [0.0; 3],
    }
}

/// What a loop, a drawing or a whole background brings to the shader beside its picture.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Laying {
    strength: f32,
    /// How much larger than the picture it is, from its middle.
    zoom: f32,
}

/// A hit has settled to a third after so many seconds: before the next one, in quick songs too.
const SETTLES: f64 = 0.12;

/// How much larger a loop is now. It is never smaller than the picture, so no edge of it shows.
fn zoom(pulse: f32, Hits(kick): Hits) -> f32 {
    let left = kick.into_iter().flatten();
    let left = left.map(|Hit { seconds, strength }| strength * (-seconds / SETTLES).exp() as f32);
    1.0 + pulse * left.fold(0.0, f32::max)
}

/// As the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    cover: [f32; 2],
    part: [f32; 2],
    last: [f32; 2],
}

/// A loop covers the whole picture; what is too much on two of its sides is cut off.
fn uniform(facts: Facts, size: [u32; 2]) -> Uniform {
    let [width, height] = facts.size.map(|side| side as f32);
    let wider = width / height * size[1] as f32 / size[0] as f32;
    let stored = facts.stored().map(|side| side as f32);
    Uniform {
        cover: [1.0 / wider.max(1.0), wider.min(1.0)],
        part: [width / stored[0], height / stored[1]],
        last: [(width - 0.5) / stored[0], (height - 0.5) / stored[1]],
    }
}

pub struct Mixer {
    size: [u32; 2],
    add: wgpu::RenderPipeline,
    screen: wgpu::RenderPipeline,
    /// The same two for what is drawn here.
    live: [wgpu::RenderPipeline; 2],
    lay: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    of_live: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// One background, before it is laid over the others.
    one: wgpu::TextureView,
    one_group: wgpu::BindGroup,
    ring: Ring,
    card: Card,
}

impl Mixer {
    pub fn new(width: u32, height: u32) -> Result<Mixer, GpuError> {
        let card = Card::with(wgpu::Features::TEXTURE_COMPRESSION_BC)?;
        let device = &card.device;
        let ring = Ring::new(&card, OUT, width, height).solid();
        let loops = device.create_shader_module(wgpu::include_wgsl!("loops.wgsl"));
        let drawings = device.create_shader_module(wgpu::include_wgsl!("live.wgsl"));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("loop"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(2, uniform),
            ],
        });
        let of_live = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("a drawing"),
            entries: &[entry(0, uniform)],
        });
        let [of_loops, of_drawings] = [&layout, &of_live].map(|group| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                bind_group_layouts: &[Some(group)],
                ..Default::default()
            })
        });
        let laying = wgpu::VertexBufferLayout {
            array_stride: size_of::<Laying>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32, 1 => Float32],
        };
        let pipeline = |module: &wgpu::ShaderModule, fragment, layout, under, over| {
            // What goes out is never transparent.
            let kept = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            let color = wgpu::BlendComponent {
                src_factor: over,
                dst_factor: under,
                operation: wgpu::BlendOperation::Add,
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fragment),
                layout,
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("whole"),
                    compilation_options: Default::default(),
                    buffers: &[Some(laying.clone())],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: OUT,
                        blend: Some(wgpu::BlendState { color, alpha: kept }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::BlendFactor::{One, OneMinusSrc, OneMinusSrcAlpha};
        let lay = pipeline(&loops, "lay", None, OneMinusSrcAlpha, One);
        let lit = |under| pipeline(&loops, "lit", Some(&of_loops), under, One);
        let drawn = |under| pipeline(&drawings, "lit", Some(&of_drawings), under, One);
        let usage = wgpu::TextureUsages::TEXTURE_BINDING;
        let one = target(&card, "one background", OUT, [width, height], usage);
        let one = one.create_view(&Default::default());
        let one_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("one background"),
            layout: &lay.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&one),
            }],
        });
        let mixer = Mixer {
            size: [width, height],
            add: lit(One),
            screen: lit(OneMinusSrc),
            live: [drawn(One), drawn(OneMinusSrc)],
            lay,
            layout,
            of_live,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            one,
            one_group,
            ring,
            card: card.clone(),
        };
        mixer.ring.check()?;
        Ok(mixer)
    }

    /// The graphics card and the interface it is driven through.
    pub fn adapter(&self) -> &str {
        &self.card.name
    }

    /// Room for a loop on the graphics card. It is black until a picture is put there.
    pub fn sheet(&self, facts: Facts) -> Sheet {
        let device = &self.card.device;
        let [width, height] = facts.stored();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("loop"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: match facts.kind {
                Kind::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
                Kind::Bc3 => wgpu::TextureFormat::Bc3RgbaUnorm,
                Kind::Plain => wgpu::TextureFormat::Rgba8Unorm,
            },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("loop"),
            contents: bytemuck::bytes_of(&uniform(facts, self.size)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let view = texture.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("loop"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        Sheet {
            facts,
            texture,
            group,
            _card: self.card.clone(),
        }
    }

    /// The next picture of this loop.
    pub fn put(&self, sheet: &Sheet, picture: &Picture) {
        let facts = &sheet.facts;
        // In blocks of 4 x 4 points, or in points.
        let row = facts.stored()[0] / facts.kind.side() * facts.kind.words() as u32 * 4;
        self.card.queue.write_texture(
            sheet.texture.as_image_copy(),
            bytemuck::cast_slice(&picture.words),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                // There is only one.
                rows_per_image: None,
            },
            sheet.texture.size(),
        );
    }

    /// Starts drawing these backgrounds, the later ones over those before, and does not wait for
    /// the picture. The drawings follow the `sound`. `None` when every buffer of the ring still
    /// carries an earlier picture.
    pub fn draw(&self, backgrounds: &[Laid], sound: &Sound) -> Result<Option<Drawn>, GpuError> {
        let Some(room) = self.ring.room()? else {
            return Ok(None);
        };
        // In the order in which they are drawn: a loop can be in two backgrounds.
        let mut layings: Vec<Laying> = Vec::new();
        for background in backgrounds {
            layings.extend(background.loops.iter().map(|lit| Laying {
                strength: lit.strength,
                zoom: zoom(lit.pulse, sound.kick),
            }));
            layings.push(Laying {
                strength: background.there.clamp(0.0, 1.0),
                zoom: 1.0,
            });
        }
        let device = &self.card.device;
        let layings = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("strengths and zooms"),
            contents: bytemuck::cast_slice(&layings),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut numbers = 0..;
        let mut whole = |pass: &mut wgpu::RenderPass,
                         pipeline: &wgpu::RenderPipeline,
                         group: &wgpu::BindGroup| {
            let number: u32 = numbers.next().expect("they never end");
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, layings.slice(..));
            pass.draw(0..3, number..number + 1);
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        drop(begin_on_black(&mut encoder, &self.ring.view));
        for background in backgrounds {
            let mut pass = begin_on_black(&mut encoder, &self.one);
            for lit in &background.loops {
                let [add, screen] = &self.live;
                match (&lit.from, lit.over) {
                    (Source::Sheet(sheet), Over::Add) => whole(&mut pass, &self.add, &sheet.group),
                    (Source::Sheet(sheet), Over::Screen) => {
                        whole(&mut pass, &self.screen, &sheet.group);
                    }
                    (Source::Live(drawing), over) => {
                        let group = self.follow(*drawing, background, sound);
                        let pipeline = if over == Over::Add { add } else { screen };
                        whole(&mut pass, pipeline, &group);
                    }
                }
            }
            drop(pass);
            let mut pass = go_on(&mut encoder, &self.ring.view);
            whole(&mut pass, &self.lay, &self.one_group);
        }
        self.ring.send(encoder, room).map(Some)
    }

    /// What a drawing needs to know for one picture.
    fn follow(&self, drawing: Drawing, laid: &Laid, sound: &Sound) -> wgpu::BindGroup {
        let device = &self.card.device;
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("a drawing"),
            contents: bytemuck::bytes_of(&live(self.size, drawing, laid, sound)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("a drawing"),
            layout: &self.of_live,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        })
    }

    /// The same as a picture for a file: this waits for it.
    pub fn still(&self, backgrounds: &[Laid], sound: &Sound) -> Result<Still, GpuError> {
        let drawn = self.draw(backgrounds, sound)?;
        let drawn = drawn.ok_or_else(|| GpuError::NoPicture("every buffer is in use".into()))?;
        drawn.try_into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::still::Still;

    const BLACK: [u8; 4] = [0, 0, 0, 255];

    fn facts(size: [u32; 2], kind: Kind) -> Facts {
        Facts {
            size,
            kind,
            count: 1,
            seconds: 1.0,
        }
    }

    #[test]
    fn only_the_picture_in_the_stored_blocks_is_shown() {
        // 24 x 20 points are stored as 32 x 32.
        let small = uniform(facts([24, 20], Kind::Bc1), [1920, 1080]);
        assert_eq!(small.part, [24.0 / 32.0, 20.0 / 32.0]);
        // The middle of the last point: between it and the next one is what nobody drew.
        assert_eq!(small.last, [23.5 / 32.0, 19.5 / 32.0]);
        // It is higher than the wall, so a part of its height is cut off.
        assert_eq!(small.cover, [1.0, 1.2 / (16.0 / 9.0)]);
    }

    #[test]
    fn the_graphics_card_is_named() {
        let mixer = Mixer::new(16, 16).unwrap();
        assert_eq!(mixer.adapter(), mixer.card.name);
        assert!(mixer.adapter().ends_with(')'), "{}", mixer.adapter());
    }

    /// Red, green and blue of 5, 6 and 5 bits.
    fn rgb(red: u32, green: u32, blue: u32) -> u32 {
        red << 11 | green << 5 | blue
    }

    /// A loop of blocks of these colours, by column and row.
    fn blocks(mixer: &Mixer, size: [u32; 2], colour: impl Fn(u32, u32) -> u32) -> Sheet {
        let facts = facts(size, Kind::Bc1);
        let [width, height] = facts.stored().map(|side| side / 4);
        let block = |row| (0..width).map(move |column| (column, row));
        let colours = (0..height).flat_map(block);
        let words = colours.flat_map(|(column, row)| [colour(column, row) * 0x1_0001, 0]);
        let sheet = mixer.sheet(facts);
        let words = words.collect();
        mixer.put(&sheet, &Picture { words });
        sheet
    }

    fn one(mixer: &Mixer, colour: u32) -> Sheet {
        blocks(mixer, [16, 16], |_, _| colour)
    }

    /// A song with a blue light, a red second colour and white letters.
    const COLOURS: Colours = Colours {
        light: Colour { r: 0, g: 0, b: 255 },
        second: Colour { r: 255, g: 0, b: 0 },
        letters: Colour {
            r: 255,
            g: 255,
            b: 255,
        },
    };

    fn laid(loops: Vec<Lit<'_>>, there: f32) -> Laid<'_> {
        Laid {
            loops,
            there,
            colours: COLOURS,
            way: 0.0,
            calm: false,
        }
    }

    fn lit(sheet: &Sheet, over: Over, strength: f32) -> Lit<'_> {
        Lit {
            from: Source::Sheet(sheet),
            over,
            strength,
            pulse: 0.0,
        }
    }

    fn drawn(mixer: &Mixer, backgrounds: &[Laid]) -> Still {
        mixer
            .draw(backgrounds, &Sound::SILENCE)
            .unwrap()
            .unwrap()
            .try_into()
            .unwrap()
    }

    fn near(got: [u8; 4], expected: [u8; 4]) {
        let near = got.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(near, "{got:?} is not {expected:?}");
    }

    #[test]
    fn loops_are_laid_over_each_other_as_the_song_says() {
        let mixer = Mixer::new(32, 16).unwrap();
        assert_eq!(
            drawn(&mixer, &[]).pixel(3, 3),
            BLACK,
            "nothing is asked for"
        );
        // 16 of 31 and 32 of 63 are 132 and 130 of 255.
        let (half, red) = (one(&mixer, rgb(16, 32, 0)), one(&mixer, rgb(31, 0, 0)));
        let picture = |loops| {
            let picture = drawn(&mixer, &[laid(loops, 1.0)]);
            let same = picture.rgba.as_chunks::<4>().0;
            assert!(same.iter().all(|point| *point == same[0]), "one colour");
            same[0]
        };
        near(picture(vec![]), BLACK);
        near(
            picture(vec![lit(&half, Over::Add, 1.0)]),
            [132, 130, 0, 255],
        );
        near(picture(vec![lit(&half, Over::Add, 0.5)]), [66, 65, 0, 255]);
        near(
            picture(vec![lit(&half, Over::Screen, 1.0)]),
            [132, 130, 0, 255],
        );
        let over =
            |over, strength| picture(vec![lit(&half, Over::Add, 1.0), lit(&red, over, strength)]);
        near(over(Over::Add, 0.25), [196, 130, 0, 255]);
        near(over(Over::Add, 1.0), [255, 130, 0, 255]);
        // Half of what is still dark.
        near(over(Over::Screen, 0.5), [194, 130, 0, 255]);
        near(over(Over::Screen, 1.0), [255, 130, 0, 255]);
    }

    #[test]
    fn a_background_comes_over_the_one_before() {
        let mixer = Mixer::new(16, 16).unwrap();
        let (red, blue) = (one(&mixer, rgb(31, 0, 0)), one(&mixer, rgb(0, 0, 31)));
        let laid = |sheet, there| laid(vec![lit(sheet, Over::Add, 1.0)], there);
        let point = |backgrounds: &[Laid]| drawn(&mixer, backgrounds).pixel(8, 8);
        near(point(&[laid(&red, 0.2)]), [51, 0, 0, 255]);
        let both = |there| point(&[laid(&red, 1.0), laid(&blue, there)]);
        near(both(0.0), [255, 0, 0, 255]);
        near(both(0.2), [204, 0, 51, 255]);
        near(both(1.0), [0, 0, 255, 255]);
        near(both(1.5), [0, 0, 255, 255]);
    }

    #[test]
    fn a_loop_can_be_in_two_backgrounds_at_once() {
        let mixer = Mixer::new(16, 16).unwrap();
        let red = one(&mixer, rgb(31, 0, 0));
        let laid = |strength, there| laid(vec![lit(&red, Over::Add, strength)], there);
        let point = |backgrounds: &[Laid]| drawn(&mixer, backgrounds).pixel(8, 8);
        near(point(&[laid(1.0, 1.0), laid(1.0, 0.5)]), [255, 0, 0, 255]);
        near(point(&[laid(1.0, 1.0), laid(0.2, 0.5)]), [153, 0, 0, 255]);
        near(point(&[laid(0.2, 1.0), laid(1.0, 0.5)]), [153, 0, 0, 255]);
    }

    #[test]
    fn a_loop_covers_the_whole_picture_and_nothing_beyond_it_is_seen() {
        let mixer = Mixer::new(48, 48).unwrap();
        let [red, green, blue] = [rgb(31, 0, 0), rgb(0, 63, 0), rgb(0, 0, 31)];
        let picture = |sheet: &Sheet| {
            let loops = vec![lit(sheet, Over::Add, 1.0)];
            drawn(&mixer, &[laid(loops, 1.0)])
        };
        // Twice as wide as high: a quarter is cut off on the left and on the right.
        let wide = blocks(&mixer, [64, 32], |column, _| match column {
            0..3 | 13.. => blue,
            3..8 => red,
            _ => green,
        });
        let wide = picture(&wide);
        near(wide.pixel(0, 24), [255, 0, 0, 255]);
        near(wide.pixel(21, 0), [255, 0, 0, 255]);
        near(wide.pixel(26, 47), [0, 255, 0, 255]);
        near(wide.pixel(47, 24), [0, 255, 0, 255]);
        // Twice as high as wide, and stored larger than it is: 24 x 48 in 32 x 48.
        let high = blocks(&mixer, [24, 48], |column, row| match (column, row) {
            (6.., _) | (_, 0..2 | 10..) => blue,
            (_, 2..6) => red,
            _ => green,
        });
        let high = picture(&high);
        near(high.pixel(0, 0), [255, 0, 0, 255]);
        near(high.pixel(47, 0), [255, 0, 0, 255]);
        near(high.pixel(0, 47), [0, 255, 0, 255]);
        near(high.pixel(47, 47), [0, 255, 0, 255]);
    }

    #[test]
    fn a_loop_jumps_with_the_bass_drum_and_settles() {
        let mixer = Mixer::new(64, 64).unwrap();
        // Green in the middle half of the width.
        let [red, green] = [rgb(31, 0, 0), rgb(0, 63, 0)];
        let sheet = blocks(&mixer, [64, 64], |column, _| match column {
            4..12 => green,
            _ => red,
        });
        let point = |x, pulse, kick| {
            let lit = Lit {
                pulse,
                ..lit(&sheet, Over::Add, 1.0)
            };
            let hits = [kick, None, None, None];
            let sound = Sound {
                kick: Hits(
                    hits.map(|hit| hit.map(|(seconds, strength)| Hit { seconds, strength })),
                ),
                ..Sound::SILENCE
            };
            let picture = mixer.still(&[laid(vec![lit], 1.0)], &sound).unwrap();
            picture.pixel(x, 32)
        };
        let (red, green) = ([255, 0, 0, 255], [0, 255, 0, 255]);
        near(point(11, 0.5, None), red);
        near(point(11, 0.0, Some((0.0, 1.0))), red);
        // Half as large again: the green begins at 8 instead of 16, on the other side it ends at 56.
        near(point(11, 0.5, Some((0.0, 1.0))), green);
        near(point(6, 0.5, Some((0.0, 1.0))), red);
        near(point(53, 0.5, Some((0.0, 1.0))), green);
        near(point(58, 0.5, Some((0.0, 1.0))), red);
        near(point(11, 0.5, Some((0.0, 0.2))), red);
        near(point(11, 0.5, Some((0.5, 1.0))), red);
    }

    #[test]
    fn the_strongest_of_the_last_hits_counts() {
        let hit = |seconds, strength| Some(Hit { seconds, strength });
        let of = |hits| zoom(0.1, Hits(hits));
        let near = |got: f32, expected: f32| assert!((got - expected).abs() < 1e-5, "{got}");
        near(of([None; 4]), 1.0);
        near(of([hit(0.0, 0.5), hit(9.0, 1.0), None, None]), 1.05);
        near(of([hit(0.0, 0.1), hit(0.0, 1.0), None, None]), 1.1);
        // A third is left.
        near(of([hit(SETTLES, 1.0), None, None, None]), 1.036_788);
    }

    #[test]
    fn transparent_points_give_no_light() {
        let mixer = Mixer::new(16, 16).unwrap();
        let point = |sheet: &Sheet| {
            let loops = vec![lit(sheet, Over::Add, 1.0)];
            drawn(&mixer, &[laid(loops, 1.0)]).pixel(8, 8)
        };
        // Half transparent and white, as points and in blocks.
        let photo = mixer.sheet(facts([3, 2], Kind::Plain));
        let words = vec![0x80ff_ffff; 6];
        mixer.put(&photo, &Picture { words });
        near(point(&photo), [128, 128, 128, 255]);
        let sheet = mixer.sheet(facts([16, 16], Kind::Bc3));
        let words = [0x8080, 0, 0xffff_ffff, 0].repeat(16);
        mixer.put(&sheet, &Picture { words });
        near(point(&sheet), [128, 128, 128, 255]);
    }

    #[test]
    fn a_picture_is_left_out_when_all_are_on_their_way() {
        let mixer = Mixer::new(16, 16).unwrap();
        let draw = || mixer.draw(&[], &Sound::SILENCE).unwrap();
        let mut away: Vec<_> = (0..crate::RING).map(|_| draw().unwrap()).collect();
        assert!(draw().is_none());
        away.pop().unwrap().wait().unwrap();
        assert!(draw().is_some());
    }

    #[test]
    fn every_picture_is_solid_and_says_so() {
        let mixer = Mixer::new(16, 16).unwrap();
        let half = |strength| with_aurora(None, Over::Add, strength);
        for backgrounds in [vec![], vec![half(1.0)], vec![half(0.3), half(0.0)]] {
            let drawn = mixer.draw(&backgrounds, &Sound::SILENCE).unwrap();
            let picture = drawn.unwrap().wait().unwrap();
            assert!(picture.solid);
            let pixels = picture.rgba().chunks_exact(picture.stride());
            let pixels = pixels.flat_map(|row| row[..16 * 4].as_chunks::<4>().0);
            assert!(pixels.copied().all(|[.., alpha]| alpha == 255));
        }
    }

    /// Something with an aurora over it.
    fn with_aurora<'a>(under: Option<Lit<'a>>, over: Over, strength: f32) -> Laid<'a> {
        let aurora = Lit {
            from: Source::Live(Drawing::Aurora),
            over,
            strength,
            pulse: 0.0,
        };
        Laid {
            way: 20.0,
            ..laid(under.into_iter().chain([aurora]).collect(), 1.0)
        }
    }

    /// A drawing alone.
    fn alone(mixer: &Mixer, drawing: Drawing, way: f64, sound: &Sound) -> Still {
        let lit = Lit {
            from: Source::Live(drawing),
            over: Over::Add,
            strength: 1.0,
            pulse: 0.0,
        };
        let laid = Laid {
            way,
            ..laid(vec![lit], 1.0)
        };
        mixer.still(&[laid], sound).unwrap()
    }

    /// Red, green and blue of the whole picture together, in steps of its points.
    fn light(still: &Still) -> [f64; 3] {
        let points = still.rgba.as_chunks::<4>().0;
        let sum = |part: usize| {
            points
                .iter()
                .map(|point| f64::from(point[part]))
                .sum::<f64>()
        };
        [0, 1, 2].map(|part| sum(part) / points.len() as f64)
    }

    #[test]
    fn every_drawing_has_the_colours_of_the_song_and_goes_on() {
        let mixer = Mixer::new(192, 108).unwrap();
        for drawing in Drawing::ALL {
            let at = |way| alone(&mixer, drawing, way, &Sound::SILENCE);
            let (still, later) = (at(20.0), at(21.0));
            let [red, green, blue] = light(&still);
            // Green is only in what is almost white.
            assert!(red > 0.5 && blue > 0.5, "{drawing:?} {:?}", light(&still));
            assert!(
                green < red.max(blue) * 0.6,
                "{drawing:?} {:?}",
                light(&still)
            );
            assert!(still.rgba != later.rgba, "{drawing:?} stands still");
            assert!(still.rgba == at(20.0).rgba, "{drawing:?} is not the same");
        }
    }

    #[test]
    fn a_drawing_answers_the_drums_and_a_full_sound() {
        let mixer = Mixer::new(192, 108).unwrap();
        let sum = |drawing, sound| {
            let still = alone(&mixer, drawing, 20.0, &sound);
            light(&still).iter().sum::<f64>()
        };
        let hit = Hits([
            Some(Hit {
                seconds: 0.15,
                strength: 1.0,
            }),
            None,
            None,
            None,
        ]);
        let silence = Sound::SILENCE;
        for drawing in Drawing::ALL {
            let calm = sum(drawing, silence);
            let full = Sound {
                mood: 1.0,
                ..silence
            };
            assert!(sum(drawing, full) > calm * 1.1, "{drawing:?} and the mood");
            let drums = Sound {
                kick: hit,
                snare: hit,
                ..silence
            };
            assert!(
                sum(drawing, drums) > calm * 1.02,
                "{drawing:?} and the drums"
            );
        }
    }

    #[test]
    fn a_wave_of_points_runs_out_from_the_middle() {
        let mixer = Mixer::new(192, 108).unwrap();
        // The light in a ring around the middle, by its distance in heights of the picture.
        let ring = |seconds, from: f32, to: f32| {
            let mut sound = Sound::SILENCE;
            sound.kick.0[0] = Some(Hit {
                seconds,
                strength: 1.0,
            });
            let still = alone(&mixer, Drawing::Rings, 20.0, &sound);
            let points = (0..192).flat_map(|x| (0..108).map(move |y| (x, y)));
            let inside = points.filter(|(x, y)| {
                let [x, y] = [*x as f32 - 95.5, *y as f32 - 53.5].map(|side| side / 108.0);
                (from..to).contains(&x.hypot(y))
            });
            let lights =
                inside.map(|(x, y)| still.pixel(x, y)[..3].iter().map(|p| u32::from(*p)).sum());
            let lights: Vec<u32> = lights.collect();
            lights.iter().sum::<u32>() / lights.len() as u32
        };
        let (near, far) = ((0.0, 0.2), (0.45, 0.65));
        assert!(ring(0.05, near.0, near.1) > 3 * ring(0.05, far.0, far.1));
        assert!(ring(0.4, far.0, far.1) > 3 * ring(0.4, near.0, near.1) / 2);
    }

    #[test]
    fn a_drawing_is_laid_over_others_as_a_loop_is() {
        let mixer = Mixer::new(64, 36).unwrap();
        let of = |under, over, strength| {
            let laid = with_aurora(under, over, strength);
            mixer.still(&[laid], &Sound::SILENCE).unwrap()
        };
        let whole = light(&of(None, Over::Add, 1.0));
        // On black both ways are the same.
        for (got, whole) in light(&of(None, Over::Screen, 0.5)).iter().zip(whole) {
            assert!(
                (got - whole / 2.0).abs() < 1.0,
                "{got} is not half of {whole}"
            );
        }
        assert_eq!(light(&of(None, Over::Add, 0.0)), [0.0; 3]);
        // Over a loop which is all white nothing can be added.
        let white = one(&mixer, rgb(31, 63, 31));
        let both = of(Some(lit(&white, Over::Add, 1.0)), Over::Screen, 1.0);
        near(both.pixel(8, 8), [255; 4]);
        // Over a grey one half of it is left for `screen`, and all of it is added.
        let grey = || Some(lit(&white, Over::Add, 0.5));
        let more = |over| {
            let [before, after] = [0.0, 1.0].map(|strength| light(&of(grey(), over, strength)));
            after.iter().sum::<f64>() - before.iter().sum::<f64>()
        };
        let (added, screened) = (more(Over::Add), more(Over::Screen));
        assert!(screened > 1.0, "{screened}");
        assert!(added > screened * 1.5, "{added} and {screened}");
    }
}
