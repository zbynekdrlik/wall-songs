// Letters from distance fields. For every pixel the way back to the letter is known, so a blur,
// a motion, an outline or a cover is a question to one distance. Light is linear here and
// multiplied by its alpha.

override CANVAS_WIDTH: f32;
override CANVAS_HEIGHT: f32;
// The picture that is drawn on.
override WIDTH: f32;
override HEIGHT: f32;
// How far from the edge of a letter the field reaches, in its own pixels.
override REACH: f32;
// The soft end of a cover, in field pixels to both sides.
override COVER_EDGE: f32;

const STRIP: f32 = 19.0; // field pixels, a tenth of an em
const SLICE: f32 = 27.0; // canvas units

struct Glyph {
    area: vec4f, // of the letter
    lit: vec4f, // of its light
    now: mat3x3f,
    before: mat3x3f,
    cell: vec4f,
    window: vec4f,
    fill: vec4f,
    outline: vec4f,
    glow: vec4f,
    view: vec4f, // opacity, blur, half of the line, samples
    torn: vec4f, // split, tear, its number, strips
    above: vec4f, // height above the line, whether a cover or strips hide something
}

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) index: u32,
}

@group(0) @binding(0) var field: texture_2d<f32>;
@group(0) @binding(1) var between: sampler;
@group(0) @binding(2) var<storage, read> glyphs: array<Glyph>;

@vertex
fn letter_corner(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Corner {
    return corner(glyphs[index].area, vertex, index);
}

@vertex
fn light_corner(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Corner {
    return corner(glyphs[index].lit, vertex, index);
}

fn corner(area: vec4f, vertex: u32, index: u32) -> Corner {
    let at = vec2f(
        select(area.x, area.z, (vertex & 1u) == 1u),
        select(area.y, area.w, (vertex >> 1u) == 1u),
    );
    var corner: Corner;
    corner.position = vec4f(at / (vec2f(CANVAS_WIDTH, CANVAS_HEIGHT) * 0.5), 0.0, 1.0);
    corner.index = index;
    return corner;
}

fn canvas(pixel: vec4f) -> vec2f {
    let part = pixel.xy / vec2f(WIDTH, HEIGHT) - 0.5;
    return part * vec2f(CANVAS_WIDTH, -CANVAS_HEIGHT);
}

fn letter_at(back: mat3x3f, at: vec2f) -> vec2f {
    let point = back * vec3f(at, 1.0);
    return point.xy / point.z;
}

// How far inside the letter a point of its field is. Outside of the field it goes on as if the
// letter ended at its border.
fn inside(cell: vec4f, point: vec2f) -> f32 {
    let room = cell.zw - 0.5;
    let known = clamp(point, -room, room);
    let size = vec2f(textureDimensions(field));
    let uv = cell.xy + vec2f(known.x, -known.y) / size;
    return textureSampleLevel(field, between, uv, 0.0).r - length(point - known);
}

// 1 where nothing covers the letter.
fn uncovered(glyph: Glyph, point: vec2f, foot: f32) -> f32 {
    if glyph.above.y == 0.0 {
        return 1.0;
    }
    let low = smoothstep(glyph.window.xy - COVER_EDGE, glyph.window.xy + COVER_EDGE, point);
    let high = smoothstep(-glyph.window.zw - COVER_EDGE, -glyph.window.zw + COVER_EDGE, -point);
    var seen = low.x * low.y * high.x * high.y;
    let cut = glyph.torn.w;
    if cut > 0.0 {
        // 0 in the middle of a strip, 1 between two of them.
        let away = abs(fract((point.y + glyph.above.x) / STRIP) - 0.5) * 2.0;
        let soft = 1.5 * foot / STRIP;
        seen *= 1.0 - smoothstep(1.0 - cut - soft, 1.0 - cut + soft, away + soft * (2.0 * cut - 1.0));
    }
    return seen;
}

// How much of a pixel is inside the letter and how much is on the line along its edge.
fn ink(glyph: Glyph, at: vec2f, foot: f32) -> vec2f {
    let here = letter_at(glyph.now, at);
    let way = letter_at(glyph.before, at) - here;
    let blur = glyph.view.y;
    let samples = u32(glyph.view.w);
    if samples <= 1u {
        let soft = max(foot * 0.7, blur);
        let distance = inside(glyph.cell, here);
        let line = glyph.view.z - abs(distance);
        return smoothstep(vec2f(-soft), vec2f(soft), vec2f(distance, line))
            * uncovered(glyph, here, foot);
    }
    // Along the way since the shutter opened and all over the blurred disc. Every sample is as
    // soft as the gap to the next one, so that they do not show.
    let gap = length(way) / f32(samples);
    let soft = max(max(foot * 0.7, gap * 0.6), blur * 0.5);

    // Most pixels are far from every edge. The distance at the middle of the way says so for all
    // samples at once, because it cannot change faster than the way is long.
    let middle = inside(glyph.cell, here + way * 0.5);
    let room = length(way) * 0.5 + blur + soft + glyph.view.z;
    if middle < -room {
        return vec2f(0.0);
    }
    if middle > room && glyph.above.y == 0.0 {
        return vec2f(1.0, 0.0);
    }

    var sum = vec2f(0.0);
    for (var i = 0u; i < samples; i++) {
        let part = (f32(i) + 0.5) / f32(samples);
        let radius = blur * sqrt(fract(f32(i) * 0.618034 + 0.5));
        let turn = f32(i) * 2.399963;
        let point = here + way * part + radius * vec2f(cos(turn), sin(turn));
        let distance = inside(glyph.cell, point);
        let line = glyph.view.z - abs(distance);
        sum += smoothstep(vec2f(-soft), vec2f(soft), vec2f(distance, line))
            * uncovered(glyph, point, foot);
    }
    return sum / f32(samples);
}

fn scramble(value: u32) -> u32 {
    let state = value * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

// How far aside the slice of the picture at this height is torn.
fn tear(glyph: Glyph, height: f32) -> f32 {
    if glyph.torn.y <= 0.0 {
        return 0.0;
    }
    let number = scramble(bitcast<u32>(glyph.torn.z));
    let shift = f32(number & 255u) / 256.0;
    let slice = u32(floor(height / SLICE + shift) + 4096.0);
    let random = scramble(slice ^ number);
    // Two of three slices stay where they are.
    if random % 3u != 0u {
        return 0.0;
    }
    return (f32((random >> 8u) & 65535u) / 32767.5 - 1.0) * glyph.torn.y;
}

// The light around a letter, or around its line when it is empty. The strongest one counts at
// every point, so letters next to each other glow as one shape.
@fragment
fn light(corner: Corner) -> @location(0) vec4f {
    let glyph = glyphs[corner.index];
    var at = canvas(corner.position);
    at.x -= tear(glyph, at.y);
    let point = (letter_at(glyph.now, at) + letter_at(glyph.before, at)) * 0.5;
    let distance = inside(glyph.cell, point);
    let edge = mix(-abs(distance), distance, glyph.fill.a);
    let near = clamp(1.0 + edge / REACH, 0.0, 1.0);
    // The light belongs to the nearest place of the letter: it is there when that is uncovered,
    // and nothing jumps when a cover is gone.
    let ink = glyph.cell.zw - REACH - 1.0;
    let seen = uncovered(glyph, clamp(point, -ink, ink), 2.0) * glyph.view.x;
    let strength = near * near * near * glyph.glow.a * seen;
    return vec4f(glyph.glow.rgb * strength, strength);
}

@fragment
fn letter(corner: Corner) -> @location(0) vec4f {
    let glyph = glyphs[corner.index];
    var at = canvas(corner.position);
    // The size of a pixel on the letter.
    let here = letter_at(glyph.now, at);
    let foot = max(length(dpdx(here)), length(dpdy(here)));
    at.x -= tear(glyph, at.y);

    let split = vec2f(glyph.torn.x, 0.0);
    let green = ink(glyph, at, foot);
    var red = green;
    var blue = green;
    if split.x != 0.0 {
        red = ink(glyph, at + split, foot);
        blue = ink(glyph, at - split, foot);
    }
    let line = vec3f(red.y, green.y, blue.y) * glyph.outline.a;
    let fill = vec3f(red.x, green.x, blue.x) * glyph.fill.a * (1.0 - line);
    let cover = fill + line;
    let colour = glyph.fill.rgb * fill + glyph.outline.rgb * line;
    return vec4f(colour, max(cover.r, max(cover.g, cover.b))) * glyph.view.x;
}
