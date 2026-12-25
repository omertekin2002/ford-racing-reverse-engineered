//! Flares: the sun, car lamps, street lamps (0x446520, 0x445c10, 0x446200, 0x447630, 0x447b70).
//!
//! The original asks the device with an occlusion query how many pixels of a small quad pass the Z test, and uses the
//! last answer that has arrived, so the brightness lags behind by a frame. Queries that count pixels do not exist on
//! WebGPU. Here a shader counts them: after the flares are drawn, each one writes its count into a pixel of a small
//! picture, and the vertex shader of the next frame reads it there.

use crate::pipeline::gpu::{
    Constants, Cull, Draw, Frame, Geometry, Gpu, Module, Sampler, ScreenVertex, Shader, State, Target, TexId, Write,
};
use crate::pipeline::math::dot;
use crate::pipeline::view::View;

/// Kinds with a texture and behaviour of their own (0x58299c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum FlareKind {
    /// Sized by the screen, tinted by its visibility.
    Sun = 0,
    /// Head light: seen from the front, fades with distance.
    Headlight = 2,
    /// Rear and brake light: likewise.
    Rearlight = 3,
}

impl FlareKind {
    /// Half size of the quad whose pixels are counted, on a 640x480 screen.
    const fn probe(self) -> f32 {
        match self {
            Self::Sun => 8.0,
            Self::Headlight | Self::Rearlight => 4.0,
        }
    }

    const fn directional(self) -> bool {
        !matches!(self, Self::Sun)
    }
}

/// A flare of this frame (0x46edd0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flare {
    /// Kind.
    pub kind: FlareKind,
    /// World position.
    pub position: [f32; 3],
    /// Direction in which the lamp shines; not used by the sun.
    pub direction: [f32; 3],
    /// ARGB.
    pub colour: u32,
    /// Half size: metres, or for the sun a part of the picture's height.
    pub size: f32,
    /// Number that this lamp has in every frame, below [`SLOTS`]: its visibility is remembered there.
    pub slot: usize,
}

/// Reflections in the lens, on the line from the sun through the middle of the picture (0x582908, 0x4472c0): which
/// of the two pictures, place (1 = sun, 0 = middle), half size as a part of the picture's width times the size of the sun, colour 0xBBGGRR.
const RINGS: [(usize, f32, f32, u32); 9] = [
    (1, 1.2, 0.21, 0x0028_5a7c),
    (0, 0.5, 0.32, 0x005c_2828),
    (0, 0.4, 0.17, 0x005a_5050),
    (0, 0.185, 0.1, 0x0040_4070),
    (0, 0.05, 0.01, 0x00c8_c8c8),
    (0, -0.18, 0.025, 0x0064_6464),
    (0, -0.48, 0.28, 0x000a_1928),
    (0, -0.55, 0.185, 0x0019_3c50),
    (1, -0.96, 0.6, 0x0018_281c),
];

/// Number of flares whose visibility can be remembered: the sun and six cars of up to 29 lamps (CHIEF250).
pub const SLOTS: usize = 256;

/// Slot of the sun. The slots from 1 on are free for lamps.
///
/// Both players of a split screen share the slots, since the original has one query for the sun (0x465440) and one for each lamp (0x4dde20): what
/// a view shows depends on the test before, which can be that of the other view a moment ago (0x447630). So the sun of player 1 vanishes when player 2's
/// stands over the picture, and there it shines through everything.
pub const SUN_SLOT: usize = 0;

/// Nearer than the lamp by this much, m: the depth at which its visibility is tested.
const NEARER: f32 = 1.5;

/// Draws flares and remembers how visible they were.
pub struct FlarePainter {
    module: Module,
    probe: Probe,
}

/// Counts the visible pixels of the probe quads. It binds the depth buffer, which other passes cannot.
struct Probe {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    counts: Target,
}

/// A flare on the screen.
struct Placed {
    flare: Flare,
    x: f32,
    y: f32,
    /// Depth of the point 1.5 m nearer.
    depth: f32,
    /// Distance along the view axis.
    z: f32,
}

impl FlarePainter {
    /// Compiles the shaders.
    pub fn new(gpu: &mut Gpu) -> Self {
        Self {
            module: gpu.module(include_str!("flare.wgsl")),
            probe: Probe::new(gpu),
        }
    }

    /// Projects a flare; `None` when its centre is behind the eye or too far outside the picture (0x446200).
    ///
    /// The original divides the place in the window by the size of the view and forgets where the view begins (0x4462f2). So the lower half of a
    /// split screen has no flares, but for those whose centre lies in the upper half, or in the first rows of its own.
    fn place(view: &View, flare: &Flare) -> Option<Placed> {
        let p = view.to_view(flare.position);
        if p[2] < 0.0001 {
            return None;
        }
        let [x, y, _] = view.project(p);
        let [_, _, w, h] = view.rect.map(|x| x as f32);
        let (u, v) = (x / w, y / h);
        let m = [flare.kind.probe() / 640.0, flare.kind.probe() / 480.0];
        let inside = (-m[0]..=1.0 + m[0]).contains(&u) && (-m[1]..=1.0 + m[1]).contains(&v);
        inside.then(|| Placed {
            flare: *flare,
            x,
            y,
            depth: view.depth(p[2] - NEARER),
            z: p[2],
        })
    }

    /// Draws the flares of a main view, then the visible ones are tested for the next frame.
    pub fn draw(
        &self,
        frame: &mut Frame<'_>,
        view: &View,
        flares: &[Flare],
        texture: impl Fn(FlareKind) -> Option<(TexId, Sampler)>,
        rings: [Option<(TexId, Sampler)>; 2],
    ) {
        let placed: Vec<_> = flares.iter().filter_map(|f| Self::place(view, f)).collect();
        let [w, h] = frame.size().map(|x| x as f32);
        let [_, _, view_w, view_h] = view.rect.map(|x| x as f32);
        let focal = view_w * 0.5 / (view.angles[0] * 0.5).tan();
        // By kind, as the original's lists.
        for kind in [FlareKind::Sun, FlareKind::Headlight, FlareKind::Rearlight] {
            let Some((id, sampler)) = texture(kind) else { continue };
            for p in placed.iter().filter(|p| p.flare.kind == kind) {
                let [b, g, r, a] = p.flare.colour.to_le_bytes().map(f32::from);
                let forward = view.camera.0[2];
                let facing = dot(p.flare.direction, [forward[0], forward[1], forward[2]]).min(0.0);
                let half = if kind == FlareKind::Sun {
                    p.flare.size * view_h
                } else {
                    p.flare.size * focal / p.z
                };
                let mode = if kind.directional() { Mode::Lamp } else { Mode::Sun };
                let quad = Quad {
                    colour: [r, g, b, a],
                    place: [p.x, p.y, half, facing],
                    mode,
                };
                let sampler = Sampler { mips: false, ..sampler };
                self.quad(frame, &quad, p, (id, sampler), [w, h]);
            }
        }
        // Reflections in the lens, by picture. 0x4472c0 forgets where the view begins, too.
        let middle = [view_w * 0.5, view_h * 0.5];
        for p in placed.iter().filter(|p| p.flare.kind == FlareKind::Sun) {
            for (picture, texture) in rings.iter().enumerate() {
                let Some(texture) = texture else { continue };
                for (_, along, size, colour) in RINGS.iter().filter(|r| r.0 == picture) {
                    let [r, g, b, _] = colour.to_le_bytes().map(f32::from);
                    let quad = Quad {
                        colour: [r, g, b, 255.0],
                        place: [
                            middle[0] + (p.x - middle[0]) * along,
                            middle[1] + (p.y - middle[1]) * along,
                            size * view_w * p.flare.size,
                            0.0,
                        ],
                        mode: Mode::Ring,
                    };
                    self.quad(frame, &quad, p, *texture, [w, h]);
                }
            }
        }
        self.probe.record(frame, view, &placed);
    }

    fn quad(&self, frame: &mut Frame<'_>, quad: &Quad, flare: &Placed, texture: (TexId, Sampler), size: [f32; 2]) {
        let mut c = Constants::default();
        c.lod_bias(-1.0);
        c.0[20] = [size[0], size[1], 0.0, 0.0];
        c.0[0] = quad.colour;
        c.0[1] = quad.place;
        c.0[2] = [f32::from(quad.mode as u8), flare.depth, flare.flare.slot as f32, 0.0];
        let geometry = numbered_quad(frame);
        frame.draw(&Draw {
            shader: Shader {
                module: self.module,
                vs: "flare_vs",
                fs: "texture_fs",
            },
            state: State::SCREEN.add().write(Write::ALL),
            constants: c,
            textures: [
                texture,
                (frame.gpu.target_texture(self.probe.counts), Sampler::CLAMP),
                (TexId::BLACK, Sampler::CLAMP),
            ],
            geometry,
        });
    }

    /// Street lamps: white, with the ordinary Z test (0x469750).
    pub fn draw_lamps(
        &self,
        frame: &mut Frame<'_>,
        view: &View,
        lamps: impl Iterator<Item = ([f32; 3], f32)>,
        texture: (TexId, Sampler),
    ) {
        let [_, _, view_w, view_h] = view.rect.map(|x| x as f32);
        let focal = view_w * 0.5 / (view.angles[0] * 0.5).tan();
        let mut corners = Vec::new();
        for (position, radius) in lamps {
            let p = view.to_view(position);
            if p[2] <= 0.0001 {
                continue;
            }
            let [x, y, depth] = view.project(p);
            let half = radius * focal / p[2];
            let [left, top] = [view.rect[0] as f32, view.rect[1] as f32];
            if x < left - half || x > left + view_w + half || y < top - half || y > top + view_h + half {
                continue;
            }
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                corners.push(ScreenVertex {
                    position: [x + half * sx, y + half * sy, depth, 1.0 / p[2]],
                    colour: u32::MAX,
                    uv: [(sx + 1.0) * 0.5, (sy + 1.0) * 0.5],
                });
            }
        }
        if corners.is_empty() {
            return;
        }
        let geometry = frame.quads(&corners);
        let [w, h] = frame.size().map(|x| x as f32);
        let mut c = Constants::default();
        c.lod_bias(-1.0);
        c.0[20] = [w, h, 0.0, 0.0];
        frame.draw(&Draw {
            shader: Shader {
                module: Module::COMMON,
                vs: "screen_vs",
                fs: "texture_fs",
            },
            state: State::OPAQUE.z_write(false).cull(Cull::None).add().write(Write::ALL),
            constants: c,
            textures: [
                (
                    texture.0,
                    Sampler {
                        mips: false,
                        ..texture.1
                    },
                ),
                (TexId::BLACK, Sampler::CLAMP),
                (TexId::BLACK, Sampler::CLAMP),
            ],
            geometry,
        });
    }
}

/// How the vertex shader sizes and tints a quad.
#[derive(Clone, Copy)]
#[repr(u8)]
enum Mode {
    Sun = 0,
    Lamp = 1,
    Ring = 2,
}

/// Constants of a flare quad.
struct Quad {
    colour: [f32; 4],
    /// Centre, half size, cosine between lamp and view.
    place: [f32; 4],
    mode: Mode,
}

/// A quad whose corners the vertex shader places: they are numbered by their texture coordinates.
fn numbered_quad(frame: &mut Frame<'_>) -> Geometry {
    let corner = |u, v| ScreenVertex {
        uv: [u, v],
        ..Default::default()
    };
    frame.quads(&[corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)])
}

impl Probe {
    fn new(gpu: &mut Gpu) -> Self {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flare probe"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flare probe"),
            source: wgpu::ShaderSource::Wgsl(include_str!("probe.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flare probe"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flare probe"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("probe_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<ScreenVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Unorm8x4, 2 => Float32x2],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("probe_fs"),
                compilation_options: Default::default(),
                targets: &[Some(crate::pipeline::gpu::COLOUR.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("flare probe"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let counts = gpu.target("flare counts", [SLOTS as u32, 1], false);
        Self {
            layout,
            pipeline,
            sampler,
            counts,
        }
    }

    /// Queues the counting: for each flare a 1x1 quad at its slot. The quad carries the first pixel, the numbers of columns and rows, the
    /// depth, and in its colour the number of pixels that count as wholly visible.
    fn record(&self, frame: &mut Frame<'_>, view: &View, placed: &[Placed]) {
        let [left, top, w, h] = view.rect.map(|x| x as f32);
        let mut corners = Vec::new();
        for p in placed {
            let probe = p.flare.kind.probe();
            let half = [probe * w / 640.0, probe * h / 480.0];
            // Direct3D 9 covers the pixels from ceil(from) up to ceil(to) - 1, and only those of the view.
            let covered = |at: f32, half: f32, from: f32, size: f32| {
                let first = (at - half).ceil().max(from);
                (first, ((at + half).ceil().min(from + size) - first).max(0.0))
            };
            let (x, columns) = covered(p.x, half[0], left, w);
            let (y, rows) = covered(p.y, half[1], top, h);
            let [low, high] = ((4.0 * half[0] * half[1]) as u16).to_le_bytes();
            let slot = p.flare.slot as f32;
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                corners.push(ScreenVertex {
                    position: [x, y, p.depth, (slot + dx) / SLOTS as f32],
                    colour: u32::from_le_bytes([(dy * 255.0) as u8, low, high, 0]),
                    uv: [columns, rows],
                });
            }
        }
        if corners.is_empty() {
            return;
        }
        let geometry = frame.quads(&corners);
        let group = {
            let gpu = &*frame.gpu;
            let Some(depth) = gpu.depth_texture(view.target) else {
                return;
            };
            let depth = depth.create_view(&wgpu::TextureViewDescriptor {
                aspect: wgpu::TextureAspect::DepthOnly,
                ..Default::default()
            });
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("flare probe"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&depth),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        frame.custom(self.counts, self.pipeline.clone(), group, geometry);
    }
}
