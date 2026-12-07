// The race scene's shaders: a port of sceneRenderer.ts's GLSL (the mesh program in its world and vehicle variants,
// the sky gradient and the contact shadow) plus the HUD overlay.

struct Frame {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
    view_projection: mat4x4<f32>,
    inverse_view_projection: mat4x4<f32>,
    camera: vec4<f32>,
    sun: vec4<f32>,
    // The horizon colour, which is also the fog colour.
    fog_colour: vec4<f32>,
    zenith: vec4<f32>,
    // start, end, density, exponential (1) or linear (0)
    fog_range: vec4<f32>,
    // width, height of the viewport in pixels
    screen: vec4<f32>,
};

struct Draw {
    model: mat4x4<f32>,
    normal0: vec4<f32>,
    normal1: vec4<f32>,
    normal2: vec4<f32>,
    colour: vec4<f32>,
    tint: vec4<f32>,
    emissive: vec4<f32>,
    // cutoff, shine, shadow ground height, unused
    params: vec4<f32>,
    // prelit, has detail, has dark, bits: 1 additive, 2 projected shadow, 4 vehicle
    flags: vec4<u32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> draw: Draw;
@group(2) @binding(0) var base_texture: texture_2d<f32>;
@group(2) @binding(1) var base_sampler: sampler;
@group(2) @binding(2) var detail_texture: texture_2d<f32>;
@group(2) @binding(3) var detail_sampler: sampler;
@group(2) @binding(4) var dark_texture: texture_2d<f32>;
@group(2) @binding(5) var dark_sampler: sampler;

struct MeshIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) uv0: vec2<f32>,
    @location(4) uv1: vec2<f32>,
    @location(5) dark_uv: vec2<f32>,
};

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) base_uv: vec2<f32>,
    @location(4) detail_uv: vec2<f32>,
    @location(5) dark_uv: vec2<f32>,
    @location(6) depth: f32,
};

@vertex
fn mesh_vs(v: MeshIn) -> MeshOut {
    var world = draw.model * vec4<f32>(v.position, 1.0);
    if ((draw.flags.w & 2u) != 0u) {
        world.y = draw.params.z;
    }
    let eye = frame.view * world;
    var out: MeshOut;
    out.clip = frame.projection * eye;
    out.world_position = world.xyz;
    out.world_normal = mat3x3<f32>(draw.normal0.xyz, draw.normal1.xyz, draw.normal2.xyz) * v.normal;
    out.colour = v.colour;
    out.base_uv = v.uv0;
    out.detail_uv = v.uv1;
    out.dark_uv = v.dark_uv;
    out.depth = eye.z;
    return out;
}

@fragment
fn mesh_fs(v: MeshOut) -> @location(0) vec4<f32> {
    // Sampled up front so every sample stays in uniform control flow.
    let base_sample = textureSample(base_texture, base_sampler, v.base_uv);
    let detail = textureSample(detail_texture, detail_sampler, v.detail_uv);
    let dark = textureSample(dark_texture, dark_sampler, v.dark_uv);
    var base = base_sample * draw.colour;
    if ((draw.flags.w & 2u) != 0u) {
        return vec4<f32>(0.03, 0.03, 0.04, base.a * 0.56);
    }
    let prelit = draw.flags.x != 0u;
    if (prelit) {
        base *= v.colour;
    }
    if (base.a <= draw.params.x) {
        discard;
    }
    if (draw.flags.z != 0u) {
        base = vec4<f32>(max(vec3<f32>(0.0), base.rgb - dark.rgb), base.a);
    }
    if (draw.flags.y != 0u) {
        base = vec4<f32>(mix(base.rgb, detail.rgb, detail.a), base.a);
    }
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if (length(v.world_normal) > 0.001) {
        n = normalize(v.world_normal);
    }
    let sun = frame.sun.xyz;
    let diffuse = max(0.0, dot(n, sun));
    let hemi = mix(vec3<f32>(0.28, 0.25, 0.21), vec3<f32>(0.62, 0.68, 0.78), n.y * 0.5 + 0.5);
    var light = hemi + diffuse * vec3<f32>(0.57, 0.54, 0.48);
    if (prelit) {
        light = vec3<f32>(1.0);
    }
    var lit = base.rgb * light;
    if ((draw.flags.w & 4u) != 0u) {
        let shine = draw.params.y;
        let to_eye = normalize(frame.camera.xyz - v.world_position);
        let reflected = reflect(-to_eye, n);
        let facing = max(0.0, dot(n, to_eye));
        let fresnel = 0.08 + 0.58 * pow(1.0 - facing, 4.0);
        let sky_reflection = mix(frame.fog_colour.rgb, vec3<f32>(0.48, 0.68, 0.93), smoothstep(-0.08, 0.78, reflected.y));
        let specular = pow(max(0.0, dot(n, normalize(sun + to_eye))), mix(16.0, 96.0, shine));
        lit = lit * mix(vec3<f32>(1.0), draw.tint.rgb, smoothstep(0.0, 0.35, shine));
        lit = mix(lit, sky_reflection, shine * fresnel) + vec3<f32>(specular * shine) + draw.emissive.rgb * base.rgb;
    }
    let range = frame.fog_range;
    let travel = max(0.0, v.depth - range.x);
    let extent = max(range.y - range.x, 0.001);
    var haze = range.z * clamp(travel / extent, 0.0, 1.0);
    if (range.w > 0.5) {
        haze = 1.0 - exp(-range.z * travel / extent);
    }
    var fog = frame.fog_colour.rgb;
    if ((draw.flags.w & 1u) != 0u) {
        fog = vec3<f32>(0.0);
    }
    return vec4<f32>(mix(lit, fog, clamp(haze, 0.0, 1.0)), base.a);
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn sky_vs(@builtin(vertex_index) index: u32) -> SkyOut {
    let ndc = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: SkyOut;
    out.clip = vec4<f32>(ndc, 1.0, 1.0);
    out.ndc = ndc;
    return out;
}

@fragment
fn sky_fs(v: SkyOut) -> @location(0) vec4<f32> {
    let far_point = frame.inverse_view_projection * vec4<f32>(v.ndc, 1.0, 1.0);
    let ray = normalize(far_point.xyz - frame.camera.xyz * far_point.w);
    return vec4<f32>(mix(frame.fog_colour.rgb, frame.zenith.rgb, smoothstep(-0.035, 0.72, ray.y)), 1.0);
}

struct ShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn contact_vs(@builtin(vertex_index) index: u32) -> ShadowOut {
    let uv = vec2<f32>(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    var out: ShadowOut;
    out.clip = frame.view_projection * draw.model * vec4<f32>(uv.x, 0.0, uv.y, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn contact_fs(v: ShadowOut) -> @location(0) vec4<f32> {
    return vec4<f32>(0.02, 0.02, 0.03, 0.50 * (1.0 - smoothstep(0.30, 1.0, length(v.uv))));
}

struct OverlayIn {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) colour: vec4<f32>,
};

struct OverlayOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) colour: vec4<f32>,
};

@vertex
fn overlay_vs(v: OverlayIn) -> OverlayOut {
    var out: OverlayOut;
    out.clip = vec4<f32>(v.position.x / frame.screen.x * 2.0 - 1.0, 1.0 - v.position.y / frame.screen.y * 2.0, 0.0, 1.0);
    out.uv = v.uv;
    out.colour = v.colour;
    return out;
}

@fragment
fn overlay_fs(v: OverlayOut) -> @location(0) vec4<f32> {
    return textureSample(base_texture, base_sampler, v.uv) * v.colour;
}
