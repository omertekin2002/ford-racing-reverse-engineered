//! Drawing of model objects: placed scenery, sectors, sky domes, props, cars. One [`Object`] is one shape of a
//! [`ModelSet`] at a place. An [`ObjectQueue`] collects the objects of a pass (0x43f990), draws their solid surfaces in
//! the original's order (0x43fec0, 0x459e60, 0x45a3b0) and hands their translucent surfaces to a [`Translucents`] list,
//! which is drawn later, far to near (0x43fb40, 0x440da0, 0x45c3e0).

use std::sync::Arc;

use super::curve::Animation;
use super::gpu::{Constants, Cull, Draw, Factor, Frame, Gpu, MeshVertex, Module, Sampler, Shader, State, TexId, Write};
use super::math::M4;
use super::model::{Children, Mesh, ModelSet, Node, Part, Shape, Skin, surface};
use super::view::View;
use fr3_base::{Real, r};

/// Mesh instances and translucent pieces that fit into the lists of the original; the rest is not drawn.
const LIST: usize = 0x400;

/// Light on surfaces with normals (`render-cars.md` 6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    /// Direction in which the light shines; the fourth number is the strength of highlights.
    pub direction: [f32; 4],
    /// Colour; alpha is the strength of car shadows.
    pub diffuse: [f32; 4],
    /// Colour without direction; the fourth number is the strength of reflections.
    pub ambient: [f32; 4],
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            direction: [0.0, -1.0, 0.0, 0.0],
            diffuse: [1.0; 4],
            ambient: [0.0, 0.0, 0.0, 1.0],
        }
    }
}

/// A model set with what changes from frame to frame: which picture each texture shows at present and the texture
/// transforms.
#[derive(Clone, Debug)]
pub struct Scene {
    /// Models.
    pub set: Arc<ModelSet>,
    /// For each texture the number of the one that is shown.
    pub textures: Arc<[usize]>,
    /// For each name in [`ModelSet::transforms`] the matrix (u, v, 1) -> (u', v'), as two rows of registers.
    pub transforms: Arc<[[[f32; 4]; 2]]>,
    /// Place of the first texture in the original's pool, modulo 8. It decides the order of texture groups (0x448eb0).
    pub first_slot: usize,
    /// Light of objects without one of their own.
    pub light: Lighting,
}

/// Texture coordinates unchanged.
pub const UV_IDENTITY: [[f32; 4]; 2] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]];

impl Scene {
    /// A set in which nothing moves.
    pub fn new(set: Arc<ModelSet>) -> Self {
        Self {
            textures: (0..set.textures.len()).collect(),
            transforms: vec![UV_IDENTITY; set.transforms.len()].into(),
            set,
            first_slot: 6,
            light: Lighting::default(),
        }
    }

    fn stage(&self, textures: &[usize], number: usize) -> (TexId, Sampler) {
        let shown = textures.get(number).copied().unwrap_or(number);
        self.set
            .textures
            .get(shown)
            .and_then(|t| Some((t.id?, t.sampler)))
            .unwrap_or((TexId::WHITE, Sampler::WRAP))
    }
}

/// Pose and state of a node of an object (`render-cars.md` 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeState {
    /// Hidden nodes hide their children.
    pub visible: bool,
    /// Position in the parent.
    pub position: [f32; 3],
    /// Yaw, spin, roll.
    pub angles: [f32; 3],
    /// Scales surfaces with flag 0x01.
    pub brightness: f32,
    /// Turned to the camera's axes whatever its parents do.
    pub billboard: bool,
}

/// The nodes of a shape as they are in the file, in the order of [`Node::index`].
pub fn node_states(shape: &Shape) -> Vec<NodeState> {
    fn walk(nodes: &[Node], out: &mut Vec<NodeState>) {
        for node in nodes {
            out.push(NodeState {
                visible: node.has_mesh(),
                position: node.position,
                angles: node.angles,
                brightness: 1.0,
                billboard: node.billboard,
            });
            walk(&node.children, out);
        }
    }
    let mut out = Vec::new();
    if let Children::Nodes(nodes) = &shape.children {
        walk(nodes, &mut out);
    }
    out
}

/// A shape at a place: the render object of the original (0x436420).
#[derive(Clone, Debug)]
pub struct Object {
    /// Its set.
    pub scene: Arc<Scene>,
    /// Shape number.
    pub shape: usize,
    /// World pose.
    pub matrix: M4,
    /// Turned about the vertical axis to face the camera (flag 0x20).
    pub billboard: bool,
    /// Both sides are drawn (flag 0x80).
    pub two_sided: bool,
    /// Fades over the second half of its draw distance (flag 0x40).
    pub detail: bool,
    /// The matrix mirrors: the other side is dropped (flag 0x02).
    pub mirrored: bool,
    /// Opacity byte (flag 0x10); below 12 nothing is drawn.
    pub opacity: Option<u8>,
    /// Light of its own (flag 0x04).
    pub light: Option<Lighting>,
    /// Detail level.
    pub level: usize,
    /// Poses of the nodes, if they differ from the file.
    pub nodes: Option<Arc<[NodeState]>>,
    /// Joint matrices of a skeleton.
    pub palette: Option<Arc<[M4]>>,
    /// Pictures of its livery, in place of [`Scene::textures`].
    pub textures: Option<Arc<[usize]>>,
}

impl Object {
    /// An ordinary object.
    pub fn new(scene: &Arc<Scene>, shape: usize, matrix: M4) -> Self {
        Self {
            scene: scene.clone(),
            shape,
            matrix,
            billboard: false,
            two_sided: false,
            detail: false,
            mirrored: false,
            opacity: None,
            light: None,
            level: 0,
            nodes: None,
            palette: None,
            textures: None,
        }
    }

    /// The skeleton of the shape at a time, for [`Object::palette`]. `None` without a skeleton.
    pub fn skeleton(set: &ModelSet, shape: usize, time: f32) -> Option<Arc<[M4]>> {
        let joints = &set.shapes[shape].joints;
        let len = joints.iter().map(super::curve::Joint::palette_len).max()?;
        let mut palette = vec![M4::IDENTITY; len];
        for joint in joints {
            joint.pose(&set.animations, time, None, &mut palette);
        }
        Some(palette.into())
    }

    /// Length of that skeleton's animation.
    pub fn skeleton_length(set: &ModelSet, shape: usize, animations: &[Animation]) -> f32 {
        set.shapes[shape].joint_length(animations)
    }

    fn fade(&self) -> f32 {
        self.opacity.map_or(1.0, |o| (r(f32::from(o)) * (1.0f32 / 255.0)).s())
    }
}

/// One mesh of an object, ready to draw.
#[derive(Clone, Debug)]
struct Instance {
    object: usize,
    mesh: usize,
    /// World pose with the position relative to the eye.
    matrix: M4,
    /// That place in the axes of the camera.
    centre: [f32; 3],
    brightness: f32,
}

struct Queued {
    object: Object,
    distance: f32,
}

/// The objects of one pass in one view.
#[derive(Default)]
pub struct ObjectQueue {
    objects: Vec<Queued>,
}

impl ObjectQueue {
    /// Queues an object unless it is too far, outside the picture or invisible (0x43f990). Returns whether it was.
    pub fn add(&mut self, view: &View, mut object: Object) -> bool {
        if object.opacity.is_some_and(|o| o < 12) {
            return false;
        }
        if object.billboard {
            object.matrix = face_camera(view, &object.matrix);
        }
        let shape = &object.scene.set.shapes[object.shape];
        let centre = view.to_view(object.matrix.position());
        let distance = super::math::length(centre);
        if distance * view.distance_factor > shape.far || !view.sees(centre, shape.radius) {
            return false;
        }
        self.objects.push(Queued { object, distance });
        true
    }

    /// Queues an object without any test, for sky domes and menus.
    pub fn force(&mut self, view: &View, object: Object) {
        let distance = super::math::length(view.to_view(object.matrix.position()));
        self.objects.push(Queued { object, distance });
    }

    /// Whether nothing is queued.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The queued objects.
    pub fn objects(&self) -> impl Iterator<Item = &Object> {
        self.objects.iter().map(|q| &q.object)
    }

    /// Draws the solid surfaces and empties the queue (0x43fec0). The object queued last is drawn first. `between` runs
    /// after the prelit surfaces and before the lit ones: car shadows on the ground.
    pub fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        view: &View,
        look: &Look,
        translucents: &mut Translucents,
        between: &mut dyn FnMut(&mut Frame<'_>),
    ) {
        let mut objects = std::mem::take(&mut self.objects);
        objects.reverse();
        let (mut faded, solid): (Vec<_>, Vec<_>) = objects.into_iter().partition(|q| q.object.opacity.is_some());
        // The solid ones share their lists; a mirrored one forces them out.
        let mut lists = Lists::new();
        for q in solid {
            let mirrored = q.object.mirrored;
            lists.collect(view, q, look, translucents);
            if mirrored {
                lists.draw(frame, view, look, &mut |_| {});
            }
        }
        lists.draw(frame, view, look, between);
        // Faded ones follow one by one, far to near (0x437290).
        faded.sort_by(|a, b| b.distance.total_cmp(&a.distance));
        for q in faded {
            lists.collect(view, q, look, translucents);
            lists.draw(frame, view, look, &mut |_| {});
        }
    }
}

/// The rotation of a billboard: the camera's own axes with the roll taken out; the position stays (0x4401d0).
fn face_camera(view: &View, matrix: &M4) -> M4 {
    let axes = &view.camera.0;
    let roll = (-axes[0][1]).atan2(axes[1][1]);
    M4::from_angles(0.0, 0.0, -roll, [0.0; 3])
        .then(&view.camera.at([0.0; 3]))
        .at(matrix.position())
}

/// What surfaces need besides the object: shaders and the pictures of the pass.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// Surface shaders.
    pub module: Module,
    /// Picture that glossy surfaces reflect.
    pub reflection: (TexId, Sampler),
    /// `TRACK_REFLECTION`. Without it windows are not drawn at all.
    pub windows: Option<TexId>,
    /// `TRACK_SPECULAR`, its sampler and the colour of the sun glint. `None` switches the glint off.
    pub glint: Option<(TexId, Sampler, [f32; 4])>,
    /// Z test and write. Off for sky domes.
    pub z: bool,
}

impl Look {
    /// Compiles the surface shaders. The reflection starts black.
    pub fn new(gpu: &mut Gpu) -> Self {
        Self {
            module: gpu.module(include_str!("surface.wgsl")),
            reflection: (TexId::BLACK, Sampler::WRAP),
            windows: None,
            glint: None,
            z: true,
        }
    }

    fn shader(&self, vs: &'static str, fs: &'static str) -> Shader {
        Shader {
            module: self.module,
            vs,
            fs,
        }
    }
}

/// Surfaces with the same textures, in drawing order.
struct Group {
    key: (usize, Option<usize>, Option<usize>, Option<usize>),
    /// Order in the vertex buffer, instance, surface.
    parts: Vec<(u16, usize, usize)>,
}

/// 64 chains of groups, by the address of the base texture (0x448ec0). Only 9 of them are ever used.
#[derive(Default)]
struct Buckets {
    chains: [Vec<Group>; 9],
}

impl Buckets {
    fn add(&mut self, scene: &Scene, textures: &[usize], part: &Part, instance: usize, surface: usize) {
        let shown = |t: Option<usize>| t.map(|t| textures.get(t).copied().unwrap_or(t));
        let base = shown(part.texture);
        let (dark, overlay) = (shown(part.dark), shown(part.overlay));
        // Surfaces without any texture lie together whatever their sets: the original compares the addresses of the textures.
        let plain = base.is_none() && dark.is_none() && overlay.is_none();
        let set = if plain { 0 } else { Arc::as_ptr(&scene.set) as usize };
        let key = (set, base, dark, overlay);
        let chain = &mut self.chains[base.map_or(0, |t| 1 + (scene.first_slot + t) % 8)];
        let at = chain.iter().position(|g| g.key == key).unwrap_or_else(|| {
            // A new group goes to the head of its chain, which is the end of the list here.
            chain.push(Group { key, parts: Vec::new() });
            chain.len() - 1
        });
        let parts = &mut chain[at].parts;
        let place = parts.partition_point(|p| p.0 <= part.order);
        parts.insert(place, (part.order, instance, surface));
    }

    fn drain(&mut self) -> Vec<(usize, usize)> {
        self.chains
            .iter_mut()
            .flat_map(|chain| std::mem::take(chain).into_iter().rev())
            .flat_map(|group| {
                group
                    .parts
                    .into_iter()
                    .map(|(_, instance, surface)| (instance, surface))
            })
            .collect()
    }

    fn is_empty(&self) -> bool {
        self.chains.iter().all(Vec::is_empty)
    }
}

/// The surface lists of pipeline 4 (0x459d20).
struct Lists {
    objects: Vec<Object>,
    instances: Vec<Instance>,
    /// Prelit surfaces with flag 0x10.
    windows: Buckets,
    prelit: Buckets,
    glint: Vec<(usize, usize)>,
    lit: Buckets,
    faded: Buckets,
}

/// Detail objects leave the solid pass at half their distance. From there on they fade: the opacity (0x440369, 0x440da0).
fn detail_fade(view: &View, object: &Object, distance: f32) -> Option<f32> {
    let far = object.scene.set.shapes[object.shape].far;
    let t = view.distance_factor.abs() * distance / far;
    (object.detail && t >= 0.5).then(|| (1.0 - t.min(1.0)) * 2.0)
}

/// A translucent object: its meshes in drawing order.
struct Piece {
    object: Object,
    instances: Vec<Instance>,
    distance: f32,
}

impl Lists {
    fn new() -> Self {
        Self {
            objects: Vec::new(),
            instances: Vec::new(),
            windows: Buckets::default(),
            prelit: Buckets::default(),
            glint: Vec::new(),
            lit: Buckets::default(),
            faded: Buckets::default(),
        }
    }

    /// 0x440220: walks through the object, puts its solid surfaces into the lists and queues the translucent ones.
    fn collect(&mut self, view: &View, q: Queued, look: &Look, translucents: &mut Translucents) {
        let Queued { object, distance } = q;
        let set = object.scene.set.clone();
        let shape = &set.shapes[object.shape];
        let faded_detail = detail_fade(view, &object, distance).is_some();
        let number = self.objects.len();
        let mut walk = Walk {
            view,
            object: &object,
            set: &set,
            number,
            out: Vec::new(),
        };
        walk.shape(shape);
        let instances = walk.out;
        let mut pieces = Vec::new();
        for instance in instances {
            let mesh = &set.meshes[instance.mesh];
            if !mesh.opaque.is_empty() && !faded_detail && self.instances.len() < LIST {
                self.sort(&object, mesh, &instance, look);
            }
            if (!mesh.translucent.is_empty() || faded_detail) && translucents.count < LIST {
                translucents.count += 1;
                // 0x440bf0 keeps only the place that the camera sees.
                let place = view.camera.rotate(instance.centre);
                pieces.push(Instance {
                    matrix: instance.matrix.at(place),
                    ..instance
                });
            }
        }
        if !pieces.is_empty() {
            // The pieces of an object are chained through their predecessor: last one first.
            pieces.reverse();
            translucents.add(Piece {
                object: object.clone(),
                instances: pieces,
                distance,
            });
        }
        self.objects.push(object);
    }

    /// 0x459d90 and 0x459e20
    fn sort(&mut self, object: &Object, mesh: &Mesh, instance: &Instance, look: &Look) {
        let number = self.instances.len();
        self.instances.push(instance.clone());
        let scene = &object.scene;
        let textures = object.textures.as_ref().unwrap_or(&scene.textures);
        for (i, part) in mesh.opaque.iter().enumerate() {
            if mesh.prelit {
                let reflective = part.f & surface::REFLECTIVE != 0;
                let list = if reflective {
                    &mut self.windows
                } else {
                    &mut self.prelit
                };
                list.add(scene, textures, part, number, i);
                if part.f & surface::SPECULAR != 0 && !reflective && look.glint.is_some() {
                    self.glint.push((number, i));
                }
            } else if part.f & surface::DARK == 0 {
                let list = if object.fade() < 0.99 {
                    &mut self.faded
                } else {
                    &mut self.lit
                };
                list.add(scene, textures, part, number, i);
            }
        }
    }

    fn draw(&mut self, frame: &mut Frame<'_>, view: &View, look: &Look, between: &mut dyn FnMut(&mut Frame<'_>)) {
        self.draw_prelit(frame, view, look);
        between(frame);
        self.draw_lit(frame, view, look);
        self.objects.clear();
        self.instances.clear();
    }

    fn part(&self, instance: usize, surface: usize) -> (&Instance, &Object, &Mesh, &Part) {
        let instance = &self.instances[instance];
        let object = &self.objects[instance.object];
        let mesh = &object.scene.set.meshes[instance.mesh];
        (instance, object, mesh, &mesh.opaque[surface])
    }

    /// 0x459e60
    fn draw_prelit(&mut self, frame: &mut Frame<'_>, view: &View, look: &Look) {
        let windows = self.windows.drain();
        if let Some(reflection) = look.windows {
            for &(instance, surface) in &windows {
                let (instance, object, mesh, part) = self.part(instance, surface);
                let mut c = mesh_constants(view, mesh, instance);
                c.0[16] = [0.0, 0.0, 0.0, 0.501_960_8];
                emit(
                    frame,
                    look,
                    object,
                    part,
                    Draw {
                        shader: look.shader("plain_vs", "modulate_fs"),
                        state: State::OPAQUE.blend(Factor::Zero, Factor::SrcAlpha),
                        constants: c,
                        textures: stage0((reflection, Sampler::WRAP)),
                        geometry: geometry(object, part),
                    },
                );
            }
            for &(instance, surface) in &windows {
                let (instance, object, mesh, part) = self.part(instance, surface);
                draw_prelit_part(
                    frame,
                    view,
                    look,
                    (instance, object, mesh, part),
                    State::OPAQUE.add(),
                    false,
                );
            }
        }
        for (instance, surface) in self.prelit.drain() {
            let (instance, object, mesh, part) = self.part(instance, surface);
            draw_prelit_part(frame, view, look, (instance, object, mesh, part), State::OPAQUE, true);
        }
        let glint = std::mem::take(&mut self.glint);
        if let Some((texture, sampler, colour)) = look.glint {
            let sampler = Sampler {
                clamp_u: false,
                clamp_v: false,
                ..sampler
            };
            // A chain with the newest part at its head (0x894784).
            for (instance, surface) in glint.into_iter().rev() {
                let (instance, object, mesh, part) = self.part(instance, surface);
                let mut c = mesh_constants(view, mesh, instance);
                c.0[16] = colour;
                c.alpha_test(1);
                emit(
                    frame,
                    look,
                    object,
                    part,
                    Draw {
                        shader: look.shader("plain_vs", "modulate_fs"),
                        state: State::OPAQUE.z_write(false).blend(Factor::DstAlpha, Factor::One),
                        constants: c,
                        textures: stage0((texture, sampler)),
                        geometry: geometry(object, part),
                    },
                );
            }
        }
    }

    /// 0x45a3b0
    fn draw_lit(&mut self, frame: &mut Frame<'_>, view: &View, look: &Look) {
        let mut alpha_test = false;
        for (instance, surface) in self.lit.drain() {
            let (instance, object, mesh, part) = self.part(instance, surface);
            let mut c = lit_constants(view, mesh, instance, object, part, 1.0);
            let glossy = part.f & (surface::SPECULAR | surface::REFLECTIVE) != 0;
            let (vs, fs, write) = if part.skin.is_some() {
                ("lit_vs", "base_fs", Write::COLOR)
            } else if part.f & (surface::LUMINOUS | surface::ADDITIVE) != 0 {
                alpha_test = true;
                ("luminous_vs", "base_fs", Write::COLOR)
            } else if glossy {
                alpha_test = false;
                let fs = if part.f & surface::SPECULAR != 0 {
                    "base_highlight_reflection_fs"
                } else {
                    "base_reflection_fs"
                };
                ("lit_vs", fs, Write::ALL)
            } else {
                alpha_test = true;
                ("lit_vs", "base_fs", Write::COLOR)
            };
            if alpha_test {
                c.alpha_test(0x7f);
            }
            let textures = self.textures(object, part, look);
            emit(
                frame,
                look,
                object,
                part,
                Draw {
                    shader: look.shader(vs, fs),
                    state: State::OPAQUE.write(write),
                    constants: c,
                    textures,
                    geometry: geometry(object, part),
                },
            );
        }
        if self.faded.is_empty() {
            return;
        }
        // Three times over the object: depth alone, colour, highlights and reflections (0x45bbb0, 0x45bca0, 0x45c040).
        let faded = self.faded.drain();
        let depth_only = State::OPAQUE.blend(Factor::Zero, Factor::One);
        for (step, state) in [depth_only, State::OPAQUE.alpha(), State::OPAQUE.add()]
            .into_iter()
            .enumerate()
        {
            for &(instance, surface) in &faded {
                let (instance, object, mesh, part) = self.part(instance, surface);
                let glossy = part.f & (surface::SPECULAR | surface::REFLECTIVE) != 0;
                let luminous = part.f & (surface::LUMINOUS | surface::ADDITIVE) != 0;
                let (vs, fs, write) = match step {
                    0 => ("luminous_vs", "diffuse_fs", Write::COLOR),
                    1 if luminous && part.skin.is_none() => ("luminous_vs", "base_fs", Write::COLOR),
                    1 => ("lit_vs", "base_fs", Write::COLOR),
                    _ if luminous || !glossy => continue,
                    _ if part.f & surface::SPECULAR != 0 => ("lit_vs", "highlight_reflection_fs", Write::ALL),
                    _ => ("lit_vs", "reflection_fs", Write::ALL),
                };
                let c = lit_constants(view, mesh, instance, object, part, 1.0);
                let textures = self.textures(object, part, look);
                emit(
                    frame,
                    look,
                    object,
                    part,
                    Draw {
                        shader: look.shader(vs, fs),
                        state: state.write(write),
                        constants: c,
                        textures,
                        geometry: geometry(object, part),
                    },
                );
            }
        }
    }

    fn textures(&self, object: &Object, part: &Part, look: &Look) -> [(TexId, Sampler); 3] {
        [base_texture(object, part), BLACK, look.reflection]
    }
}

const BLACK: (TexId, Sampler) = (TexId::BLACK, Sampler::WRAP);

fn stage0(texture: (TexId, Sampler)) -> [(TexId, Sampler); 3] {
    [texture, BLACK, BLACK]
}

fn base_texture(object: &Object, part: &Part) -> (TexId, Sampler) {
    let textures = object.textures.as_ref().unwrap_or(&object.scene.textures);
    part.texture
        .map_or((TexId::WHITE, Sampler::WRAP), |t| object.scene.stage(textures, t))
}

/// Constants of a mesh. World meshes ignore the object's matrix.
fn mesh_constants(view: &View, mesh: &Mesh, instance: &Instance) -> Constants {
    let mut c = if mesh.world {
        view.constants(&M4::IDENTITY.at(view.eye().map(|x| -x)))
    } else {
        view.constants(&instance.matrix)
    };
    c.set(24, &UV_IDENTITY);
    c.lod_bias(view.lod_bias);
    c
}

/// Constants of the mesh of a shape at this world pose, for passes that draw it once more.
pub(super) fn mesh_constants_of(view: &View, mesh: &Mesh, matrix: &M4) -> Constants {
    let matrix = if mesh.world { &M4::IDENTITY } else { matrix };
    view.constants(&matrix.at(super::math::sub(matrix.position(), view.eye())))
}

/// 0x45aef0
fn draw_prelit_part(
    frame: &mut Frame<'_>,
    view: &View,
    look: &Look,
    (instance, object, mesh, part): (&Instance, &Object, &Mesh, &Part),
    state: State,
    alpha_test: bool,
) {
    let scene = &object.scene;
    let textures = object.textures.as_ref().unwrap_or(&scene.textures);
    let mut c = mesh_constants(view, mesh, instance);
    if alpha_test {
        c.alpha_test(0x7f);
    }
    // Only the vertex format with one set of coordinates has a shader that moves them.
    if let Some(t) = part.transform.filter(|_| mesh.single_uv) {
        c.set(24, &scene.transforms.get(t).copied().unwrap_or(UV_IDENTITY));
    }
    c.0[21] = [
        f32::from(u8::from(part.dark.is_some())),
        f32::from(u8::from(part.overlay.is_some())),
        0.0,
        0.0,
    ];
    // The subtracted texture is always wrapped, the blended one shows its top level only.
    let dark = part.dark.map_or(BLACK, |t| {
        let (id, sampler) = scene.stage(textures, t);
        (
            id,
            Sampler {
                clamp_u: false,
                clamp_v: false,
                ..sampler
            },
        )
    });
    let overlay = part.overlay.map_or(BLACK, |t| {
        let (id, sampler) = scene.stage(textures, t);
        (id, Sampler { mips: false, ..sampler })
    });
    emit(
        frame,
        look,
        object,
        part,
        Draw {
            shader: look.shader("prelit_vs", "prelit_fs"),
            state,
            constants: c,
            textures: [base_texture(object, part), dark, overlay],
            geometry: geometry(object, part),
        },
    );
}

/// 1 / 255 as 0x441be0 has it (0x54b198), the most that a highlight has for each step of its colour.
const HIGHLIGHT: f64 = 0.003_921_568_627_450_98;

/// Constants of a lit surface (`render-cars.md` 4.1, 4.2; 0x4419d0, 0x441a50, 0x441be0).
fn lit_constants(
    view: &View,
    mesh: &Mesh,
    instance: &Instance,
    object: &Object,
    part: &Part,
    detail: f32,
) -> Constants {
    let light = object.light.unwrap_or(object.scene.light);
    let mut c = mesh_constants(view, mesh, instance);
    let matrix = if mesh.world {
        M4::IDENTITY.at(view.eye().map(|x| -x))
    } else {
        instance.matrix
    };
    let opacity = object.fade();
    let colour = part.colour.to_be_bytes().map(|byte| r(f32::from(byte)));
    let cut = |x: Real| r(f32::from(x.to_i32() as u8));
    const BYTE: f32 = 1.0 / 255.0;
    let mut diffuse = colour;
    if part.f & surface::ADDITIVE != 0 {
        // 0x4411cc: without a colour of its own the surface does not fade with distance
        let own = part.texture.is_none() || part.f & (surface::LUMINOUS | surface::COLOUR) != 0;
        let detail = if own { detail } else { 1.0 };
        for x in &mut diffuse[1..] {
            *x = cut(*x * instance.brightness * detail * opacity);
        }
    }
    let [a, red, green, blue] = diffuse.map(|x| x * BYTE);
    c.0[14] = [red.s(), green.s(), blue.s(), (a * opacity * detail).s()];
    let [kind, strength, ..] = part.reflection.to_be_bytes();
    // The table at 0x58f6b8 has two numbers; for the many other kinds in the files the original reads the zeros behind it.
    let at_right_angle = match kind {
        0 => 0.042_58,
        1 => 1.0,
        _ => 0.0,
    };
    let k = r(f32::from(strength)) * BYTE * (r(opacity) * detail) * light.ambient[3];
    let specular = part.specular.to_be_bytes();
    c.0[15] = [
        f32::from(specular[0]) * 1.5,
        0.0,
        (k * at_right_angle).s(),
        (k * (Real::ONE - at_right_angle)).s(),
    ];
    if part.f & surface::SPECULAR != 0 {
        let q = r(light.direction[3]) * 1.428_571_5f32 * opacity * detail * Real::new(HIGHLIGHT);
        let channel = |i: usize| {
            let most = (r(light.diffuse[i]) * q).s().clamp(0.0, HIGHLIGHT as f32);
            (cut(r(f32::from(specular[i + 1])) * opacity) * most).s()
        };
        c.0[17] = [channel(0), channel(1), channel(2), channel(1)];
    }
    let [dr, dg, db, _] = light.diffuse;
    c.0[11] = [dr, dg, db, 0.0];
    let [ar, ag, ab, _] = light.ambient;
    c.0[16] = [ar, ag, ab, 1.0];
    let [dx, dy, dz, _] = light.direction;
    let [x, y, z] = matrix.rotate_back([dx, dy, dz]);
    c.0[12] = [x, y, z, 1.0];
    // The matrix is relative to the eye, so this is the eye in the object's axes with its sign turned.
    let [x, y, z] = matrix.rotate_back(matrix.position());
    c.0[13] = [x, y, z, 1.0];
    c
}

fn geometry(object: &Object, part: &Part) -> super::gpu::Geometry {
    super::gpu::Geometry::Mesh {
        mesh: object.scene.set.buffers,
        first: part.first,
        count: part.count,
    }
}

/// Draws with the cull mode of the object; skinned surfaces get their vertices here.
fn emit(frame: &mut Frame<'_>, look: &Look, object: &Object, part: &Part, mut draw: Draw) {
    draw.state.z = look.z;
    draw.state.cull = match (object.two_sided, object.mirrored) {
        (true, _) => Cull::None,
        (false, true) => Cull::Clockwise,
        (false, false) => Cull::CounterClockwise,
    };
    if let (Some(skin), Some(palette)) = (&part.skin, &object.palette) {
        let vertices = skin_vertices(skin, palette);
        draw.geometry = frame.indexed(&vertices, &skin.indices);
    }
    frame.draw(&draw);
}

/// The skinned vertex shaders: four joints for each vertex.
fn skin_vertices(skin: &Skin, palette: &[M4]) -> Vec<MeshVertex> {
    let joints: Vec<M4> = skin
        .palette
        .iter()
        .map(|j| palette.get(usize::from(*j)).copied().unwrap_or(M4::IDENTITY))
        .collect();
    skin.vertices
        .iter()
        .zip(&skin.weights)
        .map(|(v, (places, weights))| {
            let (mut position, mut normal) = ([0.0; 3], [0.0; 3]);
            for (place, weight) in places.iter().zip(weights).filter(|(_, w)| **w != 0.0) {
                let joint = joints.get(usize::from(*place)).copied().unwrap_or(M4::IDENTITY);
                let (p, n) = (joint.transform(v.position), joint.rotate(v.normal));
                for axis in 0..3 {
                    position[axis] += p[axis] * weight;
                    normal[axis] += n[axis] * weight;
                }
            }
            MeshVertex { position, normal, ..*v }
        })
        .collect()
}

/// Walks through the nodes of an object and lists its meshes.
struct Walk<'a> {
    view: &'a View,
    object: &'a Object,
    set: &'a ModelSet,
    number: usize,
    out: Vec<Instance>,
}

impl Walk<'_> {
    /// A mesh, by its rotation and its places relative to the eye, in the axes of the world and in those of the camera.
    fn mesh(&mut self, mesh: usize, axes: &M4, [place, centre]: [[f32; 3]; 2], brightness: f32) {
        let Some(data) = self.set.meshes.get(mesh).filter(|_| mesh != 0) else {
            return;
        };
        let matrix = axes.at(place);
        if self.view.sees_box(&matrix, centre, data.bounds, data.radius) {
            self.out.push(Instance {
                object: self.number,
                mesh,
                matrix,
                centre,
                brightness,
            });
        }
    }

    fn shape(&mut self, shape: &Shape) {
        let object = self.object;
        let place = super::math::sub(object.matrix.position(), self.view.eye());
        let centre = self.view.to_view(object.matrix.position());
        let at = [place, centre];
        match &shape.children {
            Children::Meshes(levels) => {
                let level = if object.level < levels.len() { object.level } else { 0 };
                if let Some(mesh) = levels.get(level) {
                    self.mesh(*mesh, &object.matrix, at, 1.0);
                }
            }
            Children::Nodes(nodes) => {
                self.mesh(shape.mesh, &object.matrix, at, 1.0);
                if shape.distances.is_empty() {
                    // Shapes with nodes have poses at run time and are walked from first to last.
                    self.children(nodes, &object.matrix, centre, false);
                } else if let Some(node) = nodes.get(object.level).or(nodes.first()) {
                    self.node(node, &object.matrix, centre);
                }
            }
        }
    }

    fn children(&mut self, nodes: &[Node], parent: &M4, centre: [f32; 3], backwards: bool) {
        let mut visit = |node: &Node| {
            let visible = match &self.object.nodes {
                Some(states) => states.get(node.index).is_none_or(|s| s.visible),
                None => node.has_mesh(),
            };
            if visible {
                self.node(node, parent, centre);
            }
        };
        if backwards {
            nodes.iter().rev().for_each(&mut visit);
        } else {
            nodes.iter().for_each(&mut visit);
        }
    }

    /// 0x4407b0. The place of a node is reckoned in the axes of the camera, from that of its parent, `centre`.
    fn node(&mut self, node: &Node, parent: &M4, centre: [f32; 3]) {
        let state = self.object.nodes.as_ref().and_then(|s| s.get(node.index)).copied();
        let state = state.unwrap_or(NodeState {
            visible: true,
            position: node.position,
            angles: node.angles,
            brightness: 1.0,
            billboard: node.billboard,
        });
        let [yaw, spin, roll] = state.angles;
        // 0x4413f0
        let camera = &self.view.camera;
        let to_view = M4(std::array::from_fn(|row| match parent.0[row] {
            _ if row == 3 => [centre[0], centre[1], centre[2], 1.0],
            [x, y, z, _] => {
                let [x, y, z] = camera.rotate_back([x, y, z]);
                [x, y, z, 0.0]
            }
        }));
        let centre = to_view.transform(state.position);
        let mut matrix = M4::from_angles(yaw, -spin, -roll, [0.0; 3]).then(&parent.at([0.0; 3]));
        if state.billboard || self.object.billboard {
            matrix = face_camera(self.view, &matrix);
        }
        self.mesh(node.mesh, &matrix, [camera.rotate(centre), centre], state.brightness);
        self.children(&node.children, &matrix, centre, false);
    }
}

/// The translucent objects of a view.
#[derive(Default)]
pub struct Translucents {
    /// Far to near.
    pieces: Vec<Piece>,
    /// The one that was inserted last.
    cursor: usize,
    /// Pieces of all objects so far.
    count: usize,
}

impl Translucents {
    fn add(&mut self, piece: Piece) {
        let at = translucent_place(&self.pieces, self.cursor, piece.distance, |p| p.distance);
        self.pieces.insert(at, piece);
        self.cursor = at;
    }

    /// Whether nothing is waiting.
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Draws all and empties the list (0x4400e0). `view.fog_on` is false in races.
    pub fn draw(&mut self, frame: &mut Frame<'_>, view: &View, look: &Look) {
        for piece in std::mem::take(&mut self.pieces) {
            for instance in &piece.instances {
                draw_translucent(frame, view, look, &piece, instance);
            }
        }
        *self = Self::default();
    }
}

/// 0x45c3e0
fn draw_translucent(frame: &mut Frame<'_>, view: &View, look: &Look, piece: &Piece, instance: &Instance) {
    let object = &piece.object;
    let set = &object.scene.set;
    let mesh = &set.meshes[instance.mesh];
    let base = State::OPAQUE.z_write(false);
    // The view has another factor on distances now than when the object was queued, so this may come out differently.
    let fade = detail_fade(view, object, piece.distance);
    let detail_fade = fade.unwrap_or(1.0);
    let solid = fade.map(|_| &mesh.opaque);
    for group in solid.into_iter().chain([&mesh.translucent]) {
        for part in group {
            let additive = part.f & surface::ADDITIVE != 0;
            let mut c = if mesh.prelit {
                mesh_constants(view, mesh, instance)
            } else {
                lit_constants(view, mesh, instance, object, part, detail_fade)
            };
            if let Some(t) = part.transform {
                c.set(24, &object.scene.transforms.get(t).copied().unwrap_or(UV_IDENTITY));
            }
            if additive && view.fog_on {
                c.fog([0.0; 3]);
            }
            let luminous = part.f & (surface::LUMINOUS | surface::ADDITIVE) != 0;
            let (vs, fs) = match (mesh.prelit, luminous) {
                (true, _) => ("prelit_alpha_vs", "modulate_fs"),
                (false, true) => ("luminous_vs", "base_fs"),
                (false, false) => ("lit_vs", "base_fs"),
            };
            emit(
                frame,
                look,
                object,
                part,
                Draw {
                    shader: look.shader(vs, fs),
                    state: if additive { base.add() } else { base.alpha() },
                    constants: c,
                    textures: stage0(base_texture(object, part)),
                    geometry: geometry(object, part),
                },
            );
        }
        // If any surface of the group shines, those that do are added once more, not weakened by their alpha.
        let glossy = |part: &&Part| part.f & (surface::SPECULAR | surface::REFLECTIVE) != 0;
        if mesh.prelit {
            continue;
        }
        for part in group.iter().filter(glossy) {
            let mut c = lit_constants(view, mesh, instance, object, part, detail_fade);
            if view.fog_on {
                c.fog([0.0; 3]);
            }
            let (fs, write) = if part.f & surface::SPECULAR != 0 {
                ("highlight_reflection_fs", Write::ALL)
            } else {
                ("reflection_fs", Write::COLOR)
            };
            emit(
                frame,
                look,
                object,
                part,
                Draw {
                    shader: look.shader("lit_vs", fs),
                    state: base.add().write(write),
                    constants: c,
                    textures: [BLACK, BLACK, look.reflection],
                    geometry: geometry(object, part),
                },
            );
        }
    }
}

/// Where a piece goes into a list that runs from far to near (0x43fb40). The search begins at the piece inserted last, so
/// equal distances keep a peculiar order.
fn translucent_place<T>(list: &[T], cursor: usize, d: f32, distance: impl Fn(&T) -> f32) -> usize {
    if list.is_empty() {
        0
    } else if d < distance(&list[cursor]) {
        // Towards nearer ones, in front of the first that is not farther than the new one.
        (cursor..list.len())
            .find(|i| d >= distance(&list[*i]))
            .unwrap_or(list.len())
    } else {
        // Towards farther ones, behind the first that is not nearer.
        (0..=cursor)
            .rev()
            .find(|i| d <= distance(&list[*i]))
            .map_or(0, |i| i + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::translucent_place;

    /// Distances in queue order and the drawing order that the original's 0x43fb40 made of them in the emulator.
    #[test]
    fn order_of_translucent_objects() {
        for (distances, order) in [
            (&[5.0, 5.0, 5.0][..], &[0, 1, 2][..]),
            (&[5.0, 9.0, 5.0], &[1, 2, 0]),
            (&[5.0, 1.0, 5.0], &[0, 2, 1]),
            (&[5.0, 5.0, 9.0, 5.0, 1.0, 5.0], &[2, 3, 0, 1, 5, 4]),
            (&[5.0, 1.0, 5.0, 9.0, 5.0], &[3, 4, 0, 2, 1]),
        ] {
            let (mut list, mut cursor) = (Vec::new(), 0);
            for (i, d) in distances.iter().enumerate() {
                cursor = translucent_place(&list, cursor, *d, |i: &usize| distances[*i]);
                list.insert(cursor, i);
            }
            assert_eq!(list, order, "{distances:?}");
        }
    }
}
