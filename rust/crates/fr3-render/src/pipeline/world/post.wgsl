// Four taps about each pixel, each times register 0.z, added up; the sum stays at 1 after every tap. 0.xy: distance of
// the taps in texture coordinates, 0.w: alpha of the result, which weighs the old picture on the way up.

struct Taps {
    @builtin(position) position: vec4<f32>,
    @location(0) upper: vec4<f32>,
    @location(1) lower: vec4<f32>,
}

// 0x44d740: each corner has the places of its four taps. They lie between two texels, where the way of rounding shows.
@vertex
fn gather_vs(@location(0) p: vec4<f32>, @location(1) bgra: vec4<f32>, @location(2) uv: vec2<f32>) -> Taps {
    let near = uv - k.c[0].xy;
    let far = uv + k.c[0].xy;
    return Taps(screen_position(p), vec4<f32>(near.x, near.y, far.x, near.y), vec4<f32>(near.x, far.y, far.x, far.y));
}

fn tap(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(t0, s0, uv, 0.0) * k.c[0].z;
}

@fragment
fn gather_fs(in: Taps) -> @location(0) vec4<f32> {
    var c = tap(in.upper.xy);
    c = min(c + tap(in.upper.zw), vec4<f32>(1.0));
    c = min(c + tap(in.lower.xy), vec4<f32>(1.0));
    c = min(c + tap(in.lower.zw), vec4<f32>(1.0));
    return vec4<f32>(c.rgb, k.c[0].w);
}

@fragment
fn gather_alpha_fs(in: Taps) -> @location(0) vec4<f32> {
    var c = tap(in.upper.xy).a;
    c = min(c + tap(in.upper.zw).a, 1.0);
    c = min(c + tap(in.lower.xy).a, 1.0);
    c = min(c + tap(in.lower.zw).a, 1.0);
    return vec4<f32>(c, c, c, k.c[0].w);
}
