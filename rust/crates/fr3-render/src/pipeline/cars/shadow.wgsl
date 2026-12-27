// The shadow pictures of cars and their drawing on the ground: game/VSHADERS/SHADOW/shadow.vso and shad_1t.vso with the
// fixed-function stages behind them. Registers as in the original: 2 fog, 3..6 to clip space, 7..9 to view space, 12 the
// light in the car's axes, 14 factors, 24..26 projection onto the shadow picture. 0: tap distance and factor of the blur.

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) uv: vec2<f32>,
}

struct Caster {
    @builtin(position) position: vec4<f32>,
    @location(0) alpha: f32,
    @location(1) uv: vec2<f32>,
}

// shadow.vso: the car is pressed flat along the light.
@vertex
fn caster_vs(in: Vertex) -> Caster {
    let flat = in.position + k.c[12].xyz * in.position.y;
    let v = vec4<f32>(flat.x * k.c[14].x, 0.0, flat.z * k.c[14].x, 1.0);
    let r = vec4<f32>(dot(k.c[7], v), dot(k.c[8], v), dot(k.c[9], v), dot(k.c[10], v));
    let p = vec4<f32>(dot(k.c[3], r), dot(k.c[4], r), dot(k.c[5], r), dot(k.c[6], r));
    return Caster(placed(p), saturate(k.c[14].w), in.uv);
}

@fragment
fn solid_fs(in: Caster) -> @location(0) vec4<f32> {
    return vec4<f32>(in.alpha);
}

@fragment
fn textured_fs(in: Caster) -> @location(0) vec4<f32> {
    return sample0(in.uv) * in.alpha;
}

struct Taps {
    @builtin(position) position: vec4<f32>,
    @location(0) upper: vec4<f32>,
    @location(1) lower: vec4<f32>,
}

// Each corner has the places of its four taps: they lie between two texels, where the way of rounding shows.
@vertex
fn blur_vs(@location(0) p: vec4<f32>, @location(1) bgra: vec4<f32>, @location(2) uv: vec2<f32>) -> Taps {
    let near = uv - k.c[0].xy;
    let far = uv + k.c[0].xy;
    return Taps(screen_position(p), vec4<f32>(near.x, near.y, far.x, near.y), vec4<f32>(near.x, far.y, far.x, far.y));
}

fn tap(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(t0, s0, uv, 0.0).a * k.c[0].z;
}

// Four taps, added up; the sum stays at 1 after every one.
@fragment
fn blur_fs(in: Taps) -> @location(0) vec4<f32> {
    var a = tap(in.upper.xy);
    a = min(a + tap(in.upper.zw), 1.0);
    a = min(a + tap(in.lower.xy), 1.0);
    a = min(a + tap(in.lower.zw), 1.0);
    return vec4<f32>(0.0, 0.0, 0.0, a);
}

struct Ground {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec3<f32>,
    @location(1) fog: f32,
}

// shad_1t.vso
@vertex
fn ground_vs(in: Vertex) -> Ground {
    let p = project(in.position);
    let v = vec4<f32>(in.position, 1.0);
    let r = vec4<f32>(dot(k.c[7], v), dot(k.c[8], v), dot(k.c[9], v), 1.0);
    let uv = vec3<f32>(dot(k.c[24], r), dot(k.c[25], r), dot(k.c[26], r));
    return Ground(p, uv, max(p.z * k.c[2].x + k.c[2].y, k.c[2].w));
}

// Colour of the vertex (black), alpha of texture times vertex; coordinates divided for each pixel.
@fragment
fn ground_fs(in: Ground) -> @location(0) vec4<f32> {
    let a = textureSampleLevel(t0, s0, in.uv.xy / in.uv.z, 0.0).a * k.c[14].y;
    alpha_test(a);
    return fogged(vec4<f32>(k.c[14].xxx, a), in.fog);
}
