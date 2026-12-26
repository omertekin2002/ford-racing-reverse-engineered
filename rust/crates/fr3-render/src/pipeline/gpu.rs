//! Device objects that all passes share, by their Direct3D names: textures with the original's mip and sampler rules,
//! targets, blend and depth states, shaders with constant registers, and the [`Frame`] that records the draws of a
//! frame in order.
//!
//! A pass fills a [`Draw`] and hands it to [`Frame::draw`]. Each draw carries its own [`Constants`], 32 registers of four
//! floats. The vertex shaders of the original read the same register numbers (`render-cars.md` 4.2, 4.3), so formulas can
//! be copied from the listings. Registers 18 and 19 belong to the pipeline: alpha reference, fog switch, LOD bias, fog
//! colour.
//!
//! A module adds its own shaders with [`Gpu::module`]: the source is appended to `common.wgsl`, which declares the
//! constants, the three textures and helpers for alpha test, fog and screen vertices.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

pub use wgpu::BlendFactor as Factor;
pub use wgpu::ColorWrites as Write;

/// Format of every picture that the game draws into: eight bits a channel, no sRGB conversion anywhere.
pub const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Format of the depth buffers.
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
/// Textures that a draw can use.
pub const STAGES: usize = 3;

const REGISTERS: usize = 32;

/// The constant registers of one draw, as the shaders see them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Constants(pub [[f32; 4]; REGISTERS]);

impl Default for Constants {
    fn default() -> Self {
        let mut c = [[0.0; 4]; REGISTERS];
        c[18] = [-1.0, 0.0, 0.0, 0.0];
        Self(c)
    }
}

impl Constants {
    /// Writes rows into consecutive registers.
    pub fn set(&mut self, register: usize, rows: &[[f32; 4]]) {
        self.0[register..register + rows.len()].copy_from_slice(rows);
    }

    /// ALPHATESTENABLE with GREATEREQUAL: pixels with an alpha below `reference / 255` are dropped.
    pub fn alpha_test(&mut self, reference: u8) {
        self.0[18][0] = f32::from(reference) / 255.0;
    }

    /// The same with GREATER. The alpha of a pixel between two texels has more than eight bits.
    pub fn alpha_test_above(&mut self, reference: u8) {
        self.0[18][0] = (f32::from(reference) / 255.0).next_up();
    }

    /// Switches the alpha test off.
    pub fn no_alpha_test(&mut self) {
        self.0[18][0] = -1.0;
    }

    /// FOGENABLE with this colour; the vertex shader gives the amount.
    pub fn fog(&mut self, colour: [f32; 3]) {
        self.0[18][1] = 1.0;
        self.0[19] = [colour[0], colour[1], colour[2], 1.0];
    }

    /// MIPMAPLODBIAS of stage 0.
    pub fn lod_bias(&mut self, bias: f32) {
        self.0[18][2] = bias;
    }
}

/// CULLMODE, as the direction of the triangles that are dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cull {
    /// Both sides are drawn.
    None,
    /// Clockwise triangles are dropped: mirrored objects.
    Clockwise,
    /// Counter-clockwise triangles are dropped: the normal case.
    #[default]
    CounterClockwise,
}

/// The render states that decide a pipeline. Alpha test and fog are in the [`Constants`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct State {
    /// ZENABLE; the function is always LESSEQUAL.
    pub z: bool,
    /// ZWRITEENABLE. Has no effect while `z` is off.
    pub z_write: bool,
    /// CULLMODE.
    pub cull: Cull,
    /// ALPHABLENDENABLE with SRCBLEND and DESTBLEND; they hold for the alpha channel too.
    pub blend: Option<(Factor, Factor)>,
    /// COLORWRITEENABLE.
    pub write: Write,
    /// Triangles come as a strip.
    pub strip: bool,
}

impl State {
    /// Opaque surfaces: Z test and write, back faces culled, no blending, colour only (COLORWRITEENABLE 7).
    pub const OPAQUE: Self = Self {
        z: true,
        z_write: true,
        cull: Cull::CounterClockwise,
        blend: None,
        write: Write::COLOR,
        strip: false,
    };
    /// A quad over everything: no Z, no culling, no blending, colour only.
    pub const SCREEN: Self = Self {
        z: false,
        z_write: false,
        cull: Cull::None,
        ..Self::OPAQUE
    };

    /// With blending.
    #[must_use]
    pub const fn blend(self, source: Factor, destination: Factor) -> Self {
        Self {
            blend: Some((source, destination)),
            ..self
        }
    }

    /// With SRCALPHA, INVSRCALPHA.
    #[must_use]
    pub const fn alpha(self) -> Self {
        self.blend(Factor::SrcAlpha, Factor::OneMinusSrcAlpha)
    }

    /// With ONE, ONE.
    #[must_use]
    pub const fn add(self) -> Self {
        self.blend(Factor::One, Factor::One)
    }

    /// With another write mask.
    #[must_use]
    pub const fn write(self, write: Write) -> Self {
        Self { write, ..self }
    }

    /// With another Z write setting.
    #[must_use]
    pub const fn z_write(self, z_write: bool) -> Self {
        Self { z_write, ..self }
    }

    /// With another cull mode.
    #[must_use]
    pub const fn cull(self, cull: Cull) -> Self {
        Self { cull, ..self }
    }
}

/// How a vertex buffer is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    /// [`MeshVertex`].
    Mesh,
    /// [`ScreenVertex`].
    Screen,
    /// [`WorldVertex`].
    World,
}

/// A vertex of a model. Locations 0 position, 1 normal, 2 colour (RGBA), 3 to 5 texture coordinates.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MeshVertex {
    /// Position.
    pub position: [f32; 3],
    /// Normal, of lit parts.
    pub normal: [f32; 3],
    /// R, G, B, A of prelit parts.
    pub colour: [u8; 4],
    /// Up to three sets.
    pub uv: [[f32; 2]; 3],
}

/// A vertex in pixels (D3DFVF_XYZRHW). Locations 0 position, 1 colour (BGRA, swap in the shader), 2 texture coordinate.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ScreenVertex {
    /// x, y in Direct3D 9 pixels (centres at whole numbers), z, 1 / w.
    pub position: [f32; 4],
    /// ARGB.
    pub colour: u32,
    /// Texture coordinate.
    pub uv: [f32; 2],
}

/// A vertex in the world with a colour. Locations as [`ScreenVertex`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct WorldVertex {
    /// Position.
    pub position: [f32; 3],
    /// ARGB.
    pub colour: u32,
    /// Texture coordinate.
    pub uv: [f32; 2],
}

/// A vertex type of a dynamic buffer.
pub trait Vertex: Pod {
    /// Its layout.
    const LAYOUT: Layout;
}
impl Vertex for MeshVertex {
    const LAYOUT: Layout = Layout::Mesh;
}
impl Vertex for ScreenVertex {
    const LAYOUT: Layout = Layout::Screen;
}
impl Vertex for WorldVertex {
    const LAYOUT: Layout = Layout::World;
}

/// A corner of a triangle that a frame has made, for tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    /// Pixels, depth, 1 / w; or a world position.
    pub position: [f32; 4],
    /// ARGB.
    pub colour: u32,
    /// Texture coordinate.
    pub uv: [f32; 2],
}

/// A shader module that was added with [`Gpu::module`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Module(u32);

impl Module {
    /// `common.wgsl` itself: `screen_vs`, `world_vs`, `texture_fs`, `colour_fs`.
    pub const COMMON: Self = Self(0);
}

/// A vertex and a fragment entry point of one module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shader {
    /// Module.
    pub module: Module,
    /// Vertex entry point.
    pub vs: &'static str,
    /// Fragment entry point.
    pub fs: &'static str,
}

impl Shader {
    /// Texture times colour, vertices in pixels.
    pub const TEXTURE: Self = Self {
        module: Module::COMMON,
        vs: "screen_vs",
        fs: "texture_fs",
    };
    /// Texture times colour, vertices in the world.
    pub const TEXTURE_WORLD: Self = Self {
        vs: "world_vs",
        ..Self::TEXTURE
    };
}

/// A texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TexId(u32);

impl TexId {
    /// 8x8 white: takes the place of a missing base texture (0x63a030).
    pub const WHITE: Self = Self(0);
    /// 8x8 black (0x63a034).
    pub const BLACK: Self = Self(1);
}

/// Sampler states of a stage (`render-world.md` 4.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sampler {
    /// ADDRESSU is CLAMP, else WRAP.
    pub clamp_u: bool,
    /// ADDRESSV is CLAMP, else WRAP.
    pub clamp_v: bool,
    /// Linear between texels, else the nearest one.
    pub linear: bool,
    /// Mip maps with linear steps between them, else the top level only.
    ///
    /// There is no anisotropy: the plugin turns every linear min filter into an anisotropic one and sets
    /// MAXANISOTROPY to 16, but the game sets it back to 1 after it has created or reset the device (0x415a08).
    pub mips: bool,
}

impl Sampler {
    /// Linear, clamped, top level only: pictures that were drawn, full-screen effects.
    pub const CLAMP: Self = Self {
        clamp_u: true,
        clamp_v: true,
        linear: true,
        mips: false,
    };
    /// Linear, wrapped, top level only.
    pub const WRAP: Self = Self {
        clamp_u: false,
        clamp_v: false,
        ..Self::CLAMP
    };

    /// From the flag word of `textures.DXT` (0x44280a..0x4428d9).
    pub const fn from_flags(flags: u32) -> Self {
        Self {
            clamp_u: flags & 0x20 != 0,
            clamp_v: flags & 0x40 != 0,
            linear: flags & 0x80 != 0,
            mips: flags & 0x100 != 0,
        }
    }
}

/// Vertex and index buffer of a model set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(u32);

/// What a draw takes its triangles from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geometry {
    /// Indices of a [`MeshId`].
    Mesh {
        /// Buffers.
        mesh: MeshId,
        /// First index.
        first: u32,
        /// Number of indices.
        count: u32,
    },
    /// Vertices of this frame, from [`Frame::vertices`].
    Vertices {
        /// Layout.
        layout: Layout,
        /// First byte in the frame's vertex buffer.
        offset: u64,
        /// Number of vertices.
        count: u32,
    },
    /// Vertices of this frame, drawn through [`Frame::indices`].
    Indexed {
        /// Layout.
        layout: Layout,
        /// First byte in the frame's vertex buffer.
        offset: u64,
        /// First index in the frame's index buffer.
        first: u32,
        /// Number of indices.
        count: u32,
    },
}

/// One draw call with everything it depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Draw {
    /// Shaders.
    pub shader: Shader,
    /// Render states.
    pub state: State,
    /// Constant registers.
    pub constants: Constants,
    /// Texture stages.
    pub textures: [(TexId, Sampler); STAGES],
    /// Triangles.
    pub geometry: Geometry,
}

/// A picture that can be drawn into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target(u32);

impl Target {
    /// The back buffer of the original: window size, with its alpha channel and depth.
    pub const MAIN: Self = Self(0);
}

struct TextureEntry {
    view: wgpu::TextureView,
    size: [u32; 2],
    label: String,
}

struct TargetEntry {
    view: wgpu::TextureView,
    depth: Option<wgpu::TextureView>,
    size: [u32; 2],
    texture: TexId,
    depth_texture: Option<wgpu::Texture>,
}

struct MeshEntry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PipelineKey {
    shader: Shader,
    state: State,
    layout: Layout,
    depth: bool,
    format: wgpu::TextureFormat,
}

type StageKey = [(TexId, Sampler); STAGES];

/// Pixels for a new texture.
pub enum Pixels<'a> {
    /// R, G, B, A.
    Rgba(Vec<Vec<u8>>),
    /// DXT1 blocks (BC1).
    Dxt1(Vec<&'a [u8]>),
    /// DXT3 blocks (BC2).
    Dxt3(Vec<&'a [u8]>),
}

/// A quick hash for the keys that are looked up with every draw.
#[derive(Clone, Copy, Default)]
struct Quick(u64);

impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        // the table takes its place from the low bits
        self.0 ^ self.0 >> 32
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, x: u8) {
        self.write_u64(x.into());
    }

    fn write_u32(&mut self, x: u32) {
        self.write_u64(x.into());
    }

    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, x: usize) {
        self.write_u64(x as u64);
    }

    fn write_isize(&mut self, x: isize) {
        self.write_u64(x as u64);
    }
}

type QuickMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Quick>>;

/// The device with all textures, meshes, targets and pipelines.
pub struct Gpu {
    /// Device.
    pub device: wgpu::Device,
    /// Queue.
    pub queue: wgpu::Queue,
    constants_layout: wgpu::BindGroupLayout,
    stage_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    modules: Vec<wgpu::ShaderModule>,
    /// Sources of the modules, without the common part.
    sources: Vec<&'static str>,
    pipelines: QuickMap<PipelineKey, wgpu::RenderPipeline>,
    textures: Vec<Option<TextureEntry>>,
    samplers: HashMap<Sampler, wgpu::Sampler>,
    stages: QuickMap<StageKey, wgpu::BindGroup>,
    meshes: Vec<Option<MeshEntry>>,
    targets: Vec<TargetEntry>,
    constants: wgpu::Buffer,
    constants_group: wgpu::BindGroup,
    constants_stride: usize,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Constants, vertices and indices of the frame before: the next one takes their memory.
    spare: (Vec<u8>, Vec<u8>, Vec<u32>),
}

impl Gpu {
    /// Creates the shared objects. The main target starts at 1x1; [`Gpu::resize`] gives it its size.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let constants_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("constants"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(size_of::<Constants>() as u64),
                },
                count: None,
            }],
        });
        let stage_entries: Vec<_> = (0..STAGES as u32)
            .flat_map(|stage| {
                [
                    wgpu::BindGroupLayoutEntry {
                        binding: stage * 2,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: stage * 2 + 1,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ]
            })
            .collect();
        let stage_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stages"),
            entries: &stage_entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("draw"),
            bind_group_layouts: &[Some(&constants_layout), Some(&stage_layout)],
            immediate_size: 0,
        });
        let align = device.limits().min_uniform_buffer_offset_alignment as usize;
        let constants_stride = size_of::<Constants>().next_multiple_of(align);
        let (constants, constants_group) = constants_buffer(device, &constants_layout, constants_stride, 256);
        let mut gpu = Self {
            device: device.clone(),
            queue: queue.clone(),
            constants_layout,
            stage_layout,
            pipeline_layout,
            modules: Vec::new(),
            sources: Vec::new(),
            pipelines: QuickMap::default(),
            textures: Vec::new(),
            samplers: HashMap::new(),
            stages: QuickMap::default(),
            meshes: Vec::new(),
            targets: Vec::new(),
            constants,
            constants_group,
            constants_stride,
            vertices: frame_buffer(device, wgpu::BufferUsages::VERTEX, 1 << 16),
            indices: frame_buffer(device, wgpu::BufferUsages::INDEX, 1 << 12),
            spare: Default::default(),
        };
        gpu.module("");
        gpu.texture("white", [8, 8], &Pixels::Rgba(vec![vec![255; 256]]));
        gpu.texture("black", [8, 8], &Pixels::Rgba(vec![[0, 0, 0, 255].repeat(64)]));
        gpu.target("main", [1, 1], true);
        gpu
    }

    /// Whether block-compressed textures can be uploaded as they are.
    pub fn block_textures(&self) -> bool {
        self.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    }

    /// Compiles a module: `common.wgsl` followed by `source`. The same source gives the same module.
    pub fn module(&mut self, source: &'static str) -> Module {
        if let Some(known) = self.sources.iter().position(|s| *s == source) {
            return Module(known as u32);
        }
        self.sources.push(source);
        let source = format!("{}\n{source}", include_str!("common.wgsl"));
        self.modules
            .push(self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("pipeline"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            }));
        Module(self.modules.len() as u32 - 1)
    }

    /// Creates a texture from its levels, largest first; each has half the size of the one before.
    pub fn texture(&mut self, label: &str, size: [u32; 2], pixels: &Pixels<'_>) -> TexId {
        let (format, levels): (_, Vec<&[u8]>) = match pixels {
            Pixels::Rgba(levels) => (COLOUR, levels.iter().map(Vec::as_slice).collect()),
            Pixels::Dxt1(levels) => (wgpu::TextureFormat::Bc1RgbaUnorm, levels.clone()),
            Pixels::Dxt3(levels) => (wgpu::TextureFormat::Bc2RgbaUnorm, levels.clone()),
        };
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(size),
                mip_level_count: levels.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &levels.concat(),
        );
        let view = texture.create_view(&Default::default());
        self.add_texture(TextureEntry {
            view,
            size,
            label: label.to_owned(),
        })
    }

    fn add_texture(&mut self, entry: TextureEntry) -> TexId {
        let free = self.textures.iter().position(Option::is_none);
        let at = free.unwrap_or_else(|| {
            self.textures.push(None);
            self.textures.len() - 1
        });
        self.textures[at] = Some(entry);
        TexId(at as u32)
    }

    /// Width and height of a texture.
    pub fn texture_size(&self, id: TexId) -> [u32; 2] {
        self.textures[id.0 as usize].as_ref().map_or([1, 1], |t| t.size)
    }

    /// What a texture was called when it was made: for one of a model set `DIRECTORY#NUMBER NAME`.
    pub fn texture_label(&self, id: TexId) -> &str {
        self.textures[id.0 as usize].as_ref().map_or("", |t| &t.label)
    }

    /// Gives textures back.
    pub fn free_textures(&mut self, ids: &[TexId]) {
        for id in ids.iter().filter(|id| id.0 > 1) {
            self.textures[id.0 as usize] = None;
        }
        self.stages.retain(|key, _| key.iter().all(|(id, _)| !ids.contains(id)));
    }

    /// Creates the buffers of a model set.
    pub fn mesh(&mut self, vertices: &[MeshVertex], indices: &[u32]) -> MeshId {
        // not a buffer that is mapped when it is made: that one ends the program when the graphics card has just been lost
        let buffer = |label, contents: &[u8], usage| {
            // An empty buffer cannot be bound.
            let contents = if contents.is_empty() { &[0; 64][..] } else { contents };
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: contents.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&buffer, 0, contents);
            buffer
        };
        let entry = MeshEntry {
            vertices: buffer(
                "mesh vertices",
                bytemuck::cast_slice(vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer("mesh indices", bytemuck::cast_slice(indices), wgpu::BufferUsages::INDEX),
        };
        let free = self.meshes.iter().position(Option::is_none);
        let at = free.unwrap_or_else(|| {
            self.meshes.push(None);
            self.meshes.len() - 1
        });
        self.meshes[at] = Some(entry);
        MeshId(at as u32)
    }

    /// Gives the buffers of a model set back.
    pub fn free_mesh(&mut self, id: MeshId) {
        self.meshes[id.0 as usize] = None;
    }

    /// Creates a picture to draw into, with a depth buffer if wanted.
    pub fn target(&mut self, label: &str, size: [u32; 2], depth: bool) -> Target {
        let (view, sampled, depth_texture) = self.target_views(label, size, depth);
        let texture = self.add_texture(TextureEntry {
            view: sampled,
            size,
            label: label.to_owned(),
        });
        self.targets.push(TargetEntry {
            view,
            depth: depth_texture.as_ref().map(|t| t.create_view(&Default::default())),
            size,
            texture,
            depth_texture,
        });
        Target(self.targets.len() as u32 - 1)
    }

    fn target_views(
        &self,
        label: &str,
        size: [u32; 2],
        depth: bool,
    ) -> (wgpu::TextureView, wgpu::TextureView, Option<wgpu::Texture>) {
        let texture = |format| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let colour = texture(COLOUR);
        (
            colour.create_view(&Default::default()),
            colour.create_view(&Default::default()),
            depth.then(|| texture(DEPTH)),
        )
    }

    /// Gives a target another size; its [`TexId`] stays.
    pub fn resize(&mut self, target: Target, size: [u32; 2]) {
        let entry = &self.targets[target.0 as usize];
        if entry.size == size {
            return;
        }
        let (texture, has_depth) = (entry.texture, entry.depth.is_some());
        let (view, sampled, depth_texture) = self.target_views("target", size, has_depth);
        let label = self.texture_label(texture).to_owned();
        self.textures[texture.0 as usize] = Some(TextureEntry {
            view: sampled,
            size,
            label,
        });
        self.stages.retain(|key, _| key.iter().all(|(id, _)| *id != texture));
        self.targets[target.0 as usize] = TargetEntry {
            view,
            depth: depth_texture.as_ref().map(|t| t.create_view(&Default::default())),
            size,
            texture,
            depth_texture,
        };
    }

    /// The picture of a target as a texture. A draw into the target itself cannot use it.
    pub fn target_texture(&self, target: Target) -> TexId {
        self.targets[target.0 as usize].texture
    }

    /// Size of a target.
    pub fn target_size(&self, target: Target) -> [u32; 2] {
        self.targets[target.0 as usize].size
    }

    /// The depth texture of a target, for passes that build their own bindings.
    pub(crate) fn depth_texture(&self, target: Target) -> Option<&wgpu::Texture> {
        self.targets[target.0 as usize].depth_texture.as_ref()
    }

    fn prepare_stages(&mut self, key: &StageKey) {
        if self.stages.contains_key(key) {
            return;
        }
        for (_, sampler) in key {
            self.samplers
                .entry(*sampler)
                .or_insert_with(|| create_sampler(&self.device, *sampler));
        }
        let fallback = self.textures[0].as_ref().expect("the white texture");
        let entries: Vec<_> = key
            .iter()
            .enumerate()
            .flat_map(|(stage, (id, sampler))| {
                let texture = self.textures[id.0 as usize].as_ref().unwrap_or(fallback);
                [
                    wgpu::BindGroupEntry {
                        binding: stage as u32 * 2,
                        resource: wgpu::BindingResource::TextureView(&texture.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: stage as u32 * 2 + 1,
                        resource: wgpu::BindingResource::Sampler(&self.samplers[sampler]),
                    },
                ]
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.stage_layout,
            entries: &entries,
        });
        self.stages.insert(*key, group);
    }

    fn prepare_pipeline(&mut self, key: PipelineKey) {
        if self.pipelines.contains_key(&key) {
            return;
        }
        let mesh = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Unorm8x4, 3 => Float32x2, 4 => Float32x2, 5 => Float32x2
        ];
        let screen = wgpu::vertex_attr_array![0 => Float32x4, 1 => Unorm8x4, 2 => Float32x2];
        let world = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Float32x2];
        let (stride, attributes): (usize, &[wgpu::VertexAttribute]) = match key.layout {
            Layout::Mesh => (size_of::<MeshVertex>(), &mesh),
            Layout::Screen => (size_of::<ScreenVertex>(), &screen),
            Layout::World => (size_of::<WorldVertex>(), &world),
        };
        let module = &self.modules[key.shader.module.0 as usize];
        let state = key.state;
        let blend = state.blend.map(|(src_factor, dst_factor)| {
            let component = wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation: wgpu::BlendOperation::Add,
            };
            wgpu::BlendState {
                color: component,
                alpha: component,
            }
        });
        let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(key.shader.vs),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(key.shader.vs),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: stride as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: if state.strip {
                    wgpu::PrimitiveTopology::TriangleStrip
                } else {
                    wgpu::PrimitiveTopology::TriangleList
                },
                front_face: if state.cull == Cull::Clockwise {
                    wgpu::FrontFace::Ccw
                } else {
                    wgpu::FrontFace::Cw
                },
                cull_mode: (state.cull != Cull::None).then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: key.depth.then(|| wgpu::DepthStencilState {
                format: DEPTH,
                // Direct3D writes no depth while ZENABLE is off.
                depth_write_enabled: Some(state.z && state.z_write),
                depth_compare: Some(if state.z {
                    wgpu::CompareFunction::LessEqual
                } else {
                    wgpu::CompareFunction::Always
                }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(key.shader.fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: key.format,
                    blend,
                    write_mask: state.write,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert(key, pipeline);
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    }
}

fn frame_buffer(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("frame"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn constants_buffer(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    stride: usize,
    draws: usize,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = frame_buffer(device, wgpu::BufferUsages::UNIFORM, (stride * draws) as u64);
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("constants"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size_of::<Constants>() as u64),
            }),
        }],
    });
    (buffer, group)
}

fn create_sampler(device: &wgpu::Device, s: Sampler) -> wgpu::Sampler {
    let address = |clamp| {
        if clamp {
            wgpu::AddressMode::ClampToEdge
        } else {
            wgpu::AddressMode::Repeat
        }
    };
    let filter = if s.linear {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: None,
        address_mode_u: address(s.clamp_u),
        address_mode_v: address(s.clamp_v),
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: if s.mips {
            wgpu::MipmapFilterMode::Linear
        } else {
            wgpu::MipmapFilterMode::Nearest
        },
        lod_max_clamp: if s.mips { 32.0 } else { 0.0 },
        ..Default::default()
    })
}

enum Command {
    Viewport([f32; 4]),
    Scissor([u32; 4]),
    Draw(Box<Recorded>),
    Custom(Box<Custom>),
}

/// A draw with bindings of its own.
struct Custom {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    geometry: Geometry,
}

struct Recorded {
    pass: u8,
    shader: Shader,
    state: State,
    stages: StageKey,
    geometry: Geometry,
    constants: usize,
}

struct Pass {
    target: Target,
    clear_colour: Option<wgpu::Color>,
    clear_depth: bool,
    commands: Vec<Command>,
}

/// Numbers of the last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Draw calls.
    pub draws: usize,
    /// Triangles.
    pub triangles: usize,
    /// Render passes.
    pub passes: usize,
}

/// Records the draws of a frame in the order in which they are given, and submits them at the end.
pub struct Frame<'g> {
    /// The device objects.
    pub gpu: &'g mut Gpu,
    constants: Vec<u8>,
    vertices: Vec<u8>,
    indices: Vec<u32>,
    passes: Vec<Pass>,
    stats: Stats,
    /// Number of the pass of 0x51a750 that draws at present; [`Frame::recorded`] repeats it.
    pub pass: u8,
    /// Width, height, left and top of the viewport, for register 20.
    viewport: [f32; 4],
}

impl<'g> Frame<'g> {
    /// Starts a frame whose main target has this size.
    pub fn new(gpu: &'g mut Gpu, size: [u32; 2]) -> Self {
        gpu.resize(Target::MAIN, [size[0].max(1), size[1].max(1)]);
        let (constants, vertices, indices) = std::mem::take(&mut gpu.spare);
        Self {
            gpu,
            constants,
            vertices,
            indices,
            passes: Vec::new(),
            stats: Stats::default(),
            pass: 0,
            viewport: [1.0, 1.0, 0.0, 0.0],
        }
    }

    /// All draws so far with their pass and target, for tests against the call list of the original.
    pub fn recorded(&self) -> impl Iterator<Item = (u8, Target, Draw)> + '_ {
        let stride = self.gpu.constants_stride;
        self.passes.iter().flat_map(move |pass| {
            pass.commands.iter().filter_map(move |command| match command {
                Command::Draw(d) => {
                    let at = d.constants * stride;
                    let bytes = &self.constants[at..at + size_of::<Constants>()];
                    let draw = Draw {
                        shader: d.shader,
                        state: d.state,
                        constants: bytemuck::pod_read_unaligned(bytes),
                        textures: d.stages,
                        geometry: d.geometry,
                    };
                    Some((d.pass, pass.target, draw))
                }
                _ => None,
            })
        })
    }

    /// Corners of the triangles of a draw that has vertices of this frame, three for each. Empty for a model.
    pub fn corners(&self, draw: &Draw) -> Vec<Corner> {
        let read = |layout: Layout, offset: u64, i: u32| {
            let vertex = |size: usize| {
                let at = offset as usize + i as usize * size;
                &self.vertices[at..at + size]
            };
            match layout {
                Layout::Screen => {
                    let v: ScreenVertex = bytemuck::pod_read_unaligned(vertex(size_of::<ScreenVertex>()));
                    Corner {
                        position: v.position,
                        colour: v.colour,
                        uv: v.uv,
                    }
                }
                Layout::World => {
                    let v: WorldVertex = bytemuck::pod_read_unaligned(vertex(size_of::<WorldVertex>()));
                    let [x, y, z] = v.position;
                    Corner {
                        position: [x, y, z, 1.0],
                        colour: v.colour,
                        uv: v.uv,
                    }
                }
                Layout::Mesh => Corner::default(),
            }
        };
        let list: Vec<Corner> = match draw.geometry {
            Geometry::Mesh { .. } => return Vec::new(),
            Geometry::Vertices { layout, offset, count } => (0..count).map(|i| read(layout, offset, i)).collect(),
            Geometry::Indexed {
                layout,
                offset,
                first,
                count,
            } => (first..first + count)
                .map(|i| read(layout, offset, self.indices[i as usize]))
                .collect(),
        };
        if !draw.state.strip {
            return list;
        }
        (0..list.len().saturating_sub(2))
            .flat_map(|i| {
                let turn = i % 2;
                [list[i + turn], list[i + 1 - turn], list[i + 2]]
            })
            .collect()
    }

    /// Sampler of stage 0 in the last draw. Some passes of the original set none and draw with what they find.
    pub fn last_sampler(&self) -> Option<Sampler> {
        self.passes.iter().rev().find_map(|pass| {
            pass.commands.iter().rev().find_map(|command| match command {
                Command::Draw(d) => Some(d.stages[0].1),
                _ => None,
            })
        })
    }

    /// SetRenderTarget: following draws go to this target. The whole target is the viewport until [`Frame::viewport`].
    pub fn target(&mut self, target: Target) {
        if self.passes.last().is_none_or(|p| p.target != target) {
            self.passes.push(Pass {
                target,
                clear_colour: None,
                clear_depth: false,
                commands: Vec::new(),
            });
        }
        let [w, h] = self.gpu.target_size(target);
        self.viewport([0, 0, w, h]);
    }

    /// The present target.
    pub fn current(&self) -> Option<Target> {
        self.passes.last().map(|p| p.target)
    }

    /// Size of the present target.
    pub fn size(&self) -> [u32; 2] {
        self.current().map_or([1, 1], |t| self.gpu.target_size(t))
    }

    /// SetViewport: left, top, width, height in pixels. Following draws fill it and end at its borders; vertices in pixels stay those of the target.
    pub fn viewport(&mut self, [x, y, w, h]: [u32; 4]) {
        let [tw, th] = self.size();
        self.viewport = [w, h, x, y].map(|n| n as f32);
        self.command(Command::Viewport([x, y, w, h].map(|n| n as f32)));
        let (x, y) = (x.min(tw), y.min(th));
        let rect = [x, y, w.min(tw - x), h.min(th - y)];
        self.command(Command::Scissor(rect));
    }

    fn command(&mut self, command: Command) {
        self.passes
            .last_mut()
            .expect("a target is set before anything is drawn")
            .commands
            .push(command);
    }

    /// Clear of the whole present target: colour (R, G, B, A) with alpha, and depth to 1. If something was drawn into the
    /// target since it was set, this begins a new pass.
    pub fn clear(&mut self, colour: Option<[f32; 4]>, depth: bool) {
        let target = self.current().expect("a target is set before it is cleared");
        let pass = self.passes.last().expect("checked above");
        if pass.commands.iter().any(|c| matches!(c, Command::Draw(_))) {
            self.passes.push(Pass {
                target,
                clear_colour: None,
                clear_depth: false,
                commands: Vec::new(),
            });
            self.target(target);
        }
        let pass = self.passes.last_mut().expect("pushed above");
        if let Some([r, g, b, a]) = colour {
            pass.clear_colour = Some(wgpu::Color {
                r: f64::from(r),
                g: f64::from(g),
                b: f64::from(b),
                a: f64::from(a),
            });
        }
        pass.clear_depth |= depth;
    }

    /// Adds vertices of this frame.
    pub fn vertices<V: Vertex>(&mut self, vertices: &[V]) -> Geometry {
        let offset = self.vertices.len() as u64;
        self.vertices.extend_from_slice(bytemuck::cast_slice(vertices));
        Geometry::Vertices {
            layout: V::LAYOUT,
            offset,
            count: vertices.len() as u32,
        }
    }

    /// Adds vertices of this frame that are drawn through indices.
    pub fn indexed<V: Vertex>(&mut self, vertices: &[V], indices: &[u32]) -> Geometry {
        let offset = self.vertices.len() as u64;
        self.vertices.extend_from_slice(bytemuck::cast_slice(vertices));
        let first = self.indices.len() as u32;
        self.indices.extend_from_slice(indices);
        Geometry::Indexed {
            layout: V::LAYOUT,
            offset,
            first,
            count: indices.len() as u32,
        }
    }

    /// Adds quads of this frame: four corners each, in turn around the quad.
    pub fn quads<V: Vertex>(&mut self, corners: &[V]) -> Geometry {
        let indices: Vec<u32> = (0..corners.len() as u32 / 4)
            .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q * 4 + i))
            .collect();
        self.indexed(corners, &indices)
    }

    /// Quads that the original draws as a list of six corners, `0 1 2, 2 3 0`: which corner of a triangle comes first shows in the last bit of what lies between them.
    pub fn quads_as_list<V: Vertex>(&mut self, corners: &[V]) -> Geometry {
        let indices: Vec<u32> = (0..corners.len() as u32 / 4)
            .flat_map(|q| [0, 1, 2, 2, 3, 0].map(|i| q * 4 + i))
            .collect();
        self.indexed(corners, &indices)
    }

    /// DrawIndexedPrimitive with all its states.
    pub fn draw(&mut self, draw: &Draw) {
        let count = match draw.geometry {
            Geometry::Mesh { count, .. } | Geometry::Vertices { count, .. } | Geometry::Indexed { count, .. } => count,
        };
        if count < 3 {
            return;
        }
        let index = self.constants.len() / self.gpu.constants_stride;
        let mut constants = draw.constants;
        constants.0[20] = self.viewport;
        self.constants.extend_from_slice(bytemuck::bytes_of(&constants));
        self.constants.resize((index + 1) * self.gpu.constants_stride, 0);
        self.stats.draws += 1;
        self.stats.triangles += if draw.state.strip { count - 2 } else { count / 3 } as usize;
        self.command(Command::Draw(Box::new(Recorded {
            pass: self.pass,
            shader: draw.shader,
            state: draw.state,
            stages: draw.textures,
            geometry: draw.geometry,
            constants: index,
        })));
    }

    /// Draws into `target` with a pipeline that has its own bindings: the group is set at 0. The target must not have a
    /// depth buffer. The present target is current again afterwards.
    pub fn custom(
        &mut self,
        target: Target,
        pipeline: wgpu::RenderPipeline,
        group: wgpu::BindGroup,
        geometry: Geometry,
    ) {
        let back = self.current();
        self.target(target);
        self.command(Command::Custom(Box::new(Custom {
            pipeline,
            group,
            geometry,
        })));
        if let Some(back) = back {
            self.target(back);
        }
    }

    /// A quad over a rectangle of pixels (left, top, right, bottom) with a colour (ARGB) and texture 0, no Z.
    pub fn screen_quad(
        &mut self,
        [x0, y0, x1, y1]: [f32; 4],
        uv: [f32; 4],
        colour: u32,
        state: State,
        texture: (TexId, Sampler),
    ) {
        let corner = |x, y, u, v| ScreenVertex {
            position: [x, y, 0.0, 1.0],
            colour,
            uv: [u, v],
        };
        let geometry = self.quads(&[
            corner(x0, y0, uv[0], uv[1]),
            corner(x1, y0, uv[2], uv[1]),
            corner(x1, y1, uv[2], uv[3]),
            corner(x0, y1, uv[0], uv[3]),
        ]);
        self.draw(&Draw {
            shader: Shader {
                module: Module::COMMON,
                vs: "screen_vs",
                fs: "texture_fs",
            },
            state,
            constants: Constants::default(),
            textures: [texture, (TexId::BLACK, Sampler::CLAMP), (TexId::BLACK, Sampler::CLAMP)],
            geometry,
        });
    }

    /// Submits everything. `present` gets the main target as a picture of `format`, if given.
    pub fn finish(mut self, present: Option<(&wgpu::TextureView, wgpu::TextureFormat)>) -> Stats {
        let gpu = self.gpu;
        let mut stats = self.stats;
        stats.passes = self.passes.len();
        // Buffers grow by doubling and never shrink.
        if gpu.constants.size() < self.constants.len() as u64 {
            let draws = (self.constants.len() / gpu.constants_stride).next_power_of_two();
            (gpu.constants, gpu.constants_group) =
                constants_buffer(&gpu.device, &gpu.constants_layout, gpu.constants_stride, draws);
        }
        if gpu.vertices.size() < self.vertices.len() as u64 {
            let size = (self.vertices.len() as u64).next_power_of_two();
            gpu.vertices = frame_buffer(&gpu.device, wgpu::BufferUsages::VERTEX, size);
        }
        if gpu.indices.size() < self.indices.len() as u64 * 4 {
            let size = (self.indices.len() as u64 * 4).next_power_of_two();
            gpu.indices = frame_buffer(&gpu.device, wgpu::BufferUsages::INDEX, size);
        }
        gpu.queue.write_buffer(&gpu.constants, 0, &self.constants);
        gpu.queue.write_buffer(&gpu.vertices, 0, &self.vertices);
        gpu.queue
            .write_buffer(&gpu.indices, 0, bytemuck::cast_slice(&self.indices));
        for pass in &self.passes {
            let depth = gpu.targets[pass.target.0 as usize].depth.is_some();
            for command in &pass.commands {
                if let Command::Draw(d) = command {
                    gpu.prepare_stages(&d.stages);
                    gpu.prepare_pipeline(pipeline_key(d, depth));
                }
            }
        }
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        for pass in &self.passes {
            encode_pass(gpu, &mut encoder, pass);
        }
        if let Some((view, format)) = present {
            encode_present(gpu, &mut encoder, view, format);
        }
        gpu.queue.submit([encoder.finish()]);
        self.constants.clear();
        self.vertices.clear();
        self.indices.clear();
        gpu.spare = (self.constants, self.vertices, self.indices);
        stats
    }
}

fn pipeline_key(d: &Recorded, depth: bool) -> PipelineKey {
    PipelineKey {
        shader: d.shader,
        state: d.state,
        layout: match d.geometry {
            Geometry::Mesh { .. } => Layout::Mesh,
            Geometry::Vertices { layout, .. } | Geometry::Indexed { layout, .. } => layout,
        },
        depth,
        format: COLOUR,
    }
}

fn encode_pass(gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, record: &Pass) {
    let target = &gpu.targets[record.target.0 as usize];
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &target.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: record.clear_colour.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: target
            .depth
            .as_ref()
            .map(|view| wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations {
                    load: if record.clear_depth {
                        wgpu::LoadOp::Clear(1.0)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let (mut pipeline, mut stages, mut mesh) = (None, None, None);
    let mut visible = true;
    for command in &record.commands {
        match command {
            Command::Viewport([x, y, w, h]) => pass.set_viewport(*x, *y, *w, *h, 0.0, 1.0),
            Command::Scissor([x, y, w, h]) => {
                visible = *w > 0 && *h > 0;
                if visible {
                    pass.set_scissor_rect(*x, *y, *w, *h);
                }
            }
            Command::Draw(_) if !visible => {}
            Command::Draw(d) => {
                let key = pipeline_key(d, target.depth.is_some());
                if pipeline != Some(key) {
                    pass.set_pipeline(&gpu.pipelines[&key]);
                    pipeline = Some(key);
                }
                if stages != Some(d.stages) {
                    pass.set_bind_group(1, &gpu.stages[&d.stages], &[]);
                    stages = Some(d.stages);
                }
                let offset = (d.constants * gpu.constants_stride) as u32;
                pass.set_bind_group(0, &gpu.constants_group, &[offset]);
                draw_geometry(gpu, &mut pass, d.geometry, &mut mesh);
            }
            Command::Custom(d) => {
                pass.set_pipeline(&d.pipeline);
                pass.set_bind_group(0, &d.group, &[]);
                draw_geometry(gpu, &mut pass, d.geometry, &mut mesh);
                (pipeline, stages) = (None, None);
            }
        }
    }
}

fn draw_geometry(gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, geometry: Geometry, mesh: &mut Option<MeshId>) {
    match geometry {
        Geometry::Mesh { mesh: id, first, count } => {
            let Some(entry) = &gpu.meshes[id.0 as usize] else {
                return;
            };
            if *mesh != Some(id) {
                pass.set_vertex_buffer(0, entry.vertices.slice(..));
                pass.set_index_buffer(entry.indices.slice(..), wgpu::IndexFormat::Uint32);
                *mesh = Some(id);
            }
            pass.draw_indexed(first..first + count, 0, 0..1);
        }
        Geometry::Vertices { offset, count, .. } => {
            pass.set_vertex_buffer(0, gpu.vertices.slice(offset..));
            *mesh = None;
            pass.draw(0..count, 0..1);
        }
        Geometry::Indexed {
            offset, first, count, ..
        } => {
            pass.set_vertex_buffer(0, gpu.vertices.slice(offset..));
            pass.set_index_buffer(gpu.indices.slice(..), wgpu::IndexFormat::Uint32);
            *mesh = None;
            pass.draw_indexed(first..first + count, 0, 0..1);
        }
    }
}

/// Copies the main target to a view of the window. A window format with sRGB conversion gets the inverse first.
fn encode_present(
    gpu: &mut Gpu,
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    format: wgpu::TextureFormat,
) {
    let shader = Shader {
        module: Module::COMMON,
        vs: "present_vs",
        fs: if format.remove_srgb_suffix() != format {
            "present_srgb_fs"
        } else {
            "present_fs"
        },
    };
    let key = PipelineKey {
        shader,
        state: State::SCREEN.write(Write::ALL),
        layout: Layout::Screen,
        depth: false,
        format,
    };
    let main = (gpu.target_texture(Target::MAIN), Sampler::CLAMP);
    let stages = [main, main, main];
    gpu.prepare_stages(&stages);
    gpu.prepare_pipeline(key);
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("present"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(&gpu.pipelines[&key]);
    pass.set_bind_group(0, &gpu.constants_group, &[0]);
    pass.set_bind_group(1, &gpu.stages[&stages], &[]);
    pass.set_vertex_buffer(0, gpu.vertices.slice(..));
    pass.draw(0..3, 0..1);
}
