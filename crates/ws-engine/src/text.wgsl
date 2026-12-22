// Letters from distance fields. The picture is kept in linear light with the colour multiplied
// by the alpha; `out` turns it into what NDI wants.

override CANVAS_WIDTH: f32;
override CANVAS_HEIGHT: f32;
// How far from the edge of a letter the field reaches, in its own units.
override REACH: f32;

struct Glyph {
    @location(0) centre: vec2f,
    @location(1) half: vec2f,
    @location(2) uv: vec4f,
    @location(3) colour: vec4f,
    @location(4) glow: vec4f,
}

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) colour: vec4f,
    @location(2) @interpolate(flat) glow: vec4f,
}

@group(0) @binding(0) var field: texture_2d<f32>;
@group(0) @binding(1) var between: sampler;

@vertex
fn corner(@builtin(vertex_index) index: u32, glyph: Glyph) -> Corner {
    let side = vec2f(f32(index & 1u), f32(index >> 1u));
    let at = glyph.centre + (side * 2.0 - 1.0) * glyph.half;
    var corner: Corner;
    corner.position = vec4f(at / (vec2f(CANVAS_WIDTH, CANVAS_HEIGHT) * 0.5), 0.0, 1.0);
    corner.uv = mix(glyph.uv.xy, glyph.uv.zw, vec2f(side.x, 1.0 - side.y));
    corner.colour = glyph.colour;
    corner.glow = glyph.glow;
    return corner;
}

// The light around the letters. The strongest one wins at every point, so letters next to each
// other glow as one shape.
@fragment
fn light(corner: Corner) -> @location(0) vec4f {
    let distance = textureSample(field, between, corner.uv).r;
    let near = clamp(1.0 + distance / REACH, 0.0, 1.0);
    let strength = min(near * near * near * corner.glow.a, 1.0);
    return vec4f(corner.glow.rgb * strength, strength);
}

@fragment
fn letter(corner: Corner) -> @location(0) vec4f {
    let distance = textureSample(field, between, corner.uv).r;
    let cover = clamp(distance / max(fwidth(distance), 0.0001) + 0.5, 0.0, 1.0);
    let alpha = cover * corner.colour.a;
    return vec4f(corner.colour.rgb * alpha, alpha);
}

@group(0) @binding(0) var picture: texture_2d<f32>;

@vertex
fn whole(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    return vec4f(f32((index << 1u) & 2u) * 2.0 - 1.0, f32(index & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn out(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let light = textureLoad(picture, vec2i(at.xy), 0);
    if light.a <= 0.0 {
        return vec4f(0.0);
    }
    let colour = clamp(light.rgb / light.a, vec3f(0.0), vec3f(1.0));
    let low = colour * 12.92;
    let high = 1.055 * pow(colour, vec3f(1.0 / 2.4)) - 0.055;
    return vec4f(select(high, low, colour <= vec3f(0.0031308)), light.a);
}
