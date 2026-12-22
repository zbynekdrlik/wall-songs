// Steps over the whole picture: the wide light made of ever smaller pictures, and the output.

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var between: sampler;
@group(0) @binding(2) var wide: texture_2d<f32>;

// How much of each smaller, wider light is added to the one before it.
const GROW: f32 = 1.0;
// The narrow light around the letters and the wide one, together.
const NARROW: f32 = 0.9;
const WIDE: f32 = 0.6;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn whole(@builtin(vertex_index) index: u32) -> Corner {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var corner: Corner;
    corner.position = vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
    corner.uv = uv;
    return corner;
}

// Half of the size: sixteen pixels of the larger picture in four samples.
@fragment
fn smaller(corner: Corner) -> @location(0) vec4f {
    let pixel = 1.0 / vec2f(textureDimensions(picture));
    var sum = vec4f(0.0);
    for (var i = 0u; i < 4u; i++) {
        let side = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
        sum += textureSampleLevel(picture, between, corner.uv + side * pixel, 0.0);
    }
    return sum * 0.25;
}

// Double of the size: a soft tent of nine samples.
@fragment
fn larger(corner: Corner) -> @location(0) vec4f {
    let pixel = 1.0 / vec2f(textureDimensions(picture));
    var sum = vec4f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = f32((2 - abs(x)) * (2 - abs(y))) / 16.0;
            let uv = corner.uv + vec2f(f32(x), f32(y)) * pixel;
            sum += textureSampleLevel(picture, between, uv, 0.0) * weight;
        }
    }
    return sum * GROW;
}

// Lays the light on the picture. It gets denser and denser, but never more than full.
@fragment
fn lay(corner: Corner) -> @location(0) vec4f {
    let narrow = textureSampleLevel(picture, between, corner.uv, 0.0);
    let light = narrow * NARROW + textureSampleLevel(wide, between, corner.uv, 0.0) * WIDE;
    if light.a <= 0.0005 {
        return vec4f(0.0);
    }
    let alpha = 1.0 - exp(-light.a);
    return vec4f(light.rgb / light.a * alpha, alpha);
}

// A pattern that spreads the error of 8 bits so evenly that no steps can be seen in a wide light.
fn pattern(at: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(at, vec2f(0.06711056, 0.00583715)))) - 0.5;
}

@fragment
fn out(corner: Corner) -> @location(0) vec4f {
    let light = textureLoad(picture, vec2i(corner.position.xy), 0);
    if light.a <= 0.0 {
        return vec4f(0.0);
    }
    let colour = clamp(light.rgb / light.a, vec3f(0.0), vec3f(1.0));
    let low = colour * 12.92;
    let high = 1.055 * pow(colour, vec3f(1.0 / 2.4)) - 0.055;
    // Full and empty stay as they are.
    let rest = min(light.a, 1.0 - light.a) * 255.0;
    let alpha = light.a + pattern(corner.position.xy) * min(rest, 1.0) / 255.0;
    return vec4f(select(high, low, colour <= vec3f(0.0031308)), alpha);
}
