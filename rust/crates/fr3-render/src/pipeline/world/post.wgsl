// Four taps about each pixel, each times register 0.z, added up; the sum stays at 1 after every tap. 0.xy: distance of
// the taps in texture coordinates, 0.w: alpha of the result, which weighs the old picture on the way up.

fn tap(uv: vec2<f32>, x: f32, y: f32) -> vec4<f32> {
    return textureSampleLevel(t0, s0, uv + vec2<f32>(x, y) * k.c[0].xy, 0.0) * k.c[0].z;
}

@fragment
fn gather_fs(in: Textured) -> @location(0) vec4<f32> {
    var c = tap(in.uv, -1.0, -1.0);
    c = min(c + tap(in.uv, 1.0, -1.0), vec4<f32>(1.0));
    c = min(c + tap(in.uv, -1.0, 1.0), vec4<f32>(1.0));
    c = min(c + tap(in.uv, 1.0, 1.0), vec4<f32>(1.0));
    return vec4<f32>(c.rgb, k.c[0].w);
}

@fragment
fn gather_alpha_fs(in: Textured) -> @location(0) vec4<f32> {
    var c = tap(in.uv, -1.0, -1.0).a;
    c = min(c + tap(in.uv, 1.0, -1.0).a, 1.0);
    c = min(c + tap(in.uv, -1.0, 1.0).a, 1.0);
    c = min(c + tap(in.uv, 1.0, 1.0).a, 1.0);
    return vec4<f32>(c, c, c, k.c[0].w);
}
