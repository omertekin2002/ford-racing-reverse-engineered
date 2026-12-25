//! A model set: one directory with `3dobjdb.BIN`, `bininfo.BIN`, `3dobjs.XBX`, `3dobjsp.XBX` and `textures.DXT`. Tracks,
//! cars, `3DDATA/MISC` and the menu sets all have this form. The loader is 0x438ad0 with its helpers.

use fr3_formats::dxt::{Storage, Texture, TextureRecord, decode_texture_mip, parse_textures_dxt};
use fr3_formats::scene::{SceneChild, SceneChildren, SceneRoot, parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{MeshPartGeometry, XbxVertexOptions, parse_xbx};

use super::Files;
use super::curve::{Animation, Joint, Path};
use super::gpu::{Gpu, MeshId, MeshVertex, Pixels, Sampler, TexId};
use super::math::M4;

/// Flags f of a surface (`render-world.md` 4.1).
pub mod surface {
    /// Additive in the translucent pass; self-lit.
    pub const ADDITIVE: u8 = 0x01;
    /// Has a colour word.
    pub const COLOUR: u8 = 0x02;
    /// Self-lit, has a colour word.
    pub const LUMINOUS: u8 = 0x04;
    /// Highlight; on prelit parts the sun glint.
    pub const SPECULAR: u8 = 0x08;
    /// Reflects.
    pub const REFLECTIVE: u8 = 0x10;
    /// Third texture, blended over by its alpha.
    pub const OVERLAY: u8 = 0x40;
    /// Second texture, subtracted.
    pub const DARK: u8 = 0x80;
}

/// A texture of a set.
#[derive(Clone, Debug)]
pub struct SetTexture {
    /// Name in capitals.
    pub name: String,
    /// The picture; `None` for a name without pixels.
    pub id: Option<TexId>,
    /// Sampler states of the file's flags.
    pub sampler: Sampler,
    /// Flag word of the file.
    pub flags: u32,
    /// The word after the palette selector, which numbers liveries.
    pub metadata: u32,
}

/// A surface, decoded (0x441020).
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Flags f, see [`surface`].
    pub f: u8,
    /// Flags g: 1 moving texture coordinates, 2 receives car shadows, 8 skinned.
    pub g: u8,
    /// Base texture.
    pub texture: Option<usize>,
    /// Name of the texture transform, by its place in [`ModelSet::transforms`].
    pub transform: Option<usize>,
    /// ARGB.
    pub colour: u32,
    /// Highlight: power in the high byte, colour. 0x01000000 without one.
    pub specular: u32,
    /// Reflection: kind in the high byte, strength in the next.
    pub reflection: u32,
    /// Subtracted texture.
    pub dark: Option<usize>,
    /// Blended texture.
    pub overlay: Option<usize>,
    /// First index in the set's index buffer.
    pub first: u32,
    /// Number of indices.
    pub count: u32,
    /// First vertex in the vertex buffer of the original: surfaces with the same textures are drawn in this order.
    pub order: u16,
    /// Of skinned surfaces.
    pub skin: Option<Skin>,
}

/// Bones of a skinned surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    /// Joints that the four indices of a vertex choose from.
    pub palette: Vec<u8>,
    /// Vertices at rest.
    pub vertices: Vec<MeshVertex>,
    /// Four places in the palette and their weights for each vertex.
    pub weights: Vec<([u8; 4], [f32; 4])>,
    /// Triangles, counted from the surface's first vertex.
    pub indices: Vec<u32>,
}

/// A mesh with its solid and its translucent surfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// The vertices carry colours instead of normals.
    pub prelit: bool,
    /// Positions are world positions.
    pub world: bool,
    /// The vertices have one set of texture coordinates.
    pub single_uv: bool,
    /// Radius about the origin.
    pub radius: f32,
    /// Box: min x, max x, min y, max y, min z, max z.
    pub bounds: [f32; 6],
    /// Solid surfaces.
    pub opaque: Vec<Part>,
    /// Translucent surfaces.
    pub translucent: Vec<Part>,
}

/// A node of a shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Mesh number, 0 for none (the original tests the number, so mesh 0 is never shown by a node).
    pub mesh: usize,
    /// Always turned to the camera's axes (bit 1 of the flags).
    pub billboard: bool,
    /// Position in the parent.
    pub position: [f32; 3],
    /// Three angles, radians.
    pub angles: [f32; 3],
    /// Names of its children: number in [`ModelSet::sub_objects`] and place among [`Node::children`].
    pub pairs: Vec<[u32; 2]>,
    /// Place in [`super::object::Object::nodes`]: nodes are counted from the root, each before its children.
    pub index: usize,
    /// Children.
    pub children: Vec<Node>,
}

impl Node {
    fn new(child: &SceneChild<'_>, next: &mut usize) -> Self {
        let index = *next;
        *next += 1;
        let float = |i| child.transform.get(i).unwrap_or(0.0);
        Self {
            mesh: child.mesh_slot_id as usize & 0xffff,
            billboard: child.flags & 2 != 0,
            position: [float(0), float(1), float(2)],
            angles: [float(3), float(4), float(5)],
            pairs: child.pairs.to_vec(),
            index,
            children: child.children.iter().map(|c| Self::new(c, next)).collect(),
        }
    }

    /// It or a child has a mesh (0x43bc70); others are skipped.
    pub fn has_mesh(&self) -> bool {
        self.mesh != 0 || self.children.iter().any(Self::has_mesh)
    }

    /// Pose of the node in its parent (0x4407b0).
    pub fn matrix(&self) -> M4 {
        let [a, b, c] = self.angles;
        M4::from_angles(a, -b, -c, self.position)
    }
}

/// What hangs below a shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Children {
    /// Nodes. With detail levels one of them is shown, else all.
    Nodes(Vec<Node>),
    /// Mesh numbers of the detail levels.
    Meshes(Vec<usize>),
}

/// A light of a shape (0x5c-byte records of the original).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Position.
    pub position: [f32; 3],
    /// Direction in which it shines, and the strength of highlights.
    pub direction: [f32; 4],
    /// Colour R, G, B, A.
    pub colour: [f32; 4],
    /// Ambient R, G, B, A.
    pub ambient: [f32; 4],
    /// Its name, by its place in [`ModelSet::lights`].
    pub kind: u32,
    /// Group of triangles in which it is valid, -1 for none.
    pub area: i32,
}

/// An object placed on a track (32-byte records, 36 in memory).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Shape number.
    pub shape: usize,
    /// 0xffff normal, 0xfffe detail, 0xfffd billboard, 0xfffc two-sided, else a movable kind.
    pub link: u16,
    /// Bit 0: left out with two players. Bit 1: also in the reflection.
    pub flags: u16,
    /// Position.
    pub position: [f32; 3],
    /// The three numbers after it. Angles, except in the records of sectors and lamps.
    pub angles: [f32; 3],
}

impl Placed {
    /// World pose of an object of `T_OBJECTS`: the first two angles are stored negated.
    pub fn matrix(&self) -> M4 {
        let [a, b, c] = self.angles;
        M4::from_angles(-a, -b, c, self.position)
    }
}

/// A shape (0x5c-byte records of the original).
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Mesh of the shape itself, 0 for none.
    pub mesh: usize,
    /// Nodes or detail levels.
    pub children: Children,
    /// Distances of the detail levels.
    pub distances: Vec<f32>,
    /// Beyond this distance it is not drawn (+0x4c).
    pub far: f32,
    /// Radius of the box about it, from the origin (+0x48).
    pub radius: f32,
    /// Box over all meshes: min x, max x, min y, max y, min z, max z.
    pub bounds: [f32; 6],
    /// Box of its own mesh, or of the first node's or detail level's (0x43f240): what the game takes for the size of a shape.
    pub first_box: [f32; 6],
    /// Lights.
    pub lights: Vec<Light>,
    /// Wall lines of `T_CUT_UP`: start x, z, direction x, z, length.
    pub boundaries: Vec<[f32; 5]>,
    /// Placed objects, sectors, lamps.
    pub placed: Vec<Placed>,
    /// Pairs of numbers; in `T_ANIMATIONS` name of the shape in [`ModelSet::cameras`] and number of the [`Path`].
    pub references: Vec<[u32; 2]>,
    /// Roots of the skeleton.
    pub joints: Vec<Joint>,
    /// Pairs of the shape itself, see [`Node::pairs`].
    pub pairs: Vec<[u32; 2]>,
    /// Mesh that throws its shadow (+4), 0 for none.
    pub shadow_mesh: usize,
    /// Textures that a livery can replace (+0x1c).
    pub painted: Vec<usize>,
}

impl Shape {
    /// Nodes have poses of their own at run time: then children are drawn from first to last, else from last to first.
    pub fn instanced(&self) -> bool {
        matches!(&self.children, Children::Nodes(nodes) if !nodes.is_empty())
    }

    /// Last distance of the detail levels, 0 without any (0x436e00).
    pub fn last_distance(&self) -> f32 {
        self.distances.last().copied().unwrap_or(0.0)
    }

    /// Time after which its skeleton starts again (0x434690).
    pub fn joint_length(&self, animations: &[Animation]) -> f32 {
        self.joints.iter().map(|j| j.length(animations)).fold(0.0, f32::max)
    }
}

/// Everything of one directory.
#[derive(Clone, Debug)]
pub struct ModelSet {
    /// Names of the shapes.
    pub names: Vec<String>,
    /// Names of parts of shapes.
    pub sub_objects: Vec<String>,
    /// Names of cameras and of shapes that move.
    pub cameras: Vec<String>,
    /// Names of the texture liveries.
    pub liveries: Vec<String>,
    /// Names of the texture transforms (table 4).
    pub transforms: Vec<String>,
    /// Names of the kinds of movable objects (table 5).
    pub links: Vec<String>,
    /// Names of the lights (table 6).
    pub lights: Vec<String>,
    /// Shapes, by number.
    pub shapes: Vec<Shape>,
    /// Meshes, by number.
    pub meshes: Vec<Mesh>,
    /// Textures, by number.
    pub textures: Vec<SetTexture>,
    /// Curves.
    pub animations: Vec<Animation>,
    /// Cameras and object paths.
    pub paths: Vec<Path>,
    /// Groups of triangles on the ground: x, z of three corners.
    pub areas: Vec<Vec<[[f32; 2]; 3]>>,
    /// Vertices and indices on the device.
    pub buffers: MeshId,
}

impl ModelSet {
    /// Loads a directory, for example `3DDATA/MISC`.
    pub fn load(gpu: &mut Gpu, files: &Files, directory: &str) -> Result<Self, String> {
        let read = |name: &str| {
            let path = format!("{directory}/{name}");
            files(&path).ok_or(format!("{path} is missing"))
        };
        let info = read("BININFO.BIN")?;
        let scene = read("3DOBJDB.BIN")?;
        let meshes = read("3DOBJS.XBX")?;
        let vertices = read("3DOBJSP.XBX")?;
        let textures = read("TEXTURES.DXT")?;
        let context = |e: &dyn std::fmt::Display| format!("{directory}: {e}");
        let info = parse_bininfo(&info).map_err(|e| context(&e))?;
        let scene = parse_3dobjdb(&scene, Some(&info)).map_err(|e| context(&e))?;
        let slots = parse_xbx(
            &meshes,
            &vertices,
            XbxVertexOptions {
                apply_slot_offsets: true,
            },
        )
        .map_err(|e| context(&e))?;
        let archive = parse_textures_dxt(&textures).map_err(|e| context(&e))?;

        let mut buffer = (Vec::new(), Vec::new());
        let mut meshes: Vec<Mesh> = slots
            .iter()
            .map(|slot| {
                let prelit = slot.flags & 1 != 0;
                let mut parts = |group: usize| {
                    slot.groups[group]
                        .iter()
                        .map(|part| read_part(part, prelit, &mut buffer))
                        .collect()
                };
                Mesh {
                    prelit,
                    world: slot.flags & 0x80 != 0,
                    single_uv: matches!(vertex_class(slot.flags), 1 | 7..),
                    radius: slot.radius,
                    bounds: slot.bounds,
                    opaque: parts(0),
                    translucent: parts(1),
                }
            })
            .collect();
        let sizes: Vec<_> = slots
            .iter()
            .map(|slot| SlotSize {
                class: vertex_class(slot.flags),
                parts: slot
                    .groups
                    .iter()
                    .flatten()
                    .map(|p| [p.positions.len() / 3, p.part.indices.len()])
                    .collect(),
            })
            .collect();
        order_parts(&mut meshes, &sizes);
        let shapes = scene.roots.iter().map(|root| read_shape(root, &meshes)).collect();
        let textures = archive
            .textures
            .iter()
            // The files of three Capris hold two more records than they declare.
            .take(archive.declared)
            .enumerate()
            .map(|(i, record)| SetTexture {
                name: record.name().to_ascii_uppercase(),
                id: match record {
                    TextureRecord::Texture(texture) => {
                        upload(gpu, texture, &format!("{directory}#{i} {}", texture.name))
                    }
                    TextureRecord::Reference { .. } => None,
                },
                sampler: Sampler::from_flags(record.flags()),
                flags: record.flags(),
                metadata: match record {
                    TextureRecord::Texture(texture) => texture.color_metadata,
                    TextureRecord::Reference { .. } => 0,
                },
            })
            .collect();
        let owned = |names: &[&str]| names.iter().map(|n| n.to_ascii_uppercase()).collect();
        let tables = info.tables().map(|(_, names)| names);
        Ok(Self {
            names: owned(tables[0]),
            sub_objects: owned(tables[1]),
            cameras: owned(tables[2]),
            liveries: owned(tables[3]),
            transforms: owned(tables[4]),
            links: owned(tables[5]),
            lights: owned(tables[6]),
            shapes,
            meshes,
            textures,
            animations: scene.animation_groups.iter().map(|g| Animation::new(g)).collect(),
            paths: scene.named_records.iter().map(Path::new).collect(),
            areas: scene
                .boundary_groups
                .iter()
                .map(|group| {
                    group
                        .iter()
                        .map(|t| {
                            let v = |i| t.points.get(i).unwrap_or(0.0);
                            [[v(0), v(1)], [v(2), v(3)], [v(4), v(5)]]
                        })
                        .collect()
                })
                .collect(),
            buffers: gpu.mesh(&buffer.0, &buffer.1),
        })
    }

    /// Of a shape of a set that need not be loaded: box of its first mesh (0x43f240) and radius about its origin.
    pub fn measure(files: &Files, directory: &str, shape: &str) -> Option<([f32; 6], f32)> {
        let read = |name: &str| files(&format!("{directory}/{name}"));
        let (info, scene) = (read("BININFO.BIN")?, read("3DOBJDB.BIN")?);
        let (meshes, vertices) = (read("3DOBJS.XBX")?, read("3DOBJSP.XBX")?);
        let info = parse_bininfo(&info).ok()?;
        let scene = parse_3dobjdb(&scene, Some(&info)).ok()?;
        let options = XbxVertexOptions {
            apply_slot_offsets: true,
        };
        let meshes: Vec<_> = parse_xbx(&meshes, &vertices, options)
            .ok()?
            .iter()
            .map(|slot| Mesh {
                prelit: false,
                world: false,
                single_uv: false,
                radius: slot.radius,
                bounds: slot.bounds,
                opaque: Vec::new(),
                translucent: Vec::new(),
            })
            .collect();
        let tables = info.tables().map(|(_, names)| names);
        let number = tables[0].iter().position(|n| n.eq_ignore_ascii_case(shape))?;
        let shape = read_shape(scene.roots.get(number)?, &meshes);
        Some((shape.first_box, shape.radius))
    }

    /// Gives the textures and buffers back.
    pub fn free(self, gpu: &mut Gpu) {
        gpu.free_textures(&self.textures.iter().filter_map(|t| t.id).collect::<Vec<_>>());
        gpu.free_mesh(self.buffers);
    }

    /// Number of a shape by its name in capitals (0x43d660).
    pub fn shape(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// A texture by its name in capitals (0x43d8c0).
    pub fn texture(&self, name: &str) -> Option<(TexId, Sampler)> {
        let t = self.textures.iter().find(|t| t.name == name)?;
        Some((t.id?, t.sampler))
    }

    /// The light of a shape with this name (0x436800).
    pub fn light(&self, shape: usize, name: &str) -> Option<&Light> {
        let kind = self.lights.iter().position(|n| n == name)?;
        self.shapes[shape].lights.iter().find(|l| l.kind as usize == kind)
    }
}

/// Vertex format of a mesh (0x444fe0 for pipeline 4) and vertices and indices of its surfaces, both groups in turn.
struct SlotSize {
    class: usize,
    parts: Vec<[usize; 2]>,
}

fn vertex_class(flags: u16) -> usize {
    let (prelit, skinned) = (flags & 1 != 0, flags & 0x100 != 0);
    match (prelit, skinned) {
        (false, true) => 8,
        (false, false) => 7,
        (true, true) => 9,
        (true, false) => 1 + 2 * (flags >> 3 & 3).count_ones() as usize,
    }
}

/// Places the surfaces in vertex buffers as 0x4436d0 does, to know [`Part::order`]: one buffer for each vertex format,
/// a new one when 65535 vertices or indices would be reached. In the buffers of prelit meshes surfaces with equal
/// textures lie together.
fn order_parts(meshes: &mut [Mesh], sizes: &[SlotSize]) {
    type Key = (u8, Option<usize>, Option<usize>, Option<usize>);
    let key = |p: &Part| -> Key {
        (
            p.f & (surface::SPECULAR | surface::REFLECTIVE),
            p.texture,
            p.dark,
            p.overlay,
        )
    };
    let parts = |mesh: &Mesh| -> Vec<Key> { mesh.opaque.iter().chain(&mesh.translucent).map(key).collect() };
    let mut keys: Vec<Key> = Vec::new();
    for (mesh, _) in meshes.iter().zip(sizes).filter(|(_, s)| s.class < 6) {
        for k in parts(mesh) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    for class in 1..=9 {
        let (mut buffers, mut used): (Vec<Vec<usize>>, [usize; 2]) = (vec![Vec::new()], [0, 0]);
        for (i, size) in sizes.iter().enumerate().filter(|(_, s)| s.class == class) {
            let need: [usize; 2] = std::array::from_fn(|n| size.parts.iter().map(|p| p[n]).sum());
            if need[0] == 0 {
                continue;
            }
            if used[0] + need[0] >= 0xffff || used[1] + need[1] >= 0xffff {
                buffers.push(Vec::new());
                used = [0, 0];
            }
            buffers.last_mut().expect("never empty").push(i);
            used = [used[0] + need[0], used[1] + need[1]];
        }
        for buffer in buffers {
            let mut next = 0usize;
            let mut place = |only: Option<&Key>| {
                for i in &buffer {
                    let mesh = &mut meshes[*i];
                    let all = mesh.opaque.iter_mut().chain(&mut mesh.translucent);
                    for (part, size) in all.zip(&sizes[*i].parts) {
                        if only.is_none_or(|k| *k == key(part)) {
                            part.order = next as u16;
                            next += size[0];
                        }
                    }
                }
            };
            if class < 6 {
                keys.iter().for_each(|k| place(Some(k)));
            } else {
                place(None);
            }
        }
    }
}

/// Uploads the pixels of a texture. Without the mip flag only the top level is ever used.
fn upload(gpu: &mut Gpu, texture: &Texture<'_>, label: &str) -> Option<TexId> {
    let levels = if texture.flags & 0x100 != 0 {
        texture.mips.len()
    } else {
        1
    };
    let mips = &texture.mips[..levels.min(texture.mips.len())];
    let top = mips.first()?;
    let size = [top.width, top.height];
    let blocks = || mips.iter().map(|m| m.data).collect();
    let pixels = match texture.storage {
        Storage::Dxt1 if gpu.block_textures() => Pixels::Dxt1(blocks()),
        Storage::Dxt3 if gpu.block_textures() => Pixels::Dxt3(blocks()),
        _ => Pixels::Rgba(
            (0..mips.len())
                .map(|level| {
                    let mut pixels = decode_texture_mip(texture, level).ok()?;
                    if texture.format_class == 2 && texture.storage == Storage::A8R8G8B8 {
                        cut_to_a1r5g5b5(&mut pixels);
                    }
                    Some(pixels)
                })
                .collect::<Option<_>>()?,
        ),
    };
    Some(gpu.texture(label, size, &pixels))
}

/// Uncompressed textures of class 2 (alpha on or off) go into the format A1R5G5B5 (0x424bd0); classes 1, 3 and 5 keep
/// eight bits a channel.
fn cut_to_a1r5g5b5(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        for c in &mut pixel[..3] {
            *c = *c & 0xf8 | *c >> 5;
        }
        pixel[3] = if pixel[3] >= 128 { 255 } else { 0 };
    }
}

fn read_part(part: &MeshPartGeometry<'_>, prelit: bool, buffer: &mut (Vec<MeshVertex>, Vec<u32>)) -> Part {
    let (f, g) = (part.part.f, part.part.g);
    let mut words = part.part.descriptor_extension.iter();
    let mut word = || words.next().unwrap_or(0);
    let bones = (g & 8 != 0).then(|| [word(), word(), word(), word(), word()]);
    let transform = (g & 1 != 0).then(&mut word).map(|w| w as usize);
    let texture = part.part.primary_texture.map(usize::from);
    let colour = if texture.is_none() || f & 6 != 0 {
        word()
    } else {
        u32::MAX
    };
    let specular = if f & surface::SPECULAR != 0 {
        word()
    } else {
        0x0100_0000
    };
    let reflection = if f & surface::REFLECTIVE != 0 { word() } else { 0 };
    // The number is in the high half of the word.
    let mut extra = |flag| (f & flag != 0).then(&mut word).map(|w| (w >> 16) as usize);
    let dark = extra(surface::DARK);
    let overlay = extra(surface::OVERLAY);

    let count = part.positions.len() / 3;
    let uv = |set: Option<&Vec<f32>>, i: usize| set.map_or([0.0; 2], |s| [s[i * 2], s[i * 2 + 1]]);
    // The file has the coordinates of the subtracted texture before those of the blended one.
    let (uv_dark, uv_overlay) = match (dark.is_some(), overlay.is_some()) {
        (true, _) => (part.uv1.as_ref(), part.uv2.as_ref()),
        (false, _) => (None, part.uv1.as_ref()),
    };
    let vertices: Vec<MeshVertex> = (0..count)
        .map(|i| {
            let c = &part.colors[i * 4..i * 4 + 4];
            // 0x444630: 255 becomes 254; alpha is that of the surface's colour, the one in the file is not used.
            let dim = |x: u8| x - (x >> 7);
            MeshVertex {
                position: std::array::from_fn(|a| part.positions[i * 3 + a]),
                normal: if prelit {
                    [0.0; 3]
                } else {
                    std::array::from_fn(|a| part.normals[i * 3 + a])
                },
                colour: [dim(c[0]), dim(c[1]), dim(c[2]), (colour >> 24) as u8],
                uv: [uv(part.uv0.as_ref(), i), uv(uv_dark, i), uv(uv_overlay, i)],
            }
        })
        .collect();
    let skin = bones.zip(part.vertex_extension).map(|(bones, [places, weights])| Skin {
        palette: bones[1..]
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .take(bones[0] as usize)
            .collect(),
        vertices: vertices.clone(),
        weights: places
            .as_chunks::<4>()
            .0
            .iter()
            .zip(weights.as_chunks::<16>().0)
            .map(|(p, w)| {
                let w = w.as_chunks::<4>().0;
                (*p, std::array::from_fn(|i| f32::from_le_bytes(w[i])))
            })
            .collect(),
        indices: part.part.indices.iter().map(|i| u32::from(*i)).collect(),
    });
    let base = buffer.0.len() as u32;
    let first = buffer.1.len() as u32;
    buffer.0.extend_from_slice(&vertices);
    buffer.1.extend(part.part.indices.iter().map(|i| base + u32::from(*i)));
    Part {
        f,
        g,
        texture,
        transform,
        colour,
        specular,
        reflection,
        dark,
        overlay,
        first,
        count: part.part.indices.len() as u32,
        order: 0,
        skin,
    }
}

fn read_shape(root: &SceneRoot<'_>, meshes: &[Mesh]) -> Shape {
    let mesh = root.mesh_slot_id as usize & 0xffff;
    let mut next = 0;
    let children = match &root.children {
        SceneChildren::Inline(nodes) => Children::Nodes(nodes.iter().map(|n| Node::new(n, &mut next)).collect()),
        SceneChildren::Indirect(meshes) => Children::Meshes(meshes.iter().map(|m| m as usize & 0xffff).collect()),
    };
    let distances = root.lod_values.to_vec();
    let far = distances.iter().copied().fold(0.0, f32::max);
    let bounds = shape_bounds(mesh, &children, meshes);
    let first = match (&children, mesh) {
        (_, mesh) if mesh != 0 => mesh,
        (Children::Nodes(nodes), _) => nodes.first().map_or(0, |n| n.mesh),
        (Children::Meshes(levels), _) => match levels.first() {
            Some(0) | None => levels.last().copied().unwrap_or(0),
            Some(level) => *level,
        },
    };
    let largest = |a: f32, b: f32| f64::from(a.abs().max(b.abs())).powi(2);
    let [x0, x1, y0, y1, z0, z1] = bounds;
    let float = |bytes: &[u8], at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
    Shape {
        mesh,
        children,
        far: if far <= 0.01 { 2000.0 } else { far },
        distances,
        radius: (largest(x0, x1) + largest(y0, y1) + largest(z0, z1)).sqrt() as f32,
        bounds,
        first_box: meshes.get(first).filter(|_| first != 0).map_or([0.0; 6], |m| m.bounds),
        lights: root
            .transforms
            .iter()
            .map(|t| {
                let word = |i| t.words.get(i).unwrap_or(0);
                let four = |i| std::array::from_fn(|k| f32::from_bits(word(i + k)));
                let three = |v: fr3_formats::le::F32s<'_>| std::array::from_fn(|i| v.get(i).unwrap_or(0.0));
                let [x, y, z]: [f32; 3] = three(t.second);
                Light {
                    position: three(t.first),
                    direction: [x, y, z, f32::from_bits(word(8))],
                    colour: four(0),
                    ambient: four(4),
                    kind: word(9),
                    area: word(10) as i32,
                }
            })
            .collect(),
        boundaries: root
            .boundaries
            .iter()
            .map(|b| std::array::from_fn(|i| float(b, 4 + i * 4)))
            .collect(),
        placed: root
            .secondary_records
            .iter()
            .map(|r| Placed {
                shape: usize::from(u16::from_le_bytes([r[0], r[1]])),
                link: u16::from_le_bytes([r[4], r[5]]),
                flags: u16::from_le_bytes([r[6], r[7]]),
                position: [float(r, 8), float(r, 12), float(r, 16)],
                angles: [float(r, 20), float(r, 24), float(r, 28)],
            })
            .collect(),
        references: root.references.to_vec(),
        joints: root.cameras.iter().map(Joint::new).collect(),
        pairs: root.mesh_pairs.to_vec(),
        shadow_mesh: root.control_words[0] as usize & 0xffff,
        painted: root.pre_mesh_words.iter().map(|t| t as usize).collect(),
    }
}

/// 0x43bcd0: the box starts at the origin, unless the shape itself has a mesh.
fn shape_bounds(mesh: usize, children: &Children, meshes: &[Mesh]) -> [f32; 6] {
    // Number 0 is no mesh (0x438850): its slot has a box of 40 km.
    let bounds_of = |mesh: usize| match meshes.get(mesh) {
        Some(m) if mesh != 0 => m.bounds,
        _ => [0.0; 6],
    };
    let mut bounds = bounds_of(mesh);
    match children {
        Children::Nodes(nodes) => {
            for node in nodes {
                node_bounds(node, &M4::IDENTITY, meshes, &mut bounds);
            }
        }
        Children::Meshes(list) => {
            for m in list {
                extend(&mut bounds, bounds_of(*m));
            }
        }
    }
    bounds
}

/// 0x43c240
fn node_bounds(node: &Node, parent: &M4, meshes: &[Mesh], bounds: &mut [f32; 6]) {
    let pose = node.matrix().then(parent);
    let own = match meshes.get(node.mesh) {
        Some(m) if node.mesh != 0 && m.bounds != [0.0; 6] => transform_bounds(m.bounds, &pose),
        _ => {
            let [x, y, z] = pose.position();
            [x, x, y, y, z, z]
        }
    };
    extend(bounds, own);
    for child in &node.children {
        node_bounds(child, &pose, meshes, bounds);
    }
}

/// The box over a box that was moved.
pub fn transform_bounds(b: [f32; 6], pose: &M4) -> [f32; 6] {
    let mut out: Option<[f32; 6]> = None;
    for corner in 0..8 {
        let p = pose.transform([b[corner & 1], b[2 + (corner >> 1 & 1)], b[4 + (corner >> 2)]]);
        let point = [p[0], p[0], p[1], p[1], p[2], p[2]];
        match &mut out {
            None => out = Some(point),
            Some(out) => extend(out, point),
        }
    }
    out.expect("eight corners")
}

fn extend(b: &mut [f32; 6], other: [f32; 6]) {
    for axis in 0..3 {
        b[axis * 2] = b[axis * 2].min(other[axis * 2]);
        b[axis * 2 + 1] = b[axis * 2 + 1].max(other[axis * 2 + 1]);
    }
}
