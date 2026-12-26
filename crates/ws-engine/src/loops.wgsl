// A loop over the whole picture, and a whole background over the one before. Everything is in the
// numbers of the files, not in linear light: that is how whoever made the loops saw them.

struct Loop {
    // From the middle of the picture to that of the loop, so that it covers the whole picture.
    cover: vec2f,
    // The part of the texture that is picture, and the last point in it.
    part: vec2f,
    last: vec2f,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var<uniform> loop_: Loop;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) strength: f32,
    // How much larger than the picture the loop is, from its middle.
    @location(2) @interpolate(flat) zoom: f32,
}

@vertex
fn whole(
    @builtin(vertex_index) index: u32,
    @location(0) strength: f32,
    @location(1) zoom: f32,
) -> Corner {
    let at = vec2f(f32(index & 1u) * 2.0, f32(index >> 1u) * 2.0);
    return Corner(vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), at, strength, zoom);
}

@fragment
fn lit(in: Corner) -> @location(0) vec4f {
    let at = ((in.at - 0.5) * loop_.cover / in.zoom + 0.5) * loop_.part;
    // Beyond the picture the blocks of the texture hold anything.
    let colour = textureSample(picture, smooth_, clamp(at, loop_.part - loop_.last, loop_.last));
    return vec4f(colour.rgb * colour.a * in.strength, 1.0);
}

@group(0) @binding(0) var mixed: texture_2d<f32>;

@fragment
fn lay(in: Corner) -> @location(0) vec4f {
    return vec4f(textureLoad(mixed, vec2u(in.position.xy), 0).rgb * in.strength, in.strength);
}
