// Shared by every shader module of the pipeline: constants, stages, alpha test, fog, vertices in pixels.

struct Constants {
    c: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var<uniform> k: Constants;
@group(1) @binding(0) var t0: texture_2d<f32>;
@group(1) @binding(1) var s0: sampler;
@group(1) @binding(2) var t1: texture_2d<f32>;
@group(1) @binding(3) var s1: sampler;
@group(1) @binding(4) var t2: texture_2d<f32>;
@group(1) @binding(5) var s2: sampler;

// Stage 0 with its LOD bias.
fn sample0(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleBias(t0, s0, uv, k.c[18].z);
}

// ALPHATESTENABLE, GREATEREQUAL. A reference below 0 switches the test off.
fn alpha_test(alpha: f32) {
    if alpha < k.c[18].x {
        discard;
    }
}

// Fixed-function fog behind the pixel shader: `fog` 1 is clear. Off unless Constants::fog was called.
fn fogged(colour: vec4<f32>, fog: f32) -> vec4<f32> {
    let clear = saturate(colour);
    if k.c[18].y == 0.0 {
        return clear;
    }
    return vec4<f32>(mix(k.c[19].rgb, clear.rgb, saturate(fog)), clear.a);
}

// Position in Direct3D 9 pixels (centres at whole numbers) to clip space; register 20 holds width, height, left and top of the viewport. In these steps, which leave
// a corner that is off by the least bit where the original's picture has it.
fn screen_position(p: vec4<f32>) -> vec4<f32> {
    let size = k.c[20].xy;
    let shift = (1.0 - 2.0 * k.c[20].zw - size) / size;
    let scale = 2.0 / size;
    return vec4<f32>(p.x * scale.x + shift.x, -(p.y * scale.y + shift.y), p.z, 1.0) / p.w;
}

struct Textured {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    @location(1) uv: vec2<f32>,
}

// Screen vertices; the colour is stored as ARGB, so its bytes arrive as B, G, R, A.
@vertex
fn screen_vs(@location(0) p: vec4<f32>, @location(1) bgra: vec4<f32>, @location(2) uv: vec2<f32>) -> Textured {
    return Textured(screen_position(p), bgra.zyxw, uv);
}

// World vertices through the transforms of Direct3D: registers 7..10 world and view, 3..6 projection (columns). One after the other, as the original's picture has them.
@vertex
fn world_vs(@location(0) p: vec3<f32>, @location(1) bgra: vec4<f32>, @location(2) uv: vec2<f32>) -> Textured {
    let v = vec4<f32>(p, 1.0);
    let e = vec4<f32>(dot(v, k.c[7]), dot(v, k.c[8]), dot(v, k.c[9]), dot(v, k.c[10]));
    let o = vec4<f32>(dot(e, k.c[3]), dot(e, k.c[4]), dot(e, k.c[5]), dot(e, k.c[6]));
    return Textured(placed(o), bgra.zyxw, uv);
}

// Half a pixel to the right and down (register 22). Direct3D does that behind the shader; in one step with the matrix the position would be rounded in another way.
fn placed(o: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(o.xy + k.c[22].xy * o.w, o.zw);
}

// m4x4 oPos, v0, c3
fn project(p: vec3<f32>) -> vec4<f32> {
    let v = vec4<f32>(p, 1.0);
    return placed(vec4<f32>(dot(v, k.c[3]), dot(v, k.c[4]), dot(v, k.c[5]), dot(v, k.c[6])));
}

// Texture times colour.
@fragment
fn texture_fs(in: Textured) -> @location(0) vec4<f32> {
    let c = sample0(in.uv) * in.colour;
    alpha_test(c.a);
    return c;
}

@fragment
fn colour_fs(in: Textured) -> @location(0) vec4<f32> {
    return in.colour;
}

struct Present {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn present_vs(@builtin(vertex_index) i: u32) -> Present {
    let p = vec2<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return Present(vec4<f32>(p, 0.0, 1.0), vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5));
}

@fragment
fn present_fs(in: Present) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(t0, s0, in.uv, 0.0).rgb, 1.0);
}

// The window converts linear to sRGB: hand it the value that comes out as the stored one.
@fragment
fn present_srgb_fs(in: Present) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(t0, s0, in.uv, 0.0).rgb;
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return vec4<f32>(select(high, low, c <= vec3<f32>(0.04045)), 1.0);
}
