// Small stars with four points.

override CANVAS_WIDTH: f32;
override CANVAS_HEIGHT: f32;

struct Spark {
    @location(0) centre: vec2f,
    @location(1) size: f32,
    @location(2) strength: f32,
    @location(3) colour: vec4f,
}

struct Corner {
    @builtin(position) position: vec4f,
    @location(0) place: vec2f,
    @location(1) @interpolate(flat) colour: vec4f,
}

@vertex
fn corner(@builtin(vertex_index) vertex: u32, spark: Spark) -> Corner {
    let side = vec2f(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    let turn = spark.colour.a * 6.2831853;
    let turned = vec2f(
        side.x * cos(turn) - side.y * sin(turn),
        side.x * sin(turn) + side.y * cos(turn),
    );
    let at = spark.centre + turned * spark.size;
    var corner: Corner;
    corner.position = vec4f(at / (vec2f(CANVAS_WIDTH, CANVAS_HEIGHT) * 0.5), 0.0, 1.0);
    corner.place = side;
    corner.colour = vec4f(spark.colour.rgb, spark.strength);
    return corner;
}

@fragment
fn star(corner: Corner) -> @location(0) vec4f {
    let away = abs(corner.place);
    let rest = max(1.0 - away, vec2f(0.0));
    // Two thin rays and a round middle.
    let rays = rest.x * rest.x * exp(-away.y * 34.0) + rest.y * rest.y * exp(-away.x * 34.0);
    let round = max(1.0 - length(corner.place), 0.0);
    let light = min((rays + pow(round, 7.0) * 1.5) * corner.colour.a, 1.0);
    return vec4f(corner.colour.rgb * light, light);
}
