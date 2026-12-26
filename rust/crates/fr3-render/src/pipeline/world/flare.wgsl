// Flares (0x445c10). 0: colour R, G, B, A 0..255. 1: a lamp's share by its angle and by its distance.
// 2: 0 sun, 1 lamp (directional, fading), 2 reflection in the lens; -; slot. Stage 1: the counts of the last frame.

@vertex
fn flare_vs(@location(0) p: vec4<f32>, @location(1) bgra: vec4<f32>, @location(2) uv: vec2<f32>) -> Textured {
    let count = textureLoad(t1, vec2<i32>(i32(k.c[2].z), 0), 0) * 255.0;
    let pixels = round(count.r) + round(count.g) * 256.0;
    let total = max(round(count.b) + round(count.a) * 256.0, 1.0);
    let visible = saturate(pixels / total);
    // Every product is cut to a byte.
    var a = trunc(k.c[0].w * visible);
    var rgb = k.c[0].rgb;
    if k.c[2].x == 0.0 {
        rgb = trunc(rgb * a / 255.0);
    } else if k.c[2].x == 2.0 {
        rgb = trunc(rgb * visible);
        a = 255.0;
    } else {
        a = trunc(a * k.c[1].x * visible);
        rgb = trunc(rgb * a / 255.0);
        rgb = trunc(rgb * k.c[1].y);
        a = trunc(a * k.c[1].y);
    }
    var position = p;
    if visible <= 0.0 {
        position = vec4<f32>(-10.0, -10.0, 0.0, 1.0);
    }
    // Without a Z test nothing is cut at the near plane: a lamp close by has a depth below 0.
    position.z = 0.0;
    return Textured(screen_position(position), vec4<f32>(rgb, a) / 255.0, uv);
}
