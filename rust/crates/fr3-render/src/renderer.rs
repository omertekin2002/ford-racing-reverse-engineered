//! The race scene drawn with wgpu: a port of `SceneRenderer` from `engine/src/render/sceneRenderer.ts`.
//!
//! Each frame draws the sky gradient, then the opaque and cutout batches (sorted by pipeline, model and texture so
//! consecutive draws share bindings), the cars' projected shadow meshes or a soft contact shadow, the alpha batches
//! back to front (additive ones with ONE/ONE blending), and last the HUD overlay. The track's opaque geometry draws
//! from its merged static batches, frustum-culled per cell; cars draw per node, with the wheels spun and steered,
//! the static or moving wheel and the light and exhaust nodes chosen as TypeScript chooses them.
//!
//! Textures upload as BC1/BC2 when the device has `TEXTURE_COMPRESSION_BC` (as the WebGL build uses
//! `WEBGL_compressed_texture_s3tc`), else decoded to RGBA8 by `fr3_formats::dxt`.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use fr3_formats::dxt::{Storage, TextureArchive, TextureRecord, decode_texture_mip};
use fr3_formats::scene::{BinInfo, SceneDatabase};
use fr3_formats::xbx::{MeshPartGeometry, MeshSlot};
use glam::{Mat4, Vec3, Vec4};
use wgpu::util::DeviceExt;

use crate::geometry::{
    CompileError, CompileOptions, CompiledGeometry, GeometryBatch, Material, Pass, STRIDE, compile_model_geometry,
};
use crate::math::{frustum_planes, handedness, normal_matrix, outside_frustum};

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const DRAW_STRIDE: u64 = 256;
const BRAKE_LIGHT_EMISSIVE: [f32; 3] = [1.1, 0.15, 0.07];
const LAMP_EMISSIVE: [f32; 3] = [0.85, 0.81, 0.65];

/// The environment: TypeScript's `FogConfig`, with colours in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    pub colour: [f32; 3],
    pub sky: [f32; 3],
    pub density: f32,
    pub start: f32,
    pub end: f32,
    pub exponential: bool,
    pub sun: [f32; 3],
}

impl Default for Fog {
    /// `DEFAULT_FOG` with the default sky and sun.
    fn default() -> Self {
        Fog {
            colour: [179.0, 191.0, 209.0],
            sky: [81.0, 140.0, 202.0],
            density: 0.0,
            start: 45.0,
            end: 550.0,
            exponential: false,
            sun: [-0.46, 0.74, -0.49],
        }
    }
}

impl Fog {
    /// `parseFogConfig`: a track config's `FOG: density r g b` directive.
    pub fn parse_config(config: &str) -> Option<Fog> {
        let line = config.lines().find_map(|line| {
            let trimmed = line.trim_start();
            let rest = trimmed.get(..3).filter(|tag| tag.eq_ignore_ascii_case("FOG"))?;
            let _ = rest;
            trimmed[3..].trim_start().strip_prefix(':')
        })?;
        let fields: Vec<f32> = line
            .split_whitespace()
            .take(4)
            .map(|v| v.parse::<f32>().unwrap_or(f32::NAN))
            .collect();
        if fields.len() < 4 || !fields.iter().all(|v| v.is_finite()) {
            return None;
        }
        Some(Fog {
            density: fields[0].max(0.0),
            colour: [fields[1], fields[2], fields[3]],
            ..Fog::default()
        })
    }
}

/// A compiled model on the GPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModelHandle(usize);

/// A car to draw this frame (`CarInstance`).
#[derive(Clone, Copy, Debug)]
pub struct CarInstance {
    pub model: ModelHandle,
    pub transform: Mat4,
    pub wheel_speed: f32,
    pub wheel_spin: f32,
    pub steering: f32,
    pub headlights: bool,
    pub braking: bool,
    pub reversing: bool,
    pub exhaust: bool,
    pub paint_tint: [f32; 3],
    /// World-space ground height under the car.
    pub ground_y: f32,
}

/// One HUD or menu rectangle in pixels from the top left, flat or textured (`uv` is `[u0, v0, u1, v1]`).
#[derive(Clone, Copy, Debug)]
pub struct OverlayQuad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub uv: [f32; 4],
    pub colour: [f32; 4],
    pub texture: OverlayTexture,
}

/// What an [`OverlayQuad`] is textured with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverlayTexture {
    /// Flat colour.
    #[default]
    None,
    /// The HUD font atlas ([`Renderer::set_font_atlas`]).
    Font,
    /// An image uploaded with [`Renderer::upload_overlay_image`].
    Image(OverlayImage),
}

/// An overlay image on the GPU (a menu graphic or a font atlas), until [`Renderer::release_overlay_image`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OverlayImage(u32);

/// Where a frame is drawn: a colour view in the renderer's format and its size in pixels.
#[derive(Clone, Copy, Debug)]
pub struct RenderTarget<'a> {
    pub view: &'a wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

/// How a frame looks at the world.
#[derive(Clone, Copy, Debug)]
pub struct SceneView {
    pub view: Mat4,
    pub projection: Mat4,
    pub fog: Fog,
}

/// Counts from the last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameStats {
    pub draws: usize,
    pub triangles: u64,
    pub culled: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view: [[f32; 4]; 4],
    projection: [[f32; 4]; 4],
    view_projection: [[f32; 4]; 4],
    inverse_view_projection: [[f32; 4]; 4],
    camera: [f32; 4],
    sun: [f32; 4],
    fog_colour: [f32; 4],
    zenith: [f32; 4],
    fog_range: [f32; 4],
    screen: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawUniform {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
    colour: [f32; 4],
    tint: [f32; 4],
    emissive: [f32; 4],
    params: [f32; 4],
    flags: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OverlayVertex {
    position: [f32; 2],
    uv: [f32; 2],
    colour: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Opaque,
    Shadow,
    Alpha,
    Additive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PipelineKey {
    kind: Kind,
    clockwise: bool,
}

type TextureKey = (Option<usize>, Option<usize>, Option<usize>);

/// How a car node is drawn, worked out once at upload (TypeScript matches these names every frame).
#[derive(Clone, Debug, PartialEq)]
enum NodeRole {
    Plain,
    WheelStatic,
    WheelMoving,
    Exhaust,
    Light {
        kind: LightKind,
        on: bool,
        opposite_exists: bool,
    },
    Wheel {
        front: bool,
    },
    Hub {
        front: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum LightKind {
    Head,
    Brake,
    Reverse,
}

fn node_role(name: &str, geometry: &CompiledGeometry) -> NodeRole {
    let corner = |rest: &str| matches!(rest, "FRONT_LEFT" | "FRONT_RIGHT" | "BACK_LEFT" | "BACK_RIGHT");
    if name == "WHEEL_STATIC" {
        return NodeRole::WheelStatic;
    }
    if name == "WHEEL_MOVING" {
        return NodeRole::WheelMoving;
    }
    if name.starts_with("LEFT_EXHAUST_") || name.starts_with("RIGHT_EXHAUST_") {
        return NodeRole::Exhaust;
    }
    if let Some(rest) = name.strip_prefix("WHEEL_")
        && corner(rest)
    {
        return NodeRole::Wheel {
            front: rest.starts_with("FRONT"),
        };
    }
    if let Some(rest) = name.strip_prefix("HUB_")
        && corner(rest)
    {
        return NodeRole::Hub {
            front: rest.starts_with("FRONT"),
        };
    }
    for (prefix, kind) in [
        ("HEADLIGHTS_", LightKind::Head),
        ("BRAKE_LIGHTS_", LightKind::Brake),
        ("REVERSE_LIGHTS_", LightKind::Reverse),
    ] {
        if let Some(state) = name.strip_prefix(prefix)
            && (state == "ON" || state == "OFF")
        {
            let on = state == "ON";
            let opposite = format!("{prefix}{}", if on { "OFF" } else { "ON" });
            return NodeRole::Light {
                kind,
                on,
                opposite_exists: geometry.sub_objects.contains_key(&opposite),
            };
        }
    }
    NodeRole::Plain
}

struct GpuModel {
    geometry: CompiledGeometry,
    roles: Vec<NodeRole>,
    has_wheel_alternative: bool,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    materials: HashMap<TextureKey, wgpu::BindGroup>,
    /// The texture indices that uploaded: a detail or dark layer without its texture is not drawn.
    uploaded: std::collections::HashSet<usize>,
}

struct DrawItem {
    model: usize,
    first_index: u32,
    index_count: u32,
    textures: TextureKey,
    slot: u32,
    pipeline: PipelineKey,
    depth: f32,
    car: bool,
}

/// The bindings set so far in a pass, to skip unchanged ones.
#[derive(Default)]
struct Binder {
    model: Option<usize>,
    textures: Option<(usize, TextureKey)>,
    pipeline: Option<PipelineKey>,
}

impl Binder {
    fn draw(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        models: &[GpuModel],
        pipelines: &HashMap<PipelineKey, wgpu::RenderPipeline>,
        draw_group: &wgpu::BindGroup,
        item: &DrawItem,
        counts: &mut (usize, u64),
    ) {
        let gpu = &models[item.model];
        let Some(group) = gpu.materials.get(&item.textures) else {
            return;
        };
        if self.pipeline != Some(item.pipeline) {
            pass.set_pipeline(&pipelines[&item.pipeline]);
            self.pipeline = Some(item.pipeline);
        }
        if self.model != Some(item.model) {
            pass.set_vertex_buffer(0, gpu.vertices.slice(..));
            pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
            self.model = Some(item.model);
        }
        if self.textures != Some((item.model, item.textures)) {
            pass.set_bind_group(2, group, &[]);
            self.textures = Some((item.model, item.textures));
        }
        pass.set_bind_group(1, draw_group, &[(u64::from(item.slot) * DRAW_STRIDE) as u32]);
        pass.draw_indexed(item.first_index..item.first_index + item.index_count, 0, 0..1);
        counts.0 += 1;
        counts.1 += u64::from(item.index_count / 3);
    }
}

/// The scene renderer. Create one per device; it owns every model uploaded through it.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    bc: bool,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    material_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    frame_buffer: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    draw_buffer: wgpu::Buffer,
    draw_capacity: u64,
    draw_group: wgpu::BindGroup,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    sky: wgpu::RenderPipeline,
    contact: wgpu::RenderPipeline,
    overlay: wgpu::RenderPipeline,
    overlay_buffer: Option<(wgpu::Buffer, u64)>,
    white_group: wgpu::BindGroup,
    font_group: Option<wgpu::BindGroup>,
    /// Overlay images by [`OverlayImage`] index; `None` once released (the slot is reused).
    overlay_images: Vec<Option<wgpu::BindGroup>>,
    nearest: wgpu::Sampler,
    linear: wgpu::Sampler,
    repeat: wgpu::Sampler,
    clamp: wgpu::Sampler,
    white: wgpu::TextureView,
    depth: Option<(wgpu::TextureView, u32, u32)>,
    models: Vec<GpuModel>,
    draws: Vec<DrawItem>,
    uniforms: Vec<DrawUniform>,
    stats: FrameStats,
    warmed: bool,
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn uniform_entry(dynamic: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: None,
        },
        count: None,
    }
}

const ALPHA_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::SrcAlpha,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::SrcAlpha,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

const ADDITIVE_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

impl Renderer {
    /// A renderer drawing into `format` targets. Textures upload compressed when `device` has
    /// `TEXTURE_COMPRESSION_BC`. `anisotropy` (1 to 16) is the samplers' anisotropic filtering: 1 draws as the WebGL
    /// build does; more sharpens the road at grazing angles, nearly free on a real GPU but several times the cost of
    /// a frame on a software one (SwiftShader, llvmpipe).
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, anisotropy: u16) -> Self {
        let anisotropy = anisotropy.clamp(1, 16);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fr3 scene"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[uniform_entry(false)],
        });
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw"),
            entries: &[uniform_entry(true)],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                texture_entry(0),
                sampler_entry(1),
                texture_entry(2),
                sampler_entry(3),
                texture_entry(4),
                sampler_entry(5),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buffer.as_entire_binding(),
            }],
        });
        let draw_capacity = 1024;
        let (draw_buffer, draw_group) = Self::draw_buffer(device, &draw_layout, draw_capacity);
        let sampler = |mode: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: None,
                address_mode_u: mode,
                address_mode_v: mode,
                address_mode_w: mode,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: anisotropy,
                ..Default::default()
            })
        };
        let repeat = sampler(wgpu::AddressMode::Repeat);
        let clamp = sampler(wgpu::AddressMode::ClampToEdge);
        let white_texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("white"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &[255; 4],
        );
        let white = white_texture.create_view(&Default::default());
        let white_group = Self::material_group(device, &material_layout, [(&white, &clamp); 3]);
        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("overlay nearest"),
            ..Default::default()
        });
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("overlay linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let pipeline = |label: &str,
                        vs: &str,
                        fs: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
                        blend: Option<wgpu::BlendState>,
                        depth_write: bool,
                        compare: wgpu::CompareFunction,
                        cull: Option<(wgpu::FrontFace, wgpu::Face)>,
                        topology: wgpu::PrimitiveTopology| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    front_face: cull.map_or(wgpu::FrontFace::Cw, |(front, _)| front),
                    cull_mode: cull.map(|(_, face)| face),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mesh_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x2, 4 => Float32x2, 5 => Float32x2
        ];
        let mesh_layout = wgpu::VertexBufferLayout {
            array_stride: (STRIDE * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &mesh_attributes,
        };
        let mut pipelines = HashMap::new();
        for kind in [Kind::Opaque, Kind::Shadow, Kind::Alpha, Kind::Additive] {
            for clockwise in [true, false] {
                let front = if clockwise {
                    wgpu::FrontFace::Cw
                } else {
                    wgpu::FrontFace::Ccw
                };
                let (blend, write, cull) = match kind {
                    Kind::Opaque => (None, true, Some((front, wgpu::Face::Back))),
                    Kind::Shadow => (Some(ALPHA_BLEND), false, None),
                    Kind::Alpha => (Some(ALPHA_BLEND), false, Some((front, wgpu::Face::Back))),
                    Kind::Additive => (Some(ADDITIVE_BLEND), false, Some((front, wgpu::Face::Back))),
                };
                pipelines.insert(
                    PipelineKey { kind, clockwise },
                    pipeline(
                        "mesh",
                        "mesh_vs",
                        "mesh_fs",
                        &[Some(mesh_layout.clone())],
                        blend,
                        write,
                        wgpu::CompareFunction::LessEqual,
                        cull,
                        wgpu::PrimitiveTopology::TriangleList,
                    ),
                );
            }
        }
        let sky = pipeline(
            "sky",
            "sky_vs",
            "sky_fs",
            &[],
            None,
            false,
            wgpu::CompareFunction::Always,
            None,
            wgpu::PrimitiveTopology::TriangleList,
        );
        let contact = pipeline(
            "contact shadow",
            "contact_vs",
            "contact_fs",
            &[],
            Some(ALPHA_BLEND),
            false,
            wgpu::CompareFunction::LessEqual,
            None,
            wgpu::PrimitiveTopology::TriangleStrip,
        );
        let overlay_attributes = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let overlay = pipeline(
            "overlay",
            "overlay_vs",
            "overlay_fs",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<OverlayVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &overlay_attributes,
            })],
            Some(ALPHA_BLEND),
            false,
            wgpu::CompareFunction::Always,
            None,
            wgpu::PrimitiveTopology::TriangleList,
        );
        Renderer {
            device: device.clone(),
            queue: queue.clone(),
            format,
            bc: device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            shader,
            layout,
            material_layout,
            draw_layout,
            frame_buffer,
            frame_group,
            draw_buffer,
            draw_capacity,
            draw_group,
            pipelines,
            sky,
            contact,
            overlay,
            overlay_buffer: None,
            white_group,
            font_group: None,
            overlay_images: Vec::new(),
            nearest,
            linear,
            repeat,
            clamp,
            white,
            depth: None,
            models: Vec::new(),
            draws: Vec::new(),
            uniforms: Vec::new(),
            stats: FrameStats::default(),
            warmed: false,
        }
    }

    /// The colour format this renderer draws into.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Whether textures upload as BC1/BC2 blocks.
    pub fn compressed_textures(&self) -> bool {
        self.bc
    }

    /// The last frame's counts.
    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    fn draw_buffer(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        capacity: u64,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draws"),
            size: capacity * DRAW_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("draws"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<DrawUniform>() as u64),
                }),
            }],
        });
        (buffer, group)
    }

    fn material_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        textures: [(&wgpu::TextureView, &wgpu::Sampler); 3],
    ) -> wgpu::BindGroup {
        let mut entries = Vec::with_capacity(6);
        for (i, (view, sampler)) in textures.into_iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: i as u32 * 2,
                resource: wgpu::BindingResource::TextureView(view),
            });
            entries.push(wgpu::BindGroupEntry {
                binding: i as u32 * 2 + 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            });
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &entries,
        })
    }

    /// Uploads one texture record, or `None` for a reference or a record that cannot be decoded.
    fn upload_texture(&self, record: &TextureRecord<'_>) -> Option<(wgpu::TextureView, bool)> {
        let TextureRecord::Texture(texture) = record else {
            return None;
        };
        let top = texture.mips.first()?;
        let compressed = self.bc
            && matches!(texture.storage, Storage::Dxt1 | Storage::Dxt3)
            && texture.mips.iter().all(|mip| mip.width % 4 == 0 && mip.height % 4 == 0);
        let format = match (compressed, texture.storage) {
            (true, Storage::Dxt1) => wgpu::TextureFormat::Bc1RgbaUnorm,
            (true, _) => wgpu::TextureFormat::Bc2RgbaUnorm,
            (false, _) => wgpu::TextureFormat::Rgba8Unorm,
        };
        // A chain may stop early; WebGPU caps it at the full chain of the top level.
        let full_chain = 32 - top.width.max(top.height).leading_zeros();
        let levels = (texture.mips.len() as u32).min(full_chain);
        let gpu = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(texture.name),
            size: wgpu::Extent3d {
                width: top.width,
                height: top.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (level, mip) in texture.mips.iter().take(levels as usize).enumerate() {
            let decoded;
            let (data, bytes_per_row, rows) = if compressed {
                let block = if format == wgpu::TextureFormat::Bc1RgbaUnorm {
                    8
                } else {
                    16
                };
                (mip.data, mip.width / 4 * block, mip.height / 4)
            } else {
                decoded = decode_texture_mip(texture, level).ok()?;
                (&decoded[..], mip.width * 4, mip.height)
            };
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &gpu,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(rows),
                },
                wgpu::Extent3d {
                    width: mip.width,
                    height: mip.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        Some((gpu.create_view(&Default::default()), texture.flags & 0x200 != 0))
    }

    /// `compileModel`: compiles a model and uploads its buffers and the textures its batches use.
    pub fn compile_model(
        &mut self,
        model: &[MeshSlot<'_, MeshPartGeometry<'_>>],
        archive: &TextureArchive<'_>,
        names: &BinInfo<'_>,
        scene: &SceneDatabase<'_>,
        options: &CompileOptions<'_>,
    ) -> Result<ModelHandle, CompileError> {
        let geometry = compile_model_geometry(model, archive, names, scene, options)?;
        Ok(self.upload_model(geometry, archive))
    }

    /// `uploadModel`.
    pub fn upload_model(&mut self, geometry: CompiledGeometry, archive: &TextureArchive<'_>) -> ModelHandle {
        let mut vertices = geometry.vertices.clone();
        let mut indices = geometry.indices.clone();
        if let Some(merged) = &geometry.merged {
            vertices.extend_from_slice(&merged.vertices);
            indices.extend_from_slice(&merged.indices);
        }
        if vertices.is_empty() {
            vertices.resize(STRIDE, 0.0);
        }
        if indices.is_empty() {
            indices.resize(3, 0);
        }
        let vertex_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let materials_used = geometry.batches.iter().map(|b| b.material).chain(
            geometry
                .merged
                .iter()
                .flat_map(|m| m.batches.iter().map(|b| b.material)),
        );
        let mut textures: HashMap<usize, Option<(wgpu::TextureView, bool)>> = HashMap::new();
        let mut materials = HashMap::new();
        for material in materials_used {
            let key = (material.texture, material.detail, material.dark);
            if materials.contains_key(&key) {
                continue;
            }
            for index in [material.texture, material.detail, material.dark].into_iter().flatten() {
                if let std::collections::hash_map::Entry::Vacant(slot) = textures.entry(index) {
                    slot.insert(archive.textures.get(index).and_then(|r| self.upload_texture(r)));
                }
            }
            let resolve = |index: Option<usize>| -> Option<(&wgpu::TextureView, &wgpu::Sampler)> {
                let (view, clamp) = textures.get(&index?)?.as_ref()?;
                Some((view, if *clamp { &self.clamp } else { &self.repeat }))
            };
            let white = (&self.white, &self.clamp);
            let group = Self::material_group(
                &self.device,
                &self.material_layout,
                [
                    resolve(material.texture).unwrap_or(white),
                    resolve(material.detail).unwrap_or(white),
                    resolve(material.dark).unwrap_or(white),
                ],
            );
            materials.insert(key, group);
        }
        let uploaded = textures.iter().filter(|(_, t)| t.is_some()).map(|(i, _)| *i).collect();
        let roles: Vec<NodeRole> = geometry.nodes.iter().map(|n| node_role(&n.name, &geometry)).collect();
        let has_wheel_alternative =
            geometry.sub_objects.contains_key("WHEEL_STATIC") && geometry.sub_objects.contains_key("WHEEL_MOVING");
        self.models.push(GpuModel {
            geometry,
            roles,
            has_wheel_alternative,
            vertices: vertex_buffer,
            indices: index_buffer,
            materials,
            uploaded,
        });
        ModelHandle(self.models.len() - 1)
    }

    /// The model's compiled geometry (bounds, nodes and batches).
    pub fn geometry(&self, model: ModelHandle) -> &CompiledGeometry {
        &self.models[model.0].geometry
    }

    /// Uploads the HUD font atlas (tightly packed RGBA8).
    pub fn set_font_atlas(&mut self, width: u32, height: u32, rgba: &[u8]) {
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("font"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        );
        let view = texture.create_view(&Default::default());
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        self.font_group = Some(Self::material_group(
            &self.device,
            &self.material_layout,
            [
                (&view, &sampler),
                (&self.white, &self.clamp),
                (&self.white, &self.clamp),
            ],
        ));
    }

    /// Uploads an overlay image (tightly packed RGBA8), sampled linearly or, for font atlases, by nearest texel.
    pub fn upload_overlay_image(&mut self, width: u32, height: u32, rgba: &[u8], nearest: bool) -> OverlayImage {
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("overlay image"),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        );
        let view = texture.create_view(&Default::default());
        let sampler = if nearest { &self.nearest } else { &self.linear };
        let group = Self::material_group(
            &self.device,
            &self.material_layout,
            [(&view, sampler), (&self.white, &self.clamp), (&self.white, &self.clamp)],
        );
        if let Some(slot) = self.overlay_images.iter().position(Option::is_none) {
            self.overlay_images[slot] = Some(group);
            OverlayImage(slot as u32)
        } else {
            self.overlay_images.push(Some(group));
            OverlayImage(self.overlay_images.len() as u32 - 1)
        }
    }

    /// Frees an overlay image's GPU memory. Quads that still name it draw flat.
    pub fn release_overlay_image(&mut self, image: OverlayImage) {
        if let Some(slot) = self.overlay_images.get_mut(image.0 as usize) {
            *slot = None;
        }
    }

    fn push_draw(&mut self, uniform: DrawUniform) -> u32 {
        self.uniforms.push(uniform);
        self.uniforms.len() as u32 - 1
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_uniform(
        uploaded: &std::collections::HashSet<usize>,
        transform: &Mat4,
        normal: [[f32; 4]; 3],
        material: &Material,
        emissive: [f32; 3],
        tint: [f32; 3],
        ground_y: f32,
        vehicle: bool,
    ) -> DrawUniform {
        let mut bits = 0;
        if material.additive {
            bits |= 1;
        }
        if material.pass == Pass::Shadow {
            bits |= 2;
        }
        if vehicle {
            bits |= 4;
        }
        DrawUniform {
            model: transform.to_cols_array_2d(),
            normal,
            colour: material.colour,
            tint: [tint[0], tint[1], tint[2], 1.0],
            emissive: [emissive[0], emissive[1], emissive[2], 0.0],
            params: [
                if material.pass == Pass::Cutout { 0.45 } else { 0.0 },
                material.shine,
                ground_y + 0.025,
                0.0,
            ],
            flags: [
                u32::from(material.prelit),
                u32::from(material.detail.is_some_and(|i| uploaded.contains(&i))),
                u32::from(material.dark.is_some_and(|i| uploaded.contains(&i))),
                bits,
            ],
        }
    }

    fn kind(material: &Material) -> Kind {
        match material.pass {
            Pass::Opaque | Pass::Cutout => Kind::Opaque,
            Pass::Shadow => Kind::Shadow,
            Pass::Alpha if material.additive => Kind::Additive,
            Pass::Alpha => Kind::Alpha,
        }
    }

    /// `collect`: queue the visible batches of one model instance.
    fn collect(
        &mut self,
        model: usize,
        root: Option<&Mat4>,
        car: Option<&CarInstance>,
        view: &Mat4,
        planes: &[Vec4; 6],
        view_sign: f32,
    ) {
        let gpu = &self.models[model];
        let geometry = &gpu.geometry;
        let mut transforms: Vec<Option<Mat4>> = vec![None; geometry.nodes.len()];
        let mut emissions: Vec<[f32; 3]> = vec![[0.0; 3]; geometry.nodes.len()];
        let mut steered = vec![false; geometry.nodes.len()];
        let moving = car.is_some_and(|c| c.wheel_speed.abs() >= 12.0);
        let static_pose = car.is_none() && root.is_none();
        let root_matrix = root.copied().unwrap_or(Mat4::IDENTITY);
        for node in &geometry.nodes {
            let parent = match node.parent {
                None => root_matrix,
                Some(p) => match transforms[p] {
                    Some(m) => m,
                    None => continue,
                },
            };
            let mut local = node.local;
            let mut emissive = node.parent.map_or([0.0; 3], |p| emissions[p]);
            let mut parent_steered = node.parent.is_some_and(|p| steered[p]);
            if let Some(car) = car {
                match &gpu.roles[node.id] {
                    NodeRole::WheelStatic if gpu.has_wheel_alternative && moving => continue,
                    NodeRole::WheelMoving if gpu.has_wheel_alternative && !moving => continue,
                    NodeRole::Exhaust if !car.exhaust => continue,
                    NodeRole::Light {
                        kind,
                        on,
                        opposite_exists,
                    } => {
                        let enabled = match kind {
                            LightKind::Head => car.headlights,
                            LightKind::Brake => car.braking,
                            LightKind::Reverse => car.reversing,
                        };
                        if enabled != *on && *opposite_exists {
                            continue;
                        }
                        if *on && enabled {
                            emissive = if *kind == LightKind::Brake {
                                BRAKE_LIGHT_EMISSIVE
                            } else {
                                LAMP_EMISSIVE
                            };
                        }
                    }
                    NodeRole::Wheel { front } | NodeRole::Hub { front } => {
                        let spin = if matches!(gpu.roles[node.id], NodeRole::Wheel { .. }) {
                            car.wheel_spin
                        } else {
                            0.0
                        };
                        let steer = if !parent_steered && *front { car.steering } else { 0.0 };
                        if spin != 0.0 || steer != 0.0 {
                            local *= crate::math::from_euler_yxz(steer, spin, 0.0);
                        }
                        parent_steered |= steer != 0.0;
                    }
                    _ => {}
                }
            }
            transforms[node.id] = Some(if static_pose { node.world } else { parent * local });
            emissions[node.id] = emissive;
            steered[node.id] = parent_steered;
        }

        let depth_of = |center: Vec3| view.transform_point3(center).z;
        let mut queued: Vec<(DrawUniform, DrawItem)> = Vec::new();
        let merged = if static_pose { geometry.merged.as_ref() } else { None };
        let identity_normal = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let clockwise = |transform: &Mat4| handedness(transform) * view_sign >= 0.0;
        let mut culled = 0;
        if let Some(merged) = merged {
            for batch in &merged.batches {
                if outside_frustum(planes, &Mat4::IDENTITY, batch.center, batch.half_extent) {
                    culled += 1;
                    continue;
                }
                let uniform = Self::draw_uniform(
                    &gpu.uploaded,
                    &Mat4::IDENTITY,
                    identity_normal,
                    &batch.material,
                    [0.0; 3],
                    [1.0; 3],
                    0.0,
                    false,
                );
                queued.push((
                    uniform,
                    DrawItem {
                        model,
                        first_index: batch.first_index,
                        index_count: batch.index_count,
                        textures: (batch.material.texture, batch.material.detail, batch.material.dark),
                        slot: 0,
                        pipeline: PipelineKey {
                            kind: Self::kind(&batch.material),
                            clockwise: clockwise(&Mat4::IDENTITY),
                        },
                        depth: depth_of(batch.center),
                        car: false,
                    },
                ));
            }
        }
        let mut normals: HashMap<usize, Option<[[f32; 4]; 3]>> = HashMap::new();
        for batch in &geometry.batches {
            let GeometryBatch { node, material, .. } = *batch;
            let Some(transform) = transforms[node] else {
                continue;
            };
            let pass = material.pass;
            if (pass == Pass::Shadow && car.is_none())
                || (merged.is_some() && matches!(pass, Pass::Opaque | Pass::Cutout))
            {
                continue;
            }
            let center = transform.transform_point3(batch.center);
            if pass != Pass::Shadow && outside_frustum(planes, &transform, center, batch.half_extent) {
                culled += 1;
                continue;
            }
            let normal = *normals.entry(node).or_insert_with(|| {
                normal_matrix(&transform).map(|n| {
                    let c = n.to_cols_array_2d();
                    [
                        [c[0][0], c[0][1], c[0][2], 0.0],
                        [c[1][0], c[1][1], c[1][2], 0.0],
                        [c[2][0], c[2][1], c[2][2], 0.0],
                    ]
                })
            });
            let Some(normal) = normal else {
                continue;
            };
            let ground_y = car.map_or(0.0, |c| c.ground_y);
            let tint = car.map_or([1.0; 3], |c| c.paint_tint);
            let uniform = Self::draw_uniform(
                &gpu.uploaded,
                &transform,
                normal,
                &material,
                emissions[node],
                tint,
                ground_y,
                car.is_some(),
            );
            queued.push((
                uniform,
                DrawItem {
                    model,
                    first_index: batch.first_index,
                    index_count: batch.index_count,
                    textures: (material.texture, material.detail, material.dark),
                    slot: 0,
                    pipeline: PipelineKey {
                        kind: Self::kind(&material),
                        clockwise: clockwise(&transform),
                    },
                    depth: depth_of(center),
                    car: car.is_some(),
                },
            ));
        }
        self.stats.culled += culled;
        for (uniform, mut item) in queued {
            item.slot = self.push_draw(uniform);
            self.draws.push(item);
        }
    }

    /// Draws a few pixels with each pipeline, texture format and sampler a race's first frame uses, into a throwaway
    /// 8×8 target, so the GPU has compiled them before that frame. Only the first call does anything.
    ///
    /// Drivers that compile on first use pay for it in the first frame that draws with a new state: SwiftShader (the
    /// browser's software WebGL, through ANGLE) builds a pipeline per blend and cull state, and a sampling routine
    /// per texture format and sampler the first time a pixel samples it. That was about 250 ms of a race's first
    /// frame in headless Chromium. The front end calls this once the loading screen is up and then draws nothing
    /// until the race, so the GPU compiles while the race's packs download and its steps load. On a GPU that
    /// compiles at `create_render_pipeline` it costs a few tiny draws. Nothing it draws reaches the screen.
    pub fn warm_up(&mut self) {
        if std::mem::replace(&mut self.warmed, true) {
            return;
        }
        let device = &self.device;
        let size = |side: u32| wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        };
        let target_texture = |format: wgpu::TextureFormat| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("warm-up target"),
                    size: size(8),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        let colour = target_texture(self.format);
        let depth = target_texture(DEPTH_FORMAT);
        // The textures a race's first frame samples, each in every slot it is sampled in, with the sampler it is
        // sampled with. Measured over the first second of a race on each of the 10 tracks with four different cars:
        // DXT1 textures with the repeating sampler as a base layer and with the clamping one as a decal, DXT3 ones
        // with the clamping sampler (decals, shadows and the cars' details), and the white texture. Each is a small
        // texture of that format with a mip chain (8×8 and 4×4 block-compressed, or 4×4 to 1×1 RGBA8 where the
        // device takes no BC textures and `upload_texture` decodes them).
        let texture = |dxt3: bool| {
            let (format, side, levels, bytes) = match (self.bc, dxt3) {
                (true, false) => (wgpu::TextureFormat::Bc1RgbaUnorm, 8, 2, (4 + 1) * 8),
                (true, true) => (wgpu::TextureFormat::Bc2RgbaUnorm, 8, 2, (4 + 1) * 16),
                (false, _) => (wgpu::TextureFormat::Rgba8Unorm, 4, 3, (16 + 4 + 1) * 4),
            };
            device
                .create_texture_with_data(
                    &self.queue,
                    &wgpu::TextureDescriptor {
                        label: Some("warm-up texture"),
                        size: size(side),
                        mip_level_count: levels,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &vec![0x80; bytes],
                )
                .create_view(&Default::default())
        };
        let (dxt1, dxt3) = (texture(false), texture(true));
        let white = (&self.white, &self.clamp);
        let materials = [
            [(&dxt1, &self.repeat), (&dxt3, &self.clamp), white],
            [(&dxt1, &self.clamp), white, white],
            [(&dxt3, &self.clamp), white, white],
        ]
        .map(|textures| Self::material_group(device, &self.material_layout, textures));
        let materials: Vec<&wgpu::BindGroup> = std::iter::once(&self.white_group).chain(&materials).collect();

        // Clip space is world space: every matrix is the identity, so the triangles below cover the target at depth
        // 0.5, both windings so either cull state draws one.
        let identity = Mat4::IDENTITY.to_cols_array_2d();
        let frame = FrameUniform {
            view: identity,
            projection: identity,
            view_projection: identity,
            inverse_view_projection: identity,
            camera: [0.0, 0.0, -1.0, 1.0],
            sun: [0.0, 1.0, 0.0, 0.0],
            fog_colour: [0.5; 4],
            zenith: [0.5; 4],
            fog_range: [0.0, 1.0, 0.5, 0.0],
            screen: [8.0, 8.0, 0.0, 0.0],
        };
        // `render` writes the frame uniforms again before it submits a frame, and queue writes and submissions
        // run in order, so the warm-up's values are only seen by the warm-up.
        self.queue
            .write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&frame));
        let mesh = DrawUniform {
            model: identity,
            normal: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            colour: [1.0; 4],
            tint: [1.0; 4],
            emissive: [0.0; 4],
            params: [-1.0, 0.5, 0.0, 0.0],
            flags: [0, 1, 1, 4],
        };
        let uniforms = bytemuck::bytes_of(&mesh);
        let draw_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warm-up draws"),
            contents: uniforms,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let draw_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("warm-up draws"),
            layout: &self.draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<DrawUniform>() as u64),
                }),
            }],
        });
        let corners = [[-1.0, -1.0], [3.0, -1.0], [-1.0, 3.0]];
        let mut vertices = Vec::with_capacity(6 * STRIDE);
        for corner in corners.iter().chain(corners.iter().rev()) {
            let mut vertex = [0.0f32; STRIDE];
            vertex[..3].copy_from_slice(&[corner[0], corner[1], 0.5]);
            vertex[3..6].copy_from_slice(&[0.0, 1.0, 0.0]);
            vertex[6..10].copy_from_slice(&[1.0; 4]);
            for uv in [10, 12, 14] {
                vertex[uv..uv + 2].copy_from_slice(&[corner[0] * 0.5 + 0.5, corner[1] * 0.5 + 0.5]);
            }
            vertices.extend_from_slice(&vertex);
        }
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warm-up vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("warm-up indices"),
            contents: bytemuck::cast_slice(&[0u32, 1, 2, 3, 4, 5]),
            usage: wgpu::BufferUsages::INDEX,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("warm-up") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("warm-up"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &colour,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_bind_group(1, &draw_group, &[0]);
            pass.set_bind_group(2, &self.white_group, &[]);
            pass.set_pipeline(&self.sky);
            pass.draw(0..3, 0..1);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            // In the order a frame draws them: opaque, shadow, then the blended kinds. Races draw with the clockwise
            // pipelines only (the same measurement).
            for kind in [Kind::Opaque, Kind::Shadow, Kind::Alpha, Kind::Additive] {
                pass.set_pipeline(&self.pipelines[&PipelineKey { kind, clockwise: true }]);
                for group in &materials {
                    pass.set_bind_group(2, *group, &[]);
                    pass.draw_indexed(0..6, 0, 0..1);
                }
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    fn ensure_depth(&mut self, width: u32, height: u32) {
        if self.depth.as_ref().is_some_and(|(_, w, h)| *w == width && *h == height) {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.depth = Some((texture.create_view(&Default::default()), width, height));
    }

    /// Draws one frame into `target` (`width` × `height` pixels) and submits it.
    pub fn render(
        &mut self,
        target: &RenderTarget<'_>,
        scene: &SceneView,
        track: Option<ModelHandle>,
        cars: &[CarInstance],
        overlay: &[OverlayQuad],
    ) {
        self.render_frame(target, scene, track, cars, overlay, None);
    }

    /// Draws the overlay over the whole of `target`, then `cars` over it in `viewport` (`[x, y, width, height]` in
    /// pixels from the top left) with no sky, so the overlay shows around them (`renderCarTurntable`: the CAR.UI
    /// turntable over its menu screen), and submits it.
    pub fn render_inset(
        &mut self,
        target: &RenderTarget<'_>,
        scene: &SceneView,
        cars: &[CarInstance],
        overlay: &[OverlayQuad],
        viewport: [u32; 4],
    ) {
        let [x, y, w, h] = viewport;
        let x = x.min(target.width);
        let y = y.min(target.height);
        let clipped = [x, y, w.min(target.width - x), h.min(target.height - y)];
        self.render_frame(target, scene, None, cars, overlay, Some(clipped));
    }

    fn render_frame(
        &mut self,
        target: &RenderTarget<'_>,
        scene: &SceneView,
        track: Option<ModelHandle>,
        cars: &[CarInstance],
        overlay: &[OverlayQuad],
        inset: Option<[u32; 4]>,
    ) {
        let RenderTarget {
            view: target,
            width,
            height,
        } = *target;
        self.ensure_depth(width.max(1), height.max(1));
        self.draws.clear();
        self.uniforms.clear();
        self.stats = FrameStats::default();
        let view = scene.view;
        let view_projection = scene.projection * view;
        let inverse_view_projection = view_projection.inverse();
        let camera = view.inverse().w_axis.truncate();
        let view_sign = handedness(&view);
        let planes = frustum_planes(&view_projection);
        let fog = scene.fog;
        let byte = |rgb: [f32; 3]| {
            [
                (rgb[0] / 255.0).clamp(0.0, 1.0),
                (rgb[1] / 255.0).clamp(0.0, 1.0),
                (rgb[2] / 255.0).clamp(0.0, 1.0),
                1.0,
            ]
        };
        let sun = Vec3::from(fog.sun);
        let sun = sun / if sun.length() > 0.0 { sun.length() } else { 1.0 };
        let frame = FrameUniform {
            view: view.to_cols_array_2d(),
            projection: scene.projection.to_cols_array_2d(),
            view_projection: view_projection.to_cols_array_2d(),
            inverse_view_projection: inverse_view_projection.to_cols_array_2d(),
            camera: camera.extend(1.0).to_array(),
            sun: sun.extend(0.0).to_array(),
            fog_colour: byte(fog.colour),
            zenith: byte(fog.sky),
            fog_range: [fog.start, fog.end, fog.density, if fog.exponential { 1.0 } else { 0.0 }],
            screen: [width as f32, height as f32, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&frame));

        if let Some(track) = track {
            self.collect(track.0, None, None, &view, &planes, view_sign);
        }
        for car in cars {
            self.collect(car.model.0, Some(&car.transform), Some(car), &view, &planes, view_sign);
        }
        // Contact shadows for cars without a shadow mesh.
        let mut contacts = Vec::new();
        for car in cars {
            let has_shadow = self.models[car.model.0]
                .geometry
                .batches
                .iter()
                .any(|b| b.material.pass == Pass::Shadow);
            if has_shadow {
                continue;
            }
            let bounds = self.models[car.model.0].geometry.bounds;
            let footprint = Vec3::new(
                (bounds.min.x + bounds.max.x) / 2.0,
                0.0,
                (bounds.min.z + bounds.max.z) / 2.0,
            );
            let center = car.transform.transform_point3(footprint);
            let half_width = (bounds.max.x - bounds.min.x) * 0.64;
            let half_length = (bounds.max.z - bounds.min.z) * 0.59;
            let mut model = car.transform;
            model.x_axis = Vec4::new(model.x_axis.x * half_width, 0.0, model.x_axis.z * half_width, 0.0);
            model.y_axis = Vec4::new(0.0, 1.0, 0.0, 0.0);
            model.z_axis = Vec4::new(model.z_axis.x * half_length, 0.0, model.z_axis.z * half_length, 0.0);
            model.w_axis = Vec4::new(center.x, car.ground_y + 0.025, center.z, 1.0);
            let uniform = DrawUniform {
                model: model.to_cols_array_2d(),
                ..Zeroable::zeroed()
            };
            contacts.push(self.push_draw(uniform));
        }

        let models = &self.models;
        let key_of = |d: &DrawItem| (d.car, d.model, d.textures, d.pipeline.clockwise);
        let mut opaque: Vec<&DrawItem> = self.draws.iter().filter(|d| d.pipeline.kind == Kind::Opaque).collect();
        opaque.sort_by_key(|a| key_of(a));
        let shadow: Vec<&DrawItem> = self.draws.iter().filter(|d| d.pipeline.kind == Kind::Shadow).collect();
        let mut alpha: Vec<&DrawItem> = self
            .draws
            .iter()
            .filter(|d| matches!(d.pipeline.kind, Kind::Alpha | Kind::Additive))
            .collect();
        alpha.sort_by(|a, b| b.depth.total_cmp(&a.depth));

        // Uniforms.
        let needed = self.uniforms.len() as u64;
        if needed > self.draw_capacity {
            let capacity = needed.next_power_of_two();
            let (buffer, group) = Self::draw_buffer(&self.device, &self.draw_layout, capacity);
            self.draw_buffer = buffer;
            self.draw_group = group;
            self.draw_capacity = capacity;
        }
        let mut bytes = vec![0u8; (needed * DRAW_STRIDE) as usize];
        for (i, uniform) in self.uniforms.iter().enumerate() {
            let at = i * DRAW_STRIDE as usize;
            bytes[at..at + size_of::<DrawUniform>()].copy_from_slice(bytemuck::bytes_of(uniform));
        }
        if !bytes.is_empty() {
            self.queue.write_buffer(&self.draw_buffer, 0, &bytes);
        }

        // Overlay vertices.
        let mut overlay_vertices: Vec<OverlayVertex> = Vec::with_capacity(overlay.len() * 6);
        for quad in overlay {
            let (x0, y0, x1, y1) = (quad.x, quad.y, quad.x + quad.width, quad.y + quad.height);
            let [u0, v0, u1, v1] = if quad.texture == OverlayTexture::None {
                [0.0, 0.0, 1.0, 1.0]
            } else {
                quad.uv
            };
            let corner = |x, y, u, v| OverlayVertex {
                position: [x, y],
                uv: [u, v],
                colour: quad.colour,
            };
            overlay_vertices.extend_from_slice(&[
                corner(x0, y0, u0, v0),
                corner(x1, y0, u1, v0),
                corner(x1, y1, u1, v1),
                corner(x0, y0, u0, v0),
                corner(x1, y1, u1, v1),
                corner(x0, y1, u0, v1),
            ]);
        }
        if !overlay_vertices.is_empty() {
            let size = (overlay_vertices.len() * size_of::<OverlayVertex>()) as u64;
            if self
                .overlay_buffer
                .as_ref()
                .is_none_or(|(_, capacity)| *capacity < size)
            {
                let capacity = size.next_power_of_two();
                let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("overlay"),
                    size: capacity,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.overlay_buffer = Some((buffer, capacity));
            }
            let (buffer, _) = self.overlay_buffer.as_ref().expect("allocated above");
            self.queue
                .write_buffer(buffer, 0, bytemuck::cast_slice(&overlay_vertices));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        let draws;
        let triangles;
        {
            let (depth_view, _, _) = self.depth.as_ref().expect("ensured above");
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_bind_group(1, &self.draw_group, &[0]);
            pass.set_bind_group(2, &self.white_group, &[]);
            let draw_overlay = |pass: &mut wgpu::RenderPass<'_>| {
                let Some((buffer, _)) = &self.overlay_buffer else {
                    return;
                };
                if overlay_vertices.is_empty() {
                    return;
                }
                pass.set_pipeline(&self.overlay);
                pass.set_bind_group(1, &self.draw_group, &[0]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                let group_of = |quad: &OverlayQuad| match quad.texture {
                    OverlayTexture::Font => self.font_group.as_ref(),
                    OverlayTexture::Image(image) => self.overlay_images.get(image.0 as usize).and_then(Option::as_ref),
                    OverlayTexture::None => None,
                };
                let mut start = 0u32;
                while (start as usize) < overlay.len() {
                    let texture = overlay[start as usize].texture;
                    let mut end = start + 1;
                    while (end as usize) < overlay.len() && overlay[end as usize].texture == texture {
                        end += 1;
                    }
                    let group = group_of(&overlay[start as usize]).unwrap_or(&self.white_group);
                    pass.set_bind_group(2, group, &[]);
                    pass.draw(start * 6..end * 6, 0..1);
                    start = end;
                }
            };
            match inset {
                None => {
                    pass.set_pipeline(&self.sky);
                    pass.draw(0..3, 0..1);
                }
                Some([x, y, w, h]) => {
                    // The overlay first (it writes no depth), then the scene in its viewport over it.
                    draw_overlay(&mut pass);
                    pass.set_bind_group(2, &self.white_group, &[]);
                    pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
                    pass.set_scissor_rect(x, y, w, h);
                }
            }

            let mut binder = Binder::default();
            let mut counts = (0usize, 0u64);
            for item in opaque.iter().chain(&shadow) {
                binder.draw(&mut pass, models, &self.pipelines, &self.draw_group, item, &mut counts);
            }
            if !contacts.is_empty() {
                pass.set_pipeline(&self.contact);
                binder.pipeline = None;
                for slot in &contacts {
                    pass.set_bind_group(1, &self.draw_group, &[(u64::from(*slot) * DRAW_STRIDE) as u32]);
                    pass.draw(0..4, 0..1);
                }
            }
            for item in &alpha {
                binder.draw(&mut pass, models, &self.pipelines, &self.draw_group, item, &mut counts);
            }
            (draws, triangles) = counts;
            if inset.is_none() {
                draw_overlay(&mut pass);
            } else {
                // Leave the whole target set: wgpu's GL backend presents a WebGL canvas with a blit that the last
                // scissor rect still cuts.
                pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
                pass.set_scissor_rect(0, 0, width, height);
            }
        }
        self.queue.submit([encoder.finish()]);
        self.stats.draws = draws;
        self.stats.triangles = triangles;
        let _ = (&self.shader, &self.layout);
    }
}
