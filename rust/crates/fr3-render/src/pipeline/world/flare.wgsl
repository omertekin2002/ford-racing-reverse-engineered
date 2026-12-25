// Flares (0x445c10). 0: colour R, G, B, A 0..255. 1: centre in pixels, half size, dot(direction, forward) <= 0.
// 2: 0 sun, 1 lamp (directional, fading), 2 reflection in the lens; depth; slot. Stage 1: the counts of the last frame.

@vertex
fn flare_vs(@location(0) p: vec4<f32>, @location(1) bgra: vec4<f32>, @location(2) uv: vec2<f32>) -> Textured {
    let count = textureLoad(t1, vec2<i32>(i32(k.c[2].z), 0), 0) * 255.0;
    let pixels = round(count.r) + round(count.g) * 256.0;
    let total = max(round(count.b) + round(count.a) * 256.0, 1.0);
    let visible = saturate(pixels / total);
    // Every product is cut to a byte.
    var a = trunc(k.c[0].w * visible);
    var rgb = k.c[0].rgb;
    var half = k.c[1].z;
    var corner = (uv * 2.0 - 1.0) * half;
    if k.c[2].x == 0.0 {
        rgb = trunc(rgb * a / 255.0);
    } else if k.c[2].x == 2.0 {
        rgb = trunc(rgb * visible);
        a = 255.0;
    } else {
        let d2 = k.c[1].w * k.c[1].w;
        let d4 = d2 * d2;
        half = half * d4;
        a = trunc(a * d4 * visible);
        rgb = trunc(rgb * a / 255.0);
        let s = sin(d4 * 3.0);
        let c = cos(d4 * 3.0);
        let wide = half * (c + s);
        let slim = half * (c - s);
        // Corners in turn: (-slim, -wide), (wide, -slim), (slim, wide), (-wide, slim).
        if uv.x == 0.0 && uv.y == 0.0 {
            corner = vec2<f32>(-slim, -wide);
        } else if uv.y == 0.0 {
            corner = vec2<f32>(wide, -slim);
        } else if uv.x == 1.0 {
            corner = vec2<f32>(slim, wide);
        } else {
            corner = vec2<f32>(-wide, slim);
        }
        let near = clamp((0.997 - k.c[2].y) * 50.0, 0.0, 1.0);
        rgb = trunc(rgb * near);
        a = trunc(a * near);
    }
    var position = vec4<f32>(k.c[1].xy + corner, 0.0, 1.0);
    if visible <= 0.0 {
        position = vec4<f32>(-10.0, -10.0, 0.0, 1.0);
    }
    return Textured(screen_position(position), vec4<f32>(rgb, a) / 255.0, uv);
}
