// Backgrounds that are drawn anew for every picture. They follow the band: `way` grows faster the
// fuller it sounds, and a hit of a drum starts something that runs out by itself. In silence they
// go on calmly. As the loops, everything is in the numbers of the files, not in linear light.

struct Live {
    // The size of the picture in points.
    size: vec2f,
    // Which of the drawings.
    which: u32,
    // Beats since it began, faster when the band sounds full.
    way: f32,
    // How strong the low, the middle and the high tones are, and all of them.
    bands: vec4f,
    // The light around the letters, the second colour, the letters themselves.
    light: vec4f,
    second: vec4f,
    letters: vec4f,
    // The last hits: seconds since the bass drum and its strength, the same for the snare.
    hits: array<vec4f, 4>,
    // How full the band sounded in the last seconds.
    mood: f32,
}

@group(0) @binding(0) var<uniform> live: Live;

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) strength: f32,
}

@vertex
fn whole(@builtin(vertex_index) index: u32, @location(0) strength: f32) -> Corner {
    let at = vec2f(f32(index & 1u) * 2.0, f32(index >> 1u) * 2.0);
    return Corner(vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), at, strength);
}

const TURN: f32 = 6.2831853;

// Numbers from 0 to 1 that look like chance and are the same every time.
fn chance(at: vec2f) -> f32 {
    var p = fract(at * vec2f(0.1031, 0.1030));
    p += dot(p, p.yx + 33.33);
    return fract((p.x + p.y) * p.x);
}

fn chances(at: vec2f) -> vec2f {
    var p = fract(vec3f(at.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yzx + 33.33);
    return fract((p.xx + p.yz) * p.zy);
}

fn hills(at: vec2f) -> f32 {
    let cell = floor(at);
    let in_it = fract(at);
    let soft = in_it * in_it * (3.0 - 2.0 * in_it);
    let low = mix(chance(cell), chance(cell + vec2f(1.0, 0.0)), soft.x);
    let high = mix(chance(cell + vec2f(0.0, 1.0)), chance(cell + vec2f(1.0, 1.0)), soft.x);
    return mix(low, high, soft.y);
}

fn clouds(at: vec2f) -> f32 {
    let turned = mat2x2f(0.8, 0.6, -0.6, 0.8);
    var p = at;
    var sum = hills(p) * 0.55;
    p = turned * p * 2.03;
    sum += hills(p) * 0.28;
    p = turned * p * 2.01;
    return sum + hills(p) * 0.17;
}

// What is left of the last hits, each of them gone after about so many seconds.
fn kick(lasts: f32) -> f32 {
    var most = 0.0;
    for (var i = 0; i < 4; i++) {
        most = max(most, live.hits[i].y * exp(-live.hits[i].x / lasts));
    }
    return most;
}

fn snare(lasts: f32) -> f32 {
    var most = 0.0;
    for (var i = 0; i < 4; i++) {
        most = max(most, live.hits[i].w * exp(-live.hits[i].z / lasts));
    }
    return most;
}

fn hump(x: f32) -> f32 {
    return exp(-x * x);
}

// Curtains of light with a clear lower edge that fade upwards.
fn aurora(p: vec2f) -> vec3f {
    var sum = vec3f(0.0);
    for (var i = 0; i < 3; i++) {
        let n = f32(i);
        let x = p.x * (0.75 + 0.3 * n) + n * 7.3;
        let bend = clouds(vec2f(x * 0.9 + live.way * 0.03, live.way * 0.045 + n * 3.1));
        let height = p.y + 0.42 - 0.19 * n - (bend - 0.5) * 0.75;
        let folds = hills(vec2f(x * 7.0 + bend * 9.0, live.way * 0.09 + n * 5.0));
        let threads = hills(vec2f(x * 46.0 + bend * 40.0, live.way * 0.15));
        let up = max(height, 0.0) * (3.4 - 1.3 * live.mood) * (1.5 - 0.8 * folds);
        let body = smoothstep(-0.05, 0.03, height) * exp(-up);
        let bright = body * (0.25 + 0.95 * folds * folds) * (0.72 + 0.28 * threads);
        let colour = mix(live.light.rgb, live.second.rgb, smoothstep(0.02, 0.5, height + 0.08 * n));
        sum += colour * bright * (1.0 - 0.22 * n);
    }
    return sum * (0.62 + 0.55 * live.mood + 0.3 * kick(0.4));
}

// Sheets of silk, one over the other: a bright edge, and a soft shadow behind it.
fn waves(p: vec2f) -> vec3f {
    var sum = vec3f(0.0);
    let high = 0.10 + 0.07 * live.mood + 0.05 * live.bands.x;
    for (var i = 0; i < 6; i++) {
        let n = f32(i);
        let go = live.way * (0.16 + 0.03 * n);
        let slow = sin(p.x * (1.1 + 0.17 * n) + go + n * 1.9);
        let quick = sin(p.x * (2.3 - 0.21 * n) - go * 1.3 + n * 4.1);
        let edge = 0.42 - 0.17 * n + high * (slow + 0.55 * quick);
        let under = edge - p.y;
        let line = 0.0022 / (abs(under) + 0.0035);
        let cloth = smoothstep(0.0, 0.012, under) * exp(-under * (5.5 - 1.5 * live.mood));
        let shine = 0.55 + 0.45 * sin(p.x * 1.7 + go * 2.0 + n * 2.3);
        let colour = mix(live.light.rgb, live.second.rgb, 0.5 + 0.5 * sin(n * 1.3 + p.x * 0.9));
        sum += colour * (cloth * 0.42 * (0.4 + 0.6 * shine) + min(line, 0.6) * shine * 0.55);
    }
    return sum * (0.7 + 0.35 * live.mood + 0.25 * kick(0.3));
}

// Dust in a beam of light: large blurred points in front, small sharp ones far away.
fn stars(p: vec2f) -> vec3f {
    let haze = clouds(p * 1.3 + vec2f(live.way * 0.03, -live.way * 0.02));
    var sum = live.light.rgb * haze * haze * (0.16 + 0.12 * live.mood);
    for (var i = 0; i < 5; i++) {
        let n = f32(i);
        let scale = 15.0 / (1.0 + n * 0.85);
        let drift = vec2f(0.035 * sin(n * 2.1), -0.03 - 0.014 * n) * live.way;
        let q = (p + drift) * scale + n * 17.0;
        let cell = floor(q);
        let who = chances(cell + n * 31.0);
        let in_it = fract(q) - 0.5;
        // The small ones have more room in their cell.
        let away = length(in_it - (who - 0.5) * mix(0.85, 0.45, n / 4.0));
        let large = mix(0.05, 0.19, n / 4.0) * (0.5 + 0.5 * who.y);
        let blur = mix(0.03, 0.10, n / 4.0);
        let disc = 1.0 - smoothstep(large - blur, large + blur, away);
        // Nothing of it may be left at the edge of the cell.
        let edge = max(abs(in_it.x), abs(in_it.y));
        let glow = hump(away / (large * 2.0)) * 0.3 * (1.0 - smoothstep(0.30, 0.49, edge));
        let other = chance(cell * 1.7 + n);
        let twinkle = 0.5 + 0.5 * sin(live.way * (0.5 + 1.1 * who.x) + other * TURN);
        // Some of them answer the cymbals.
        let spark = step(0.7, other) * (live.bands.z * 0.8 + snare(0.18) * 0.9);
        let there = step(0.35, who.x) * mix(0.95, 0.20, n / 4.0);
        let colour = mix(mix(live.light.rgb, live.second.rgb, who.y), live.letters.rgb, 0.35 * other);
        sum += colour * (disc + glow) * there * (0.22 + 0.62 * twinkle * twinkle + spark);
    }
    return sum;
}

// A wall of points: every beat of the bass drum runs through it from the middle.
fn rings(p: vec2f) -> vec3f {
    let grid = 26.0;
    let cell = floor(p * grid) + 0.5;
    let middle = cell / grid;
    let away = length(middle);
    let swell = clouds(middle * 2.1 + vec2f(live.way * 0.12, live.way * 0.07));
    var bright = 0.10 + 0.55 * smoothstep(0.38, 0.72, swell) * (0.55 + 0.7 * live.mood);
    var front = 0.0;
    for (var i = 0; i < 4; i++) {
        let hit = live.hits[i];
        let gone = away - hit.x * 1.45;
        // A sharp front and a tail behind it.
        let ring = select(exp(gone * 5.5), hump(gone / 0.035), gone > 0.0);
        front += hit.y * ring * exp(-hit.x * 1.5);
    }
    let flash = step(0.86, chance(cell + floor(live.way))) * snare(0.2);
    bright += front + flash * 0.9;
    let point = length(p * grid - cell);
    let size = 0.10 + 0.30 * clamp(bright, 0.0, 1.0);
    let dot_ = 1.0 - smoothstep(size - 0.07, size + 0.07, point);
    let colour = mix(live.light.rgb, live.second.rgb, clamp(away * 0.9 + 0.35 * flash, 0.0, 1.0));
    let hot = mix(colour, live.letters.rgb, clamp(front - 0.45, 0.0, 0.7));
    let mist = colour * (0.10 * front + 0.05 * swell);
    return hot * dot_ * min(bright, 1.25) + mist;
}

// Beams of a stage from above, in the smoke.
fn rays(p: vec2f) -> vec3f {
    let smoke = clouds(p * 2.2 + vec2f(live.way * 0.10, -live.way * 0.05));
    var sum = mix(live.light.rgb, live.second.rgb, 0.4) * smoke * smoke * 0.20;
    for (var i = 0; i < 5; i++) {
        let n = f32(i) - 2.0;
        let from_ = p - vec2f(n * 0.44, 0.60);
        let far = length(from_);
        let angle = atan2(from_.x, -from_.y);
        for (var k = 0; k < 2; k++) {
            let side = f32(k) * 2.0 - 1.0;
            let swing = sin(live.way * 0.19 + n * 1.3 + f32(k) * 2.0);
            let aim = side * (0.16 + 0.20 * live.mood) + 0.42 * swing - n * 0.05;
            let off = (angle - aim) / (0.052 + 0.030 * live.bands.x);
            let beam = hump(off) + 0.30 * hump(off * 0.30);
            let falls = exp(-far * 1.0) * (0.45 + 1.0 * smoke);
            let turn = 0.5 + 0.5 * sin(live.way * 0.39 + n * 2.4 + side);
            let colour = mix(live.light.rgb, live.second.rgb, f32(k) * 0.75 + 0.12 * abs(n));
            let core = mix(colour, live.letters.rgb, 0.45 * hump(off * 1.8) * exp(-far * 2.0));
            sum += core * beam * falls * (0.30 + 0.55 * turn);
        }
    }
    return sum * (0.62 + 0.55 * live.mood + 0.45 * kick(0.22) + 0.55 * snare(0.16));
}

// Straight ahead through the stars.
fn flight(p: vec2f) -> vec3f {
    let away = length(p) + 1e-4;
    let angle = atan2(p.y, p.x) / TURN + 0.5;
    let mist = clouds(p / away * 1.4 + away * 1.5 - live.way * 0.12);
    let deep = mix(live.light.rgb, live.second.rgb, smoothstep(0.1, 0.9, away));
    var sum = deep * mist * mist * (0.20 + 0.22 * kick(0.25)) * smoothstep(0.0, 0.7, away);
    for (var i = 0; i < 4; i++) {
        let n = f32(i);
        let lanes = 46.0 + 22.0 * n;
        let lane = floor(angle * lanes);
        let who = chances(vec2f(lane, n * 13.0 + 1.0));
        // From far away to right beside us: the nearer, the faster it goes by.
        let near = fract(who.x + live.way * (0.10 + 0.09 * who.y));
        let head = 0.10 + 1.15 * near * near;
        let long = (head - 0.08) * (0.20 + 0.36 * live.mood) + 0.004;
        let along = (away - head + long) / long;
        let trail = clamp(along, 0.0, 1.0) * (1.0 - smoothstep(1.0, 1.0 + 0.004 / long, along));
        let across = abs(fract(angle * lanes) - 0.5 - (who.y - 0.5) * 0.5) / lanes * TURN * away;
        let thin = 0.0010 + 0.0036 * near * near;
        let line = hump(across / thin);
        let colour = mix(live.light.rgb, live.second.rgb, step(0.55, who.y));
        let hot = mix(colour, live.letters.rgb, 0.55 * smoothstep(0.7, 1.0, along));
        sum += hot * trail * trail * line * smoothstep(0.02, 0.35, near);
    }
    return sum * (0.95 + 0.35 * live.mood + 0.6 * snare(0.2));
}

fn drawn(p: vec2f) -> vec3f {
    switch live.which {
        case 0u: { return aurora(p); }
        case 1u: { return waves(p); }
        case 2u: { return stars(p); }
        case 3u: { return rings(p); }
        case 4u: { return rays(p); }
        default: { return flight(p); }
    }
}

@fragment
fn lit(in: Corner) -> @location(0) vec4f {
    let p = vec2f((in.at.x - 0.5) * live.size.x / live.size.y, 0.5 - in.at.y);
    let light = max(drawn(p), vec3f(0.0));
    // What is too bright gets whiter, not flat.
    let most = max(light.r, max(light.g, light.b));
    let held = light / max(1.0, most) + max(most - 1.0, 0.0) * 0.25;
    // So little of chance that no steps can be seen in a soft light.
    let spread = fract(52.9829189 * fract(dot(in.position.xy, vec2f(0.06711056, 0.00583715))));
    return vec4f(clamp(held, vec3f(0.0), vec3f(1.0)) * in.strength + (spread - 0.5) / 255.0, 1.0);
}
