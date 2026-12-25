// Counts the pixels of a quad that pass the Z test (0x447790). One pixel of the target for each flare: red + 256 green
// is the number of visible pixels, blue + 256 alpha the number of all pixels of the quad.

@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var passes: sampler_comparison;

struct Probe {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) centre: vec3<f32>,
    @location(1) @interpolate(flat) half: vec2<f32>,
}

@vertex
fn probe_vs(@location(0) p: vec4<f32>, @location(1) corner: vec4<f32>, @location(2) half: vec2<f32>) -> Probe {
    return Probe(vec4<f32>(p.w * 2.0 - 1.0, 1.0 - corner.x * 2.0, 0.0, 1.0), p.xyz, half);
}

@fragment
fn probe_fs(in: Probe) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth));
    // Direct3D 9 covers the pixels from ceil(left) up to ceil(right) - 1.
    let first = ceil(in.centre.xy - in.half);
    let count = vec2<i32>(ceil(in.centre.xy + in.half) - first);
    var visible = 0.0;
    // A lamp less than 1.5 m behind the near plane: its quad lies outside the depth range and is clipped away.
    let clipped = in.centre.z < 0.0 || in.centre.z > 1.0;
    for (var y = 0; y < min(count.y, 96) && !clipped; y++) {
        for (var x = 0; x < min(count.x, 96); x++) {
            let at = first + vec2<f32>(f32(x), f32(y));
            if all(at >= vec2<f32>(0.0)) && all(at < size) {
                visible += textureSampleCompareLevel(depth, passes, (at + 0.5) / size, in.centre.z);
            }
        }
    }
    let total = trunc(4.0 * in.half.x * in.half.y);
    let v = round(visible);
    return vec4<f32>(v % 256.0, floor(v / 256.0), total % 256.0, floor(total / 256.0)) / 255.0;
}
