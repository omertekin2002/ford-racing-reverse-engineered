//! The XBX scene compiled into vertex and index arrays with per-material batches: a port of `compileModelGeometry`
//! and `mergeStaticBatches` from `engine/src/render/sceneRenderer.ts`, with no GPU dependency.
//!
//! A model's scene roots (the track's `*_CUT_UP` sectors and `*_OBJECTS`, or a car's body with its wheels, lights
//! and shadow) become [`ModelNode`]s with local and world transforms. Each node's mesh parts are grouped by
//! [`Material`] into [`GeometryBatch`]es, with the material read from the part's descriptor flags exactly as
//! TypeScript reads them (colour, shine, the subtractive "dark" layer, the detail layer, prelighting and the
//! opaque/cutout/alpha/shadow pass). [`StaticGeometry`] merges the opaque and cutout batches of a model drawn at its
//! own pose (a track) by material and XZ cell, baked into world space.

use std::collections::HashMap;

use fr3_formats::dxt::{TextureArchive, TextureRecord};
use fr3_formats::le::WordPairs;
use fr3_formats::scene::{BinInfo, SceneChild, SceneChildren, SceneDatabase, SceneRoot};
use fr3_formats::xbx::{MeshPartGeometry, MeshSlot};
use glam::{Mat3, Mat4, Vec3};

use crate::math::{from_euler_yxz, handedness, normal_matrix};

/// Floats per vertex: position, normal, RGBA, UV0, detail UV, dark UV.
pub const STRIDE: usize = 16;
/// Default XZ cell edge for merging static batches (`STATIC_CELL_SIZE`).
pub const STATIC_CELL_SIZE: f32 = 512.0;

/// Which pass draws a batch (`RenderPass`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pass {
    Opaque,
    Cutout,
    Alpha,
    Shadow,
}

/// A batch's material (`RenderMaterial`). Texture indices point into the model's `textures.DXT` archive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub texture: Option<usize>,
    pub detail: Option<usize>,
    pub dark: Option<usize>,
    pub colour: [f32; 4],
    pub prelit: bool,
    pub shine: f32,
    pub pass: Pass,
    pub additive: bool,
}

impl Material {
    /// A hashable key that is equal exactly when `JSON.stringify` of the TypeScript material would be.
    fn key(&self) -> MaterialKey {
        MaterialKey {
            texture: self.texture,
            detail: self.detail,
            dark: self.dark,
            colour: self.colour.map(f32::to_bits),
            prelit: self.prelit,
            shine: self.shine.to_bits(),
            pass: self.pass,
            additive: self.additive,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct MaterialKey {
    texture: Option<usize>,
    detail: Option<usize>,
    dark: Option<usize>,
    colour: [u32; 4],
    prelit: bool,
    shine: u32,
    pass: Pass,
    additive: bool,
}

/// An axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    fn expand(&mut self, point: Vec3) {
        self.min = self.min.min(point);
        self.max = self.max.max(point);
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn half_extent(&self) -> Vec3 {
        (self.max - self.min) * 0.5
    }

    pub fn is_finite(&self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }
}

/// A scene node (`ModelNode`).
#[derive(Clone, Debug)]
pub struct ModelNode {
    pub id: usize,
    /// The first alias, or `mesh:<slot>`.
    pub name: String,
    pub aliases: Vec<String>,
    pub parent: Option<usize>,
    pub mesh_slot_id: u32,
    pub local: Mat4,
    pub world: Mat4,
}

/// The triangles of one node with one material (`GeometryBatch`).
#[derive(Clone, Copy, Debug)]
pub struct GeometryBatch {
    pub node: usize,
    pub material: Material,
    pub first_index: u32,
    pub index_count: u32,
    /// The node-local culling box.
    pub center: Vec3,
    pub half_extent: Vec3,
}

/// World-space batches drawn with an identity model matrix (`StaticBatch`).
#[derive(Clone, Copy, Debug)]
pub struct StaticBatch {
    pub material: Material,
    /// Into the combined index buffer: [`CompiledGeometry::indices`] followed by [`StaticGeometry::indices`].
    pub first_index: u32,
    pub index_count: u32,
    pub center: Vec3,
    pub half_extent: Vec3,
}

/// The merged static pose (`StaticGeometry`).
#[derive(Clone, Debug, Default)]
pub struct StaticGeometry {
    /// World-space vertex copies, appended after [`CompiledGeometry::vertices`].
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
    pub batches: Vec<StaticBatch>,
}

/// A compiled model (`CompiledGeometry`).
#[derive(Clone, Debug)]
pub struct CompiledGeometry {
    /// [`STRIDE`] floats per vertex.
    pub vertices: Vec<f32>,
    pub indices: Vec<u32>,
    pub batches: Vec<GeometryBatch>,
    pub nodes: Vec<ModelNode>,
    /// Nodes by alias (upper case).
    pub sub_objects: HashMap<String, Vec<usize>>,
    /// World-space bounds of the non-shadow vertices at the static pose.
    pub bounds: Bounds,
    pub merged: Option<StaticGeometry>,
}

/// `CompileOptions`.
#[derive(Clone, Debug, Default)]
pub struct CompileOptions<'a> {
    /// Only these roots (by shape name, any case); default: the `*_CUT_UP` root and its `*_OBJECTS`, else every root.
    pub root_names: Option<&'a [&'a str]>,
    /// A livery name from `bininfo.BIN`'s texture liveries.
    pub livery: Option<&'a str>,
    /// Build [`CompiledGeometry::merged`] (for a model drawn at its own static pose, such as a track).
    pub merge_static: bool,
    /// The merge cell edge (default [`STATIC_CELL_SIZE`]).
    pub static_cell_size: Option<f32>,
}

/// Why a model could not be compiled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileError {
    /// A secondary record leads back to a root on its own chain.
    CyclicReference(u32),
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompileError::CyclicReference(shape) => write!(f, "Cyclic XBX scene reference at shape {shape}"),
        }
    }
}

impl std::error::Error for CompileError {}

fn decode_argb(word: u32) -> [f32; 4] {
    [
        ((word >> 16) & 255) as f32 / 255.0,
        ((word >> 8) & 255) as f32 / 255.0,
        (word & 255) as f32 / 255.0,
        (word >> 24) as f32 / 255.0,
    ]
}

/// An attachment record's pose: XYZ translation, then yaw, pitch and roll.
fn pose(values: [f32; 6]) -> Mat4 {
    let mut m = from_euler_yxz(values[3], values[4], values[5]);
    m.w_axis = glam::Vec4::new(values[0], values[1], values[2], 1.0);
    m
}

/// `textureSelectors`: resolves a part's texture index to the record to draw for a livery.
struct TextureSelector<'t, 'a> {
    archive: &'t TextureArchive<'a>,
    livery: i64,
    defaults: HashMap<String, usize>,
    variants: HashMap<String, usize>,
}

impl<'t, 'a> TextureSelector<'t, 'a> {
    fn new(archive: &'t TextureArchive<'a>, livery: i64) -> Self {
        let mut defaults = HashMap::new();
        let mut variants = HashMap::new();
        for (i, record) in archive.textures.iter().enumerate() {
            let TextureRecord::Texture(texture) = record else {
                continue;
            };
            let name = texture.name.to_uppercase();
            let variant = i64::from(texture.flags >> 24);
            if variant == 0 {
                if !defaults.contains_key(&name) || texture.flags & 0xff0000 != 0 {
                    defaults.insert(name, i);
                }
            } else if variant == livery {
                variants.insert(name, i);
            }
        }
        TextureSelector {
            archive,
            livery,
            defaults,
            variants,
        }
    }

    fn select(&self, index: Option<usize>) -> Option<usize> {
        let index = index?;
        let record = self.archive.textures.get(index)?;
        let name = record.name().to_uppercase();
        let texture = match record {
            TextureRecord::Reference { .. } => {
                return self.variants.get(&name).or_else(|| self.defaults.get(&name)).copied();
            }
            TextureRecord::Texture(texture) => texture,
        };
        if self.livery > 0 {
            // fr3.exe (0x43db54) stores the variant count in bits 16..23 and matches bits 24..31 against the livery.
            let count = ((texture.flags >> 16) & 0xff) as usize;
            for offset in 1..=count {
                if index + offset >= self.archive.textures.len() {
                    break;
                }
                if let TextureRecord::Texture(candidate) = &self.archive.textures[index + offset]
                    && i64::from(candidate.flags >> 24) == self.livery
                    && candidate.name.to_uppercase() == name
                {
                    return Some(index + offset);
                }
            }
            if let Some(&by_name) = self.variants.get(&name) {
                return Some(by_name);
            }
        }
        Some(index)
    }
}

struct Compiler<'c, 'a> {
    model: &'c [MeshSlot<'a, MeshPartGeometry<'a>>],
    archive: &'c TextureArchive<'a>,
    names: &'c BinInfo<'a>,
    scene: &'c SceneDatabase<'a>,
    selector: TextureSelector<'c, 'a>,
    nodes: Vec<ModelNode>,
    sub_objects: HashMap<String, Vec<usize>>,
    batches: Vec<GeometryBatch>,
    vertices: Vec<f32>,
    indices: Vec<u32>,
    bounds: Bounds,
}

impl Compiler<'_, '_> {
    fn add_node(
        &mut self,
        mesh_slot_id: u32,
        parent: Option<usize>,
        local: Mat4,
        aliases: Vec<String>,
        shadow: bool,
    ) -> usize {
        let world = match parent {
            Some(p) => self.nodes[p].world * local,
            None => local,
        };
        let id = self.nodes.len();
        let name = aliases
            .first()
            .cloned()
            .unwrap_or_else(|| format!("mesh:{mesh_slot_id}"));
        let mut seen = Vec::new();
        for alias in &aliases {
            if !seen.contains(alias) {
                seen.push(alias.clone());
                self.sub_objects.entry(alias.clone()).or_default().push(id);
            }
        }
        self.nodes.push(ModelNode {
            id,
            name,
            aliases,
            parent,
            mesh_slot_id,
            local,
            world,
        });
        let Some(mesh) = self.model.get(mesh_slot_id as usize) else {
            return id;
        };
        if mesh_slot_id == 0 {
            return id;
        }

        // Parts grouped by material, in first-seen order.
        let mut groups: Vec<(Material, Vec<&MeshPartGeometry<'_>>)> = Vec::new();
        let mut group_of: HashMap<MaterialKey, usize> = HashMap::new();
        for (group_index, group) in mesh.groups.iter().enumerate() {
            for part in group {
                let p = &part.part;
                if p.indices.is_empty() {
                    continue;
                }
                let ext = |i: usize| p.descriptor_extension.get(i);
                let mut extra = (if p.g & 8 != 0 { 5 } else { 0 }) + usize::from(p.g & 1);
                let colour = if p.primary_texture.is_none() || p.f & 6 != 0 {
                    let word = ext(extra).unwrap_or(0xffff_ffff);
                    extra += 1;
                    decode_argb(word)
                } else {
                    [1.0; 4]
                };
                let shine = if p.f & 8 != 0 {
                    let word = ext(extra).unwrap_or(0);
                    extra += 1;
                    (word >> 24) as f32 / 255.0
                } else {
                    0.0
                };
                if p.f & 16 != 0 {
                    extra += 1;
                }
                // fr3.exe's prelit renderer uses SUBTRACT for 0x80 (0x457d33) and BLENDTEXTUREALPHA for 0x40
                // (0x457dd7), in that order.
                let dark_layer = if p.f & 0x80 != 0 {
                    let word = ext(extra);
                    extra += 1;
                    word
                } else {
                    None
                };
                let detail_layer = if p.f & 0x40 != 0 { ext(extra) } else { None };
                let dark = match dark_layer {
                    Some(word) if part.uv1.is_some() => self.selector.select(Some((word >> 16) as usize)),
                    _ => None,
                };
                let detail_uvs = if p.f & 0x80 != 0 { &part.uv2 } else { &part.uv1 };
                let detail = match detail_layer {
                    Some(word) if detail_uvs.is_some() => self.selector.select(Some((word >> 16) as usize)),
                    _ => None,
                };
                let texture = self.selector.select(p.primary_texture.map(usize::from));
                let class = match texture.and_then(|i| self.archive.textures.get(i)) {
                    Some(TextureRecord::Texture(t)) => t.format_class,
                    _ => 1,
                };
                let prelit = p.g & 4 != 0 || (p.g & 0x30 == 0 && part.colors.get(3).is_none_or(|&a| a != 0));
                // fr3.exe sets both framebuffer blend factors to ONE for this flag (0x45629b).
                let additive = !shadow && p.f & 1 != 0;
                let pass = if shadow {
                    Pass::Shadow
                } else if additive || group_index > 0 || class == 3 || colour[3] < 1.0 {
                    Pass::Alpha
                } else if class == 2 {
                    Pass::Cutout
                } else {
                    Pass::Opaque
                };
                let material = Material {
                    texture,
                    detail,
                    dark,
                    colour,
                    prelit,
                    shine,
                    pass,
                    additive,
                };
                let key = material.key();
                let slot = *group_of.entry(key).or_insert_with(|| {
                    groups.push((material, Vec::new()));
                    groups.len() - 1
                });
                groups[slot].1.push(part);
            }
        }

        for (material, parts) in groups {
            let first_index = self.indices.len() as u32;
            let mut local_bounds = Bounds::EMPTY;
            for part in parts {
                let base = (self.vertices.len() / STRIDE) as u32;
                let detail = if part.part.f & 0x80 != 0 { &part.uv2 } else { &part.uv1 };
                let dark = if material.dark.is_some() { &part.uv1 } else { &None };
                for v in 0..usize::from(part.part.vertex_count) {
                    let (p, c, uv) = (v * 3, v * 4, v * 2);
                    let at = |values: &[f32], i: usize| values.get(i).copied().unwrap_or(0.0);
                    let point = Vec3::new(
                        at(&part.positions, p),
                        at(&part.positions, p + 1),
                        at(&part.positions, p + 2),
                    );
                    local_bounds.expand(point);
                    if !shadow {
                        self.bounds.expand(world.transform_point3(point));
                    }
                    let colour = |i: usize| f32::from(part.colors.get(c + i).copied().unwrap_or(0)) / 255.0;
                    let uvs = |values: &Option<Vec<f32>>, i: usize| values.as_deref().map_or(0.0, |v| at(v, i));
                    self.vertices.extend_from_slice(&[
                        point.x,
                        point.y,
                        point.z,
                        at(&part.normals, p),
                        at(&part.normals, p + 1),
                        at(&part.normals, p + 2),
                        colour(0),
                        colour(1),
                        colour(2),
                        colour(3),
                        uvs(&part.uv0, uv),
                        uvs(&part.uv0, uv + 1),
                        uvs(detail, uv),
                        uvs(detail, uv + 1),
                        uvs(dark, uv),
                        uvs(dark, uv + 1),
                    ]);
                }
                self.indices
                    .extend(part.part.indices.iter().map(|&i| base + u32::from(i)));
            }
            self.batches.push(GeometryBatch {
                node: id,
                material,
                first_index,
                index_count: self.indices.len() as u32 - first_index,
                center: local_bounds.center(),
                half_extent: local_bounds.half_extent(),
            });
        }
        id
    }

    fn child_names(&self, pairs: WordPairs<'_>, child: usize) -> Vec<String> {
        pairs
            .iter()
            .filter(|&[_, index]| index as usize == child)
            .filter_map(|[name, _]| self.names.sub_objects.get(name as usize))
            .map(|name| name.to_uppercase())
            .collect()
    }

    fn visit_child(&mut self, child: &SceneChild<'_>, parent: usize, aliases: Vec<String>, shadow: bool) {
        let t = child.transform;
        let values = std::array::from_fn(|i| t.get(i).unwrap_or(0.0));
        let node = self.add_node(child.mesh_slot_id, Some(parent), pose(values), aliases, shadow);
        for (index, nested) in child.children.iter().enumerate() {
            let names = self.child_names(child.pairs, index);
            self.visit_child(nested, node, names, shadow);
        }
    }

    fn visit_root(
        &mut self,
        root: &SceneRoot<'_>,
        parent: Option<usize>,
        transform: Mat4,
        ancestors: &[u32],
    ) -> Result<(), CompileError> {
        if ancestors.contains(&root.shape_id) {
            return Err(CompileError::CyclicReference(root.shape_id));
        }
        let name = self
            .names
            .shapes
            .get(root.shape_id as usize)
            .map_or_else(|| format!("SHAPE:{}", root.shape_id), |n| n.to_uppercase());
        let shadow = name.ends_with("_SHADOW");
        let node = self.add_node(root.mesh_slot_id, parent, transform, vec![name.clone()], shadow);
        let lod = root.lod_values.len() > 1;
        match &root.children {
            SceneChildren::Inline(children) => {
                let children = if lod {
                    &children[..children.len().min(1)]
                } else {
                    &children[..]
                };
                for (index, child) in children.iter().enumerate() {
                    let mut aliases = self.child_names(root.mesh_pairs, index);
                    if index == 0 && lod && !shadow && !children[0].pairs.is_empty() {
                        aliases.push("BODY".to_owned());
                    }
                    self.visit_child(child, node, aliases, shadow);
                }
            }
            SceneChildren::Indirect(references) => {
                let count = if lod { references.len().min(1) } else { references.len() };
                for index in 0..count {
                    let mesh = references.get(index).unwrap_or(0);
                    if mesh != 0 {
                        let aliases = self.child_names(root.mesh_pairs, index);
                        self.add_node(mesh, Some(node), Mat4::IDENTITY, aliases, shadow);
                    }
                }
            }
        }
        if root.secondary_records.is_empty() {
            return Ok(());
        }
        let mut chain = ancestors.to_vec();
        chain.push(root.shape_id);
        for record in root.secondary_records {
            let word = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().expect("4 bytes"));
            let float = |at: usize| f32::from_bits(word(at));
            let Some(target) = self.scene.roots.get(word(0) as usize) else {
                continue;
            };
            // Cut-up sector vertices already include the XBX slot's X/Z origin.
            let local = if name.ends_with("_CUT_UP") {
                Mat4::IDENTITY
            } else {
                pose([float(8), float(12), float(16), -float(20), -float(24), -float(28)])
            };
            self.visit_root(target, Some(node), local, &chain)?;
        }
        Ok(())
    }
}

/// `compileModelGeometry`: compile parsed meshes without any GPU dependency.
pub fn compile_model_geometry(
    model: &[MeshSlot<'_, MeshPartGeometry<'_>>],
    archive: &TextureArchive<'_>,
    names: &BinInfo<'_>,
    scene: &SceneDatabase<'_>,
    options: &CompileOptions<'_>,
) -> Result<CompiledGeometry, CompileError> {
    let livery = options.livery.map_or(0, |requested| {
        names
            .texture_liveries
            .iter()
            .position(|name| name.eq_ignore_ascii_case(requested))
            .map_or(-1, |i| i as i64)
    });
    let mut compiler = Compiler {
        model,
        archive,
        names,
        scene,
        selector: TextureSelector::new(archive, livery),
        nodes: Vec::new(),
        sub_objects: HashMap::new(),
        batches: Vec::new(),
        vertices: Vec::new(),
        indices: Vec::new(),
        bounds: Bounds::EMPTY,
    };
    let requested: Option<Vec<String>> = options
        .root_names
        .map(|names| names.iter().map(|n| n.to_uppercase()).collect());
    let defaults = names
        .shapes
        .iter()
        .find(|n| n.to_uppercase().ends_with("_CUT_UP"))
        .map(|cut_up| {
            let cut_up = cut_up.to_uppercase();
            let objects = format!("{}_OBJECTS", &cut_up[..cut_up.len() - "_CUT_UP".len()]);
            vec![cut_up, objects]
        });
    let active = requested.or(defaults);
    for root in &scene.roots {
        let name = names.shapes.get(root.shape_id as usize).map(|n| n.to_uppercase());
        let include = match (&active, &name) {
            (None, _) => true,
            (Some(active), Some(name)) => active.contains(name),
            (Some(_), None) => false,
        };
        if include {
            compiler.visit_root(root, None, Mat4::IDENTITY, &[])?;
        }
    }
    let bounds = if compiler.bounds.is_finite() {
        compiler.bounds
    } else {
        Bounds {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
        }
    };
    let mut geometry = CompiledGeometry {
        vertices: compiler.vertices,
        indices: compiler.indices,
        batches: compiler.batches,
        nodes: compiler.nodes,
        sub_objects: compiler.sub_objects,
        bounds,
        merged: None,
    };
    if options.merge_static {
        geometry.merged = merge_static_batches(&geometry, options.static_cell_size.unwrap_or(STATIC_CELL_SIZE));
    }
    Ok(geometry)
}

fn is_identity(m: &Mat4) -> bool {
    *m == Mat4::IDENTITY
}

/// `mergeStaticBatches`: the opaque and cutout batches of every non-shadow node, merged by material and XZ cell, in
/// world space. A mirroring transform swaps each triangle's winding; batches whose transform has no normal matrix are
/// left out, as the per-node draw skips them too.
pub fn merge_static_batches(geometry: &CompiledGeometry, cell_size: f32) -> Option<StaticGeometry> {
    struct Group {
        material: Material,
        batches: Vec<usize>,
        bounds: Bounds,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut group_of: HashMap<((i64, i64), MaterialKey), usize> = HashMap::new();
    for (b, batch) in geometry.batches.iter().enumerate() {
        if !matches!(batch.material.pass, Pass::Opaque | Pass::Cutout) {
            continue;
        }
        let world = geometry.nodes[batch.node].world;
        if normal_matrix(&world).is_none() {
            continue;
        }
        let center = world.transform_point3(batch.center);
        let cell = (
            ((center.x - geometry.bounds.min.x) / cell_size).floor() as i64,
            ((center.z - geometry.bounds.min.z) / cell_size).floor() as i64,
        );
        let slot = *group_of.entry((cell, batch.material.key())).or_insert_with(|| {
            groups.push(Group {
                material: batch.material,
                batches: Vec::new(),
                bounds: Bounds::EMPTY,
            });
            groups.len() - 1
        });
        let group = &mut groups[slot];
        group.batches.push(b);
        for i in 0..8 {
            let sign = |axis: usize| if i >> axis & 1 != 0 { 1.0 } else { -1.0 };
            let corner = batch.center + Vec3::new(sign(0), sign(1), sign(2)) * batch.half_extent;
            group.bounds.expand(world.transform_point3(corner));
        }
    }
    if groups.is_empty() {
        return None;
    }
    let base_vertex = (geometry.vertices.len() / STRIDE) as u32;
    let base_index = geometry.indices.len() as u32;
    let mut out = StaticGeometry::default();
    for group in &groups {
        let first_index = base_index + out.indices.len() as u32;
        for &b in &group.batches {
            let batch = &geometry.batches[b];
            let world = geometry.nodes[batch.node].world;
            let range = batch.first_index as usize..(batch.first_index + batch.index_count) as usize;
            let indices = &geometry.indices[range];
            if is_identity(&world) {
                out.indices.extend_from_slice(indices);
                continue;
            }
            let low = indices.iter().copied().min().unwrap_or(0);
            let high = indices.iter().copied().max().unwrap_or(0);
            let normal: Mat3 = normal_matrix(&world).expect("checked above");
            let offset = base_vertex + (out.vertices.len() / STRIDE) as u32;
            for v in low..=high {
                let at = v as usize * STRIDE;
                let src = &geometry.vertices[at..at + STRIDE];
                let position = world.transform_point3(Vec3::new(src[0], src[1], src[2]));
                let n = normal * Vec3::new(src[3], src[4], src[5]);
                out.vertices
                    .extend_from_slice(&[position.x, position.y, position.z, n.x, n.y, n.z]);
                out.vertices.extend_from_slice(&src[6..]);
            }
            let mirrored = handedness(&world) < 0.0;
            for tri in indices.as_chunks::<3>().0 {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| i - low + offset);
                if mirrored {
                    out.indices.extend_from_slice(&[a, c, b]);
                } else {
                    out.indices.extend_from_slice(&[a, b, c]);
                }
            }
        }
        out.batches.push(StaticBatch {
            material: group.material,
            first_index,
            index_count: base_index + out.indices.len() as u32 - first_index,
            center: group.bounds.center(),
            half_extent: group.bounds.half_extent(),
        });
    }
    Some(out)
}
