// Counts the pixels of a quad that pass the Z test (0x447790). One pixel of the target for each flare: red + 256 green
// is the number of visible pixels, blue + 256 alpha the number of all pixels of the quad.

@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var passes: sampler_comparison;

struct Probe {
    @builtin(position) position: vec4<f32>,
    // First pixel and depth.
    @location(0) @interpolate(flat) first: vec3<f32>,
    // Columns and rows.
    @location(1) @interpolate(flat) size: vec2<f32>,
    // Blue and alpha of the result.
    @location(2) @interpolate(flat) total: vec2<f32>,
}

@vertex
fn probe_vs(@location(0) p: vec4<f32>, @location(1) colour: vec4<f32>, @location(2) size: vec2<f32>) -> Probe {
    return Probe(vec4<f32>(p.w * 2.0 - 1.0, 1.0 - colour.x * 2.0, 0.0, 1.0), p.xyz, size, colour.yz);
}

@fragment
fn probe_fs(in: Probe) -> @location(0) vec4<f32> {
    let target_size = vec2<f32>(textureDimensions(depth));
    let count = vec2<i32>(in.size);
    var visible = 0.0;
    // A lamp less than 1.5 m behind the near plane: its quad lies outside the depth range and is clipped away (the attract demo, `race_pictures.rs`).
    let clipped = in.first.z < 0.0 || in.first.z > 1.0;
    for (var y = 0; y < count.y && !clipped; y++) {
        for (var x = 0; x < count.x; x++) {
            let at = in.first.xy + vec2<f32>(f32(x), f32(y));
            visible += textureSampleCompareLevel(depth, passes, (at + 0.5) / target_size, in.first.z);
        }
    }
    let v = round(visible);
    return vec4<f32>(vec2<f32>(v % 256.0, floor(v / 256.0)) / 255.0, in.total);
}
