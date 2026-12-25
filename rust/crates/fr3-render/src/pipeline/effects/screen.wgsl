// Boost blur: MODULATE2X of the copied picture with the colour; the copy has no alpha channel.
@fragment
fn blur_fs(in: Textured) -> @location(0) vec4<f32> {
    let c = saturate(textureSampleLevel(t0, s0, in.uv, 0.0).rgb * in.colour.rgb * 2.0);
    return vec4<f32>(c, in.colour.a);
}
