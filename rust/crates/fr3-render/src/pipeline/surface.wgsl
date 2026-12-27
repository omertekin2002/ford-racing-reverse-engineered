// The shaders of game/VSHADERS and game/PSHADERS, and the fixed-function stages, for model surfaces.
// Registers as in the original: 2 fog, 3..6 to clip space, 7..9 to view space, 11 light, 12 its direction, 13 minus the
// eye in object space, 14 diffuse, 15 (exponent / 2, -, reflection at right angles, rest), 16 ambient or colour,
// 17 highlight, 24 and 25 texture transform. 21: subtracted texture on, blended texture on.

struct Mesh {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
    @location(3) uv0: vec2<f32>,
    @location(4) uv1: vec2<f32>,
    @location(5) uv2: vec2<f32>,
}

struct Prelit {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    @location(1) uv0: vec2<f32>,
    @location(2) uv1: vec2<f32>,
    @location(3) uv2: vec2<f32>,
    @location(4) fog: f32,
}

// mad r1.x, r0.z, c2.x, c2.y ; max oFog, r1.x, c2.w -- the reference clamps it to 0..1 behind the interpolation only.
fn fog_factor(z: f32) -> f32 {
    return max(z * k.c[2].x + k.c[2].y, k.c[2].w);
}

// Depth in the clip space of the original's viewport is the same as in ours.
fn moved(uv: vec2<f32>) -> vec2<f32> {
    let v = vec4<f32>(uv, 1.0, 1.0);
    return vec2<f32>(dot(k.c[24], v), dot(k.c[25], v));
}

// prelit/t1, t1_tt, t2, t3, t3nodark
@vertex
fn prelit_vs(in: Mesh) -> Prelit {
    let p = project(in.position);
    return Prelit(p, in.colour, moved(in.uv0), in.uv1, in.uv2, fog_factor(p.z));
}

@vertex
fn prelit_alpha_vs(in: Mesh) -> Prelit {
    let p = project(in.position);
    return Prelit(p, in.colour, moved(in.uv0), in.uv1, in.uv2, fog_factor(p.z));
}

// prelit/refl, spec1: a constant colour
@vertex
fn plain_vs(in: Mesh) -> Prelit {
    let p = project(in.position);
    return Prelit(p, saturate(k.c[16]), in.uv0, in.uv1, in.uv2, fog_factor(p.z));
}

// Stage 0 MODULATE, stage 1 SUBTRACT, stage 2 BLENDTEXTUREALPHA; the alpha is that of the base texture.
@fragment
fn prelit_fs(in: Prelit) -> @location(0) vec4<f32> {
    let base = sample0(in.uv0);
    let dark = textureSample(t1, s1, in.uv1);
    let overlay = textureSample(t2, s2, in.uv2);
    alpha_test(base.a);
    var c = saturate(base.rgb * in.colour.rgb);
    if k.c[21].x != 0.0 {
        c = saturate(c - dark.rgb);
    }
    if k.c[21].y != 0.0 {
        c = overlay.rgb * overlay.a + c * (1.0 - overlay.a);
    }
    return fogged(vec4<f32>(c, base.a), in.fog);
}

// Stage 0 MODULATE for colour and alpha.
@fragment
fn modulate_fs(in: Prelit) -> @location(0) vec4<f32> {
    let c = sample0(in.uv0) * in.colour;
    alpha_test(c.a);
    return fogged(c, in.fog);
}

struct Lit {
    @builtin(position) position: vec4<f32>,
    @location(0) diffuse: vec4<f32>,
    @location(1) reflection: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) mirror: vec2<f32>,
    @location(4) half: vec3<f32>,
    @location(5) normal: vec3<f32>,
    @location(6) exponent: f32,
    @location(7) fog: f32,
}

// unlit/luminous, tt_lum
@vertex
fn luminous_vs(in: Mesh) -> Lit {
    let p = project(in.position);
    return Lit(
        p, saturate(k.c[14]), vec4<f32>(0.0), moved(in.uv0), vec2<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0), 0.0,
        fog_factor(p.z),
    );
}

// unlit/aspecenv; base and tt_base compute the same diffuse colour
@vertex
fn lit_vs(in: Mesh) -> Lit {
    let p = project(in.position);
    let n = in.normal;
    let light = max(k.c[11] * dot(n, -k.c[12].xyz), vec4<f32>(0.0)) + k.c[16];
    let diffuse = vec4<f32>(light.rgb * k.c[14].rgb, k.c[14].a);
    let eye = normalize(-k.c[13].xyz - in.position);
    let x = 1.0 - max(dot(n, eye), 0.0);
    let x2 = x * x;
    let fresnel = x * (x2 * x2) * k.c[15].w + k.c[15].z;
    let half = normalize(eye - k.c[12].xyz);
    let m = 2.0 * dot(n, eye) * n - eye;
    let v = vec3<f32>(dot(k.c[7].xyz, m), dot(k.c[8].xyz, m), abs(dot(k.c[9].xyz, m)));
    let r = v.xy / (1.0 + v.z);
    return Lit(
        p,
        saturate(diffuse),
        saturate(vec4<f32>(fresnel * min(n.y + 1.0, 1.0))),
        moved(in.uv0),
        vec2<f32>(0.5 + 0.5 * r.x, 0.5 - 0.5 * r.y),
        half,
        n,
        k.c[15].x,
        fog_factor(p.z),
    );
}

// nrm, nrm, dp3_sat, pow, twice
fn highlight(in: Lit) -> f32 {
    let s = saturate(dot(normalize(in.normal), normalize(in.half)));
    return 2.0 * pow(max(s, 1e-20), in.exponent * 2.0);
}

fn environment(in: Lit) -> vec4<f32> {
    return textureSample(t2, s2, in.mirror);
}

// Fog behind a pixel shader: its result is not clamped before.
fn shader_fog(colour: vec4<f32>, fog: f32) -> vec4<f32> {
    if k.c[18].y == 0.0 {
        return colour;
    }
    return vec4<f32>(mix(k.c[19].rgb, colour.rgb, saturate(fog)), colour.a);
}

// base.pso
@fragment
fn base_fs(in: Lit) -> @location(0) vec4<f32> {
    let c = sample0(in.uv) * in.diffuse;
    alpha_test(c.a);
    return shader_fog(c, in.fog);
}

// baseenv.pso
@fragment
fn base_reflection_fs(in: Lit) -> @location(0) vec4<f32> {
    let c = sample0(in.uv) * in.diffuse;
    let e = environment(in) * in.reflection;
    return shader_fog(vec4<f32>(c.rgb + e.rgb, c.a), in.fog);
}

// bspecenv.pso
@fragment
fn base_highlight_reflection_fs(in: Lit) -> @location(0) vec4<f32> {
    let c = sample0(in.uv) * in.diffuse;
    let e = environment(in) * in.reflection;
    let s = highlight(in) * k.c[17];
    return shader_fog(vec4<f32>(c.rgb + e.rgb + s.rgb, s.a), in.fog);
}

// env.pso
@fragment
fn reflection_fs(in: Lit) -> @location(0) vec4<f32> {
    return shader_fog(environment(in) * in.reflection, in.fog);
}

// specenv.pso
@fragment
fn highlight_reflection_fs(in: Lit) -> @location(0) vec4<f32> {
    let e = environment(in) * in.reflection;
    let s = highlight(in) * k.c[17];
    return shader_fog(vec4<f32>(e.rgb + s.rgb, s.a), in.fog);
}

@fragment
fn diffuse_fs(in: Lit) -> @location(0) vec4<f32> {
    return in.diffuse;
}
