//! Walls and ground mesh of a track (`collision.md` 3.4, 3.5). Owner: sim-collision.

use fr3_base::mem::{Diff, Error, Field, Loader};
use fr3_base::{Real, Vec3, r, vec3};
use fr3_formats::scene::{BOUNDARY_BYTES, BinInfo, SECONDARY_RECORD_BYTES, SceneDatabase};
use fr3_formats::xbx::{MeshPartGeometry, MeshSlot};

/// A triangle of the ground mesh, as the cache of a contact point keeps it (+0xf8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriangleRef {
    /// Cell of the grid.
    pub cell: u32,
    /// Triangle of the cell, in build order.
    pub triangle: u32,
}

/// A wall segment: it runs from (x, z) along the unit vector (dx, dz) and blocks on the side of (-dz, 0, dx).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wall {
    /// Index into bininfo table 8.
    pub kind: u32,
    /// Start.
    pub x: f32,
    /// Start.
    pub z: f32,
    /// Direction.
    pub dx: f32,
    /// Direction.
    pub dz: f32,
    /// Length.
    pub length: f32,
    /// 1 / length.
    pub inverse_length: f32,
}

impl Wall {
    /// A 28-byte boundary record.
    fn read(record: &[u8; BOUNDARY_BYTES]) -> Self {
        let f = |i| f32::from_bits(word(record, i));
        Self {
            kind: word(record, 0),
            x: f(1),
            z: f(2),
            dx: f(3),
            dz: f(4),
            length: f(5),
            inverse_length: f(6),
        }
    }

    /// Both ends, at height 0.
    pub fn ends(&self) -> [Vec3; 2] {
        let end = |d: f32, start: f32| (r(d) * self.length + start).s();
        [
            vec3(self.x, 0.0, self.z),
            vec3(end(self.dx, self.x), 0.0, end(self.dz, self.z)),
        ]
    }

    /// Unit vector to the side that blocks.
    pub fn normal(&self) -> Vec3 {
        vec3(-self.dz, 0.0, self.dx)
    }
}

/// Result of a ground query. Without a triangle height and normal are those that the caller's cache held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// y at the point.
    pub height: f32,
    /// Unit normal.
    pub normal: Vec3,
    /// The triangle, `None` = no ground here.
    pub triangle: Option<TriangleRef>,
}

impl Default for Ground {
    /// A cache that has not been used.
    fn default() -> Self {
        Self {
            height: 0.0,
            normal: Vec3::ZERO,
            triangle: None,
        }
    }
}

/// Query cache of a contact point (the 0x38 bytes behind +0xf8 of the point): the last triangle found and what was found there. The triangle
/// is forgotten when a query finds none, the rest stays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundCache {
    /// Triangle, height and normal. An image cannot give the triangle: [`Geometry::recall`] finds it again.
    pub ground: Ground,
    /// x of the last query that found ground. +0x1c.
    pub x: f32,
    /// z of it. +0x20.
    pub z: f32,
}

impl Field for GroundCache {
    fn zero() -> Self {
        Self::default()
    }
    /// Height, normal and place are compared, the triangle is not.
    fn diff(&self, o: &Self, d: &mut Diff) {
        d.field("height", &self.ground.height, &o.ground.height);
        d.field("normal", &self.ground.normal, &o.ground.normal);
        d.field("x", &self.x, &o.x);
        d.field("z", &self.z, &o.z);
    }
}

/// Reads the cache of the contact point at `at`. Images made before the cache was known do not hold it: then the probe that was taken last
/// stands for it, which is the same as long as that query found ground.
pub fn cache(m: &Loader, at: u32) -> Result<GroundCache, Error> {
    let c = m.ptr(at + 0xf8)?;
    m.note(c, 0x38);
    let found = m.get(c + 0x28).and_then(|normal| {
        Ok(GroundCache {
            ground: Ground {
                height: m.get(c + 0x24)?,
                normal,
                triangle: None,
            },
            x: m.get(c + 0x1c)?,
            z: m.get(c + 0x20)?,
        })
    });
    found.or_else(|_| {
        let probe: Vec3 = m.get(at + 0xc4)?;
        Ok(GroundCache {
            ground: Ground {
                height: probe.y,
                normal: m.get(at + 0xd4)?,
                triangle: None,
            },
            x: probe.x,
            z: probe.z,
        })
    })
}

/// The parsed files of a track that its walls and ground are made of.
#[derive(Clone, Copy, Debug)]
pub struct TrackFiles<'a> {
    /// Name of the track folder, which is also the prefix of the root `<TRACK>_CUT_UP`.
    pub name: &'a str,
    /// `bininfo.BIN`.
    pub info: &'a BinInfo<'a>,
    /// `3dobjdb.BIN`.
    pub scene: &'a SceneDatabase<'a>,
    /// `3dobjs.XBX` and `3dobjsp.XBX`, parsed **without** the offsets of the mesh slots.
    pub meshes: &'a [MeshSlot<'a, MeshPartGeometry<'a>>],
    /// Names of the textures of `textures.DXT`, file order.
    pub textures: &'a [&'a str],
}

/// Names of the surface types by id, 0x595118. The last one stands for every texture that matches no other.
pub const SURFACE_NAMES: [&str; 45] = [
    "INVALID",
    "DIRT_ALASKA",
    "GRAVEL_ALASKA",
    "SNOW_ALASKA",
    "SNOW_DRIVEABLE_ALASKA",
    "STREAM_ALASKA",
    "TARMAC_ALASKA",
    "WOOD_ALASKA",
    "CONCRETE_ENGLAND",
    "DIRT_ENGLAND",
    "GRASS_ENGLAND",
    "GRASS_GRIPPY_ENGLAND",
    "GRAVEL_ENGLAND",
    "LEAVES_ENGLAND",
    "TARMAC_ENGLAND",
    "TARMAC_MOTORWAY_ENGLAND",
    "DIRT_JAPAN",
    "GRASS_JAPAN",
    "TARMAC_JAPAN",
    "CONCRETE_OVAL",
    "GRASS_OVAL",
    "KERB_OVAL",
    "SAND_OVAL",
    "TARMAC_OVAL",
    "DIRT_PACIFIC",
    "GRASS_LONG_PACIFIC",
    "GRASS_SHORT_PACIFIC",
    "SAND_PACIFIC",
    "SAND_WET_PACIFIC",
    "SEA_BED_PACIFIC",
    "SEA_SHORE_PACIFIC",
    "STREAM_FAST_PACIFIC",
    "STREAM_PACIFIC",
    "TARMAC_PACIFIC",
    "WOOD_PACIFIC",
    "CONCRETE",
    "GRASS",
    "GRAVEL",
    "PAVING",
    "STONE",
    "STREAM",
    "TARMAC",
    "WATERFALL",
    "WOOD",
    "UNKNOWN",
];

/// Low half of a surface word (contact point +0x68): the handle of the track's model file and bit 14.
const TRACK_HANDLE: u32 = 0x4101;
/// Deepest level of a quadtree; the root is level 0.
const MAX_DEPTH: u32 = 5;

/// Walls, ground and surfaces of a track, built from its files.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    /// Corner of the grid (0x894d3c, 0x894d40).
    x0: f32,
    z0: f32,
    /// Side of a cell, 64 (0x894d38).
    size: f32,
    /// Number of cells (0x894d20, 0x894d24).
    nx: i32,
    nz: i32,
    /// Rows of constant z.
    cells: Vec<Option<Cell>>,
    /// Material of each wall kind (0x465300).
    wall_materials: Vec<u8>,
    /// Surface id of each texture (0x8f2070).
    surfaces: Vec<u8>,
}

#[derive(Clone, Debug)]
struct Cell {
    /// Position of its model; its height is 0.
    x: f32,
    z: f32,
    walls: Vec<Wall>,
    parts: Vec<Part>,
    triangles: Vec<Triangle>,
    /// Index of the part and vertices of each strip.
    strips: Vec<(usize, Vec<u16>)>,
    tree: Tree,
    /// The mesh has vertex colours.
    coloured: bool,
}

#[derive(Clone, Debug)]
struct Part {
    texture: Option<u16>,
    vertices: Vec<Vec3>,
    colours: Vec<u32>,
}

/// Three vertices of a strip in the order of the strip.
#[derive(Clone, Copy, Debug)]
struct Triangle {
    part: u32,
    vertices: [u16; 3],
    /// Every second triangle of a strip has the other winding.
    odd: bool,
}

#[derive(Clone, Debug, Default)]
struct Tree {
    bounds: Rect,
    /// The root is the first.
    nodes: Vec<Node>,
}

#[derive(Clone, Debug, Default)]
struct Node {
    /// In the order of the search: the last one inserted is the first.
    triangles: Vec<u32>,
    /// Bit 0 of the number: lower half of x, bit 1: lower half of z.
    children: [Option<u32>; 4],
}

#[derive(Clone, Copy, Debug, Default)]
struct Rect {
    x: [f32; 2],
    z: [f32; 2],
}

impl Rect {
    fn middle(v: [f32; 2]) -> f32 {
        ((r(v[0]) + v[1]) * 0.5f32).s()
    }

    /// 0x463fc0: the quadrant that holds a point.
    fn quadrant_of(&self, x: f32, z: f32) -> usize {
        usize::from(x < Self::middle(self.x)) | usize::from(z < Self::middle(self.z)) << 1
    }

    /// 0x463af0.
    fn quadrant(&self, q: usize) -> Self {
        let half = |v: [f32; 2], lower: bool| {
            let m = Self::middle(v);
            if lower { [v[0], m] } else { [m, v[1]] }
        };
        Self {
            x: half(self.x, q & 1 != 0),
            z: half(self.z, q & 2 != 0),
        }
    }

    /// 0x463a30: false only when all three corners lie strictly outside of the same side.
    fn touches(&self, triangle: &[Vec3; 3]) -> bool {
        let outside = |v: Vec3| {
            u8::from(v.x < self.x[0])
                | u8::from(v.z < self.z[0]) << 1
                | u8::from(v.x > self.x[1]) << 2
                | u8::from(v.z > self.z[1]) << 3
        };
        triangle.iter().fold(15, |all, &v| all & outside(v)) == 0
    }
}

impl Tree {
    /// 0x463930.
    fn insert(&mut self, node: usize, depth: u32, bounds: Rect, corners: &[Vec3; 3], triangle: u32) {
        let quadrants: [Rect; 4] = std::array::from_fn(|q| bounds.quadrant(q));
        let touched = quadrants.map(|q| q.touches(corners));
        // 0x463c10: a triangle in all quadrants and in at least 5 of the 16 below them is not worth dividing
        let large = touched == [true; 4]
            && quadrants
                .iter()
                .flat_map(|q| (0..4).map(|k| q.quadrant(k)))
                .filter(|q| q.touches(corners))
                .count()
                >= 5;
        if depth >= MAX_DEPTH || large {
            self.nodes[node].triangles.insert(0, triangle);
            return;
        }
        for (q, bounds) in quadrants.into_iter().enumerate().filter(|&(q, _)| touched[q]) {
            let child = match self.nodes[node].children[q] {
                Some(child) => child as usize,
                None => {
                    self.nodes.push(Node::default());
                    let child = self.nodes.len() - 1;
                    self.nodes[node].children[q] = Some(child as u32);
                    child
                }
            };
            self.insert(child, depth + 1, bounds, corners, triangle);
        }
    }
}

impl Cell {
    fn corners(&self, triangle: u32) -> [Vec3; 3] {
        let t = &self.triangles[triangle as usize];
        t.vertices.map(|v| self.parts[t.part as usize].vertices[v as usize])
    }

    /// Ground parts of the mesh and their quadtree, 0x463300.
    fn set_ground(&mut self, mesh: &MeshSlot<MeshPartGeometry>) {
        if mesh.groups[0].is_empty() {
            return;
        }
        let [min_x, max_x, _, _, min_z, max_z] = mesh.bounds;
        self.coloured = mesh.flags & 1 != 0;
        self.tree.bounds = Rect {
            x: [min_x, max_x],
            z: [min_z, max_z],
        };
        self.tree.nodes = vec![Node::default()];
        for part in mesh.groups[0].iter().filter(|p| p.part.g & 2 != 0) {
            let n = self.parts.len() as u32;
            let (positions, _) = part.positions.as_chunks::<3>();
            self.parts.push(Part {
                texture: part.part.primary_texture,
                vertices: positions.iter().map(|&[x, y, z]| vec3(x, y, z)).collect(),
                colours: part.packed_attributes.to_vec(),
            });
            for strip in &part.part.strips {
                let strip = strip.to_vec();
                for (i, &[a, b, c]) in strip.array_windows::<3>().enumerate() {
                    if a == b || a == c || b == c {
                        continue;
                    }
                    let triangle = self.triangles.len() as u32;
                    self.triangles.push(Triangle {
                        part: n,
                        vertices: [a, b, c],
                        odd: i & 1 != 0,
                    });
                    let corners = self.corners(triangle);
                    self.tree.insert(0, 0, self.tree.bounds, &corners, triangle);
                }
                self.strips.push((n as usize, strip));
            }
        }
    }

    /// 0x463dd0 and 0x467d00: the point, relative to the cell, lies in the triangle seen from above.
    fn contains(&self, triangle: u32, x: f32, z: f32) -> bool {
        let mut p = self.corners(triangle).map(|v| [(r(v.x) - x).s(), (r(v.z) - z).s()]);
        if self.triangles[triangle as usize].odd {
            p.swap(0, 1);
        }
        let inside = |p: [f32; 2], q: [f32; 2]| r(q[0]) * (r(p[1]) - q[1]).s() - r((r(p[0]) - q[0]).s()) * q[1] >= 0.0;
        inside(p[0], p[1]) && inside(p[2], p[0]) && inside(p[1], p[2])
    }

    /// 0x463ce0: the first triangle on the way from the root down to the point.
    fn find(&self, x: f32, z: f32) -> Option<u32> {
        let mut bounds = self.tree.bounds;
        let mut node = self.tree.nodes.first();
        while let Some(n) = node {
            if let Some(&t) = n.triangles.iter().find(|&&t| self.contains(t, x, z)) {
                return Some(t);
            }
            let q = bounds.quadrant_of(x, z);
            bounds = bounds.quadrant(q);
            node = n.children[q].map(|c| &self.tree.nodes[c as usize]);
        }
        None
    }

    /// Height above the cell and normal at a point of a triangle.
    fn plane(&self, triangle: u32, x: f32, z: f32) -> (f32, Vec3) {
        let [a, b, c] = self.corners(triangle);
        let n = if self.triangles[triangle as usize].odd {
            b.minus(c).cross(a.minus(b))
        } else {
            a.minus(c).cross(b.minus(a))
        }
        .unit();
        let (dx, dz) = (r(a.x) - x, r(a.z) - z);
        let height = r(a.y) - (-(dx * n.x) - dz * n.z) / n.y;
        (height.s(), n)
    }
}

/// 0x429cb0: where the line `w0`-`w1` crosses the line `p0`-`p1` in the ground plane.
pub(crate) struct Crossing {
    pub point: Vec3,
    /// Place on `w0`-`w1`, 0..=1 between them.
    pub on_wall: f32,
    /// Place on `p0`-`p1`.
    pub on_path: f32,
}

impl Crossing {
    pub fn new(w0: Vec3, w1: Vec3, p0: Vec3, p1: Vec3) -> Option<Self> {
        let (wall, path) = (w1.minus(w0), p1.minus(p0));
        let k = path.cross(wall).y;
        if k == 0.0 {
            return None;
        }
        let gap = w0.minus(p0);
        let inverse = (Real::ONE / k).s();
        let on_wall = (r(gap.cross(path).y) * inverse).s();
        let on_path = (r(gap.cross(wall).y) * inverse).s();
        Some(Self {
            point: wall.times(r(on_wall)).plus(w0),
            on_wall,
            on_path,
        })
    }

    /// Both places lie between their ends.
    pub fn within(&self) -> bool {
        let unit = 0.0..=1.0;
        unit.contains(&self.on_wall) && unit.contains(&self.on_path)
    }
}

/// CRC-32 of zlib.
struct Digest(u32);

impl Default for Digest {
    fn default() -> Self {
        Self(u32::MAX)
    }
}

impl Digest {
    /// The polynomial 0xedb88320 for each byte.
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut bit) = (i as u32, 0);
            while bit < 8 {
                c = c >> 1 ^ if c & 1 != 0 { 0xedb8_8320 } else { 0 };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };

    fn add(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0 >> 8 ^ Self::TABLE[(self.0 as u8 ^ b) as usize];
        }
    }

    fn value(&self) -> u64 {
        u64::from(!self.0)
    }
}

fn word(record: &[u8], i: usize) -> u32 {
    let b = &record[4 * i..4 * i + 4];
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

impl Geometry {
    /// Builds grid, walls and quadtrees (0x45e800, 0x463300). `surface_types` are the names of SURFACE.DAT by id
    /// ([`SURFACE_NAMES`]) and `default` the surface of textures that match none (0x501870).
    pub fn new(track: &TrackFiles, surface_types: &[&str], default: u8) -> Result<Self, String> {
        let root = format!("{}_CUT_UP", track.name);
        let scene = &track.scene.roots;
        let root = track
            .info
            .shapes
            .iter()
            .position(|s| s.eq_ignore_ascii_case(&root))
            .and_then(|i| scene.get(i))
            .ok_or_else(|| format!("the track file has no shape {root}"))?;
        struct Sector {
            shape: usize,
            linked: bool,
            x: f32,
            size: f32,
            z: f32,
        }
        let sectors: Vec<Sector> = root
            .secondary_records
            .iter()
            .map(|b: &[u8; SECONDARY_RECORD_BYTES]| Sector {
                shape: word(b, 0) as usize,
                linked: word(b, 1) & 0xffff != 0xffff,
                x: f32::from_bits(word(b, 2)),
                size: f32::from_bits(word(b, 3)),
                z: f32::from_bits(word(b, 4)),
            })
            .collect();
        let size = sectors.iter().rev().map(|s| s.size).find(|&s| s != 0.0).unwrap_or(64.0);
        let extent = |f: fn(&Sector) -> f32| {
            let first = sectors.first().map_or(0.0, f);
            sectors.iter().map(f).fold([first; 2], |[lo, hi], v| {
                [if v < lo { v } else { lo }, if v > hi { v } else { hi }]
            })
        };
        let ([min_x, max_x], [min_z, max_z]) = (extent(|s| s.x), extent(|s| s.z));
        let count = |lo: f32, hi: f32| ((r(hi) - lo) * (Real::ONE / size)).to_i32() + 1;
        let corner = |lo: f32| (r(lo) - r(size) * 0.5f32).s();
        let mut g = Self {
            x0: corner(min_x),
            z0: corner(min_z),
            size,
            nx: count(min_x, max_x),
            nz: count(min_z, max_z),
            cells: Vec::new(),
            wall_materials: track.info.boundary_types.iter().map(|n| wall_material(n)).collect(),
            surfaces: track
                .textures
                .iter()
                .map(|t| surface_of(t, surface_types).unwrap_or(default))
                .collect(),
        };
        // the original's table has 256 places, all of which begin with the default
        g.surfaces.resize(g.surfaces.len().max(256), default);
        g.cells.resize_with((g.nx * g.nz) as usize, || None);
        for sector in sectors.iter().filter(|s| !s.linked) {
            let Some(at) = g.cell_at(sector.x, sector.z) else {
                continue;
            };
            let shape = scene
                .get(sector.shape)
                .ok_or_else(|| format!("sector shape {} does not exist", sector.shape))?;
            let mut cell = Cell {
                x: sector.x,
                z: sector.z,
                walls: shape.boundaries.iter().map(Wall::read).collect(),
                parts: Vec::new(),
                triangles: Vec::new(),
                strips: Vec::new(),
                tree: Tree::default(),
                coloured: false,
            };
            if let Some(mesh) = track.meshes.get(shape.mesh_slot_id as usize) {
                cell.set_ground(mesh);
            }
            g.cells[at] = Some(cell);
        }
        Ok(g)
    }

    /// A level ground at height 0 without material and walls, `reach` m to each side: the plane on which the reference runs of single cars
    /// drive (`car-tyres-suspension.md` 16). The normal is exactly (0, 1, 0) when `reach` is a power of two.
    pub fn level(reach: f32) -> Self {
        let corner = |x: f32, z: f32| vec3(x * reach, 0.0, z * reach);
        let mut cell = Cell {
            x: 0.0,
            z: 0.0,
            walls: Vec::new(),
            parts: vec![Part {
                texture: None,
                vertices: vec![
                    corner(-1.0, -1.0),
                    corner(-1.0, 1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                ],
                colours: vec![u32::MAX; 4],
            }],
            triangles: Vec::new(),
            strips: vec![(0, vec![0, 1, 2, 3])],
            tree: Tree {
                bounds: Rect {
                    x: [-reach, reach],
                    z: [-reach, reach],
                },
                nodes: vec![Node::default()],
            },
            coloured: false,
        };
        for (i, odd) in [(0, false), (1, true)] {
            cell.triangles.push(Triangle {
                part: 0,
                vertices: [i, i + 1, i + 2],
                odd,
            });
            let corners = cell.corners(u32::from(i));
            cell.tree.insert(0, 0, cell.tree.bounds, &corners, u32::from(i));
        }
        Self {
            x0: -reach,
            z0: -reach,
            size: 2.0 * reach,
            nx: 1,
            nz: 1,
            cells: vec![Some(cell)],
            ..Self::default()
        }
    }

    /// The same ground with other walls in every cell, for scenes of one's own.
    pub fn with_walls(mut self, walls: &[Wall]) -> Self {
        for cell in self.cells.iter_mut().flatten() {
            cell.walls = walls.to_vec();
        }
        self
    }

    /// Column and row of a point; they may lie outside of the grid (0x45e3a0).
    fn column_row(&self, x: f32, z: f32) -> (i32, i32) {
        let k = Real::ONE / self.size;
        (((r(x) - self.x0) * k).to_i32(), ((r(z) - self.z0) * k).to_i32())
    }

    /// 0x45e520.
    fn index(&self, ix: i32, iz: i32) -> Option<usize> {
        let inside = (0..self.nx).contains(&ix) && (0..self.nz).contains(&iz);
        inside.then(|| (iz * self.nx + ix) as usize)
    }

    /// 0x45e4e0.
    fn cell_at(&self, x: f32, z: f32) -> Option<usize> {
        let (ix, iz) = self.column_row(x, z);
        self.index(ix, iz)
    }

    /// The grid has a cell at a point (0x45e4e0). Skid marks and light areas belong to cells.
    pub fn has_cell(&self, x: f32, z: f32) -> bool {
        self.cell_at(x, z).is_some_and(|i| self.cell(i).is_some())
    }

    /// Low and high corner, x and z, of the cell at a point as 0x461c30 works them out, if the grid has one.
    pub fn cell_corners(&self, x: f32, z: f32) -> Option<[[f32; 2]; 2]> {
        let (ix, iz) = self.column_row(x, z);
        self.cell(self.index(ix, iz)?)?;
        let low = [(ix, self.x0), (iz, self.z0)].map(|(i, start)| (Real::int(i) * self.size + start).s());
        Some([low, low.map(|v| (r(v) + self.size).s())])
    }

    /// Column and row of a point; they may lie outside of the grid.
    pub fn place(&self, x: f32, z: f32) -> [i32; 2] {
        let (column, row) = self.column_row(x, z);
        [column, row]
    }

    /// The cells that a query looks into: the one of the point and the three next to its nearest corner.
    fn neighbours(&self, x: f32, z: f32) -> [Option<usize>; 4] {
        let (ix, iz) = self.column_row(x, z);
        // 0x45e430: from the middle of the cell
        let offset = |v: f32, start: f32, i: i32| {
            let middle = r(self.size) * 0.5f32 + Real::int(i.wrapping_mul(r(self.size).to_i32()));
            (r((r(v) - start).s()) - middle).s()
        };
        let (dx, dz) = (offset(x, self.x0, ix), offset(z, self.z0, iz));
        let side = |d: f32| if d < 0.0 { -1 } else { 1 };
        let (sx, sz) = (side(dx), side(dz));
        // A point far outside or invalid has the column i32::MIN; the original's additions wrap.
        let (next_x, next_z) = (ix.wrapping_add(sx), iz.wrapping_add(sz));
        let (own, corner) = ((ix, iz), (next_x, next_z));
        let (across_x, across_z) = ((next_x, iz), (ix, next_z));
        let order = if dx.abs() <= dz.abs() {
            [own, across_z, corner, across_x]
        } else {
            [own, across_x, corner, across_z]
        };
        order.map(|(ix, iz)| self.index(ix, iz))
    }

    fn cell(&self, index: usize) -> Option<&Cell> {
        self.cells.get(index)?.as_ref()
    }

    /// 0x4676b0: the ground under (x, z). `last` is the triangle, height and normal of the caller's last query.
    pub fn query(&self, x: f32, z: f32, last: &Ground) -> Ground {
        for index in self.neighbours(x, z).into_iter().flatten() {
            let Some(cell) = self.cell(index) else { continue };
            let (lx, lz) = ((r(x) - cell.x).s(), (r(z) - cell.z).s());
            let known = last
                .triangle
                .filter(|t| t.cell as usize == index && cell.contains(t.triangle, lx, lz));
            let triangle = match known {
                Some(t) => Some(t.triangle),
                None => cell.find(lx, lz),
            };
            if let Some(triangle) = triangle {
                let (height, normal) = cell.plane(triangle, lx, lz);
                return Ground {
                    height,
                    normal,
                    triangle: Some(TriangleRef {
                        cell: index as u32,
                        triangle,
                    }),
                };
            }
        }
        Ground {
            triangle: None,
            ..*last
        }
    }

    /// [`Geometry::query`] through the cache of a contact point. `None`: no ground; height and normal are then those in the cache.
    pub fn query_cached(&self, x: f32, z: f32, cache: &mut GroundCache) -> Option<f32> {
        cache.ground = self.query(x, z, &cache.ground);
        cache.ground.triangle?;
        (cache.x, cache.z) = (x, z);
        Some(cache.ground.height)
    }

    /// Finds the triangle of a cache that was read from an image, which holds only what was found there.
    pub fn recall(&self, cache: &mut GroundCache) {
        let (x, z) = (cache.x, cache.z);
        let Some(first) = self.query(x, z, &Ground::default()).triangle else {
            return;
        };
        let same = |t: TriangleRef| {
            let cell = self.cell(t.cell as usize)?;
            let (lx, lz) = ((r(x) - cell.x).s(), (r(z) - cell.z).s());
            let found = cell.contains(t.triangle, lx, lz) && cell.plane(t.triangle, lx, lz).1 == cache.ground.normal;
            found.then_some(t)
        };
        let count = self.cell(first.cell as usize).map_or(0, |c| c.triangles.len() as u32);
        cache.ground.triangle = same(first).or_else(|| {
            (0..count).find_map(|triangle| {
                same(TriangleRef {
                    cell: first.cell,
                    triangle,
                })
            })
        });
    }

    /// Number of columns and rows; size of a cell, x and z of the corner.
    pub fn grid(&self) -> ([i32; 2], [f32; 3]) {
        ([self.nx, self.nz], [self.size, self.x0, self.z0])
    }

    /// For each cell that exists: column, row, number of walls and their digest, number of ground parts, of the triangles in the quadtree and
    /// a digest of all of them. To compare a track with the original's.
    pub fn digest(&self) -> Vec<[u64; 7]> {
        let mut out = Vec::new();
        for (index, cell) in self.cells.iter().enumerate() {
            let Some(cell) = cell else { continue };
            let mut walls = Digest::default();
            for w in &cell.walls {
                let floats = [w.x, w.z, w.dx, w.dz, w.length, w.inverse_length];
                walls.add(&(w.kind << 16).to_le_bytes());
                floats.iter().for_each(|f| walls.add(&f.to_le_bytes()));
            }
            let mut ground = Digest::default();
            for (n, p) in cell.parts.iter().enumerate() {
                ground.add(&p.texture.unwrap_or(u16::MAX).to_le_bytes());
                for v in &p.vertices {
                    [v.x, v.y, v.z].iter().for_each(|f| ground.add(&f.to_le_bytes()));
                }
                let strips = cell.strips.iter().filter(|s| s.0 == n);
                strips.flat_map(|s| &s.1).for_each(|i| ground.add(&i.to_le_bytes()));
            }
            let mut triangles = 0;
            let mut todo: Vec<u32> = cell.tree.nodes.first().map(|_| 0).into_iter().collect();
            while let Some(node) = todo.pop() {
                let node = &cell.tree.nodes[node as usize];
                triangles += node.triangles.len() as u64;
                ground.add(&(node.triangles.len() as u16).to_le_bytes());
                for &t in &node.triangles {
                    let t = &cell.triangles[t as usize];
                    ground.add(&[t.part as u8]);
                    t.vertices.iter().for_each(|v| ground.add(&v.to_le_bytes()));
                }
                todo.extend(node.children.iter().rev().flatten());
            }
            let (x, z) = (index as u64 % self.nx as u64, index as u64 / self.nx as u64);
            out.push([
                x,
                z,
                cell.walls.len() as u64,
                walls.value(),
                cell.parts.len() as u64,
                triangles,
                ground.value(),
            ]);
        }
        out
    }

    /// 0x45e560: the walls of the cell that holds (x, z), in file order.
    pub fn walls(&self, x: f32, z: f32) -> &[Wall] {
        self.cell_at(x, z)
            .and_then(|i| self.cell(i))
            .map_or(&[], |c| c.walls.as_slice())
    }

    /// 0x465300: METAL 2, WOOD 3, HEDGE 4, STONE 5, else 1.
    pub fn wall_material(&self, wall: &Wall) -> u8 {
        self.wall_materials.get(wall.kind as usize).copied().unwrap_or(1)
    }

    fn texture(&self, triangle: TriangleRef) -> Option<u16> {
        let cell = self.cell(triangle.cell as usize)?;
        cell.parts[cell.triangles[triangle.triangle as usize].part as usize].texture
    }

    /// 0x466ed0: texture index and surface id of a triangle, `None` without a material.
    pub fn surface(&self, triangle: TriangleRef) -> Option<(u32, u8)> {
        let texture = self.texture(triangle)?;
        Some((u32::from(texture), self.surface_of_texture(texture)))
    }

    /// Surface id of a texture (0x8f2070).
    pub fn surface_of_texture(&self, texture: u16) -> u8 {
        self.surfaces.get(texture as usize).copied().unwrap_or(0)
    }

    /// The word that a contact point keeps for its texture (+0x68).
    pub fn surface_word(texture: u32) -> i32 {
        (texture << 16 | TRACK_HANDLE) as i32
    }

    /// 0x466f20: vertex colour of the ground at a point of a triangle, ARGB, for the dirt (`effects.md` 4). White when the mesh has none.
    ///
    /// The bytes 128..=255 count as 127..=254, as in the original (it adds 255 to the signed bytes).
    pub fn colour(&self, triangle: TriangleRef, x: f32, z: f32) -> u32 {
        let Some(cell) = self.cell(triangle.cell as usize).filter(|c| c.coloured) else {
            return u32::MAX;
        };
        let t = cell.triangles[triangle.triangle as usize];
        let colours = &cell.parts[t.part as usize].colours;
        let p = vec3((r(x) - cell.x).s(), 0.0, (r(z) - cell.z).s());
        let v = cell.corners(triangle.triangle).map(|v| vec3(v.x, 0.0, v.z));
        let mut sum = [0.0f32; 3];
        let mut opposite = Vec3::ZERO;
        // each corner weighs as the point lies between it and the opposite side
        for (corner, side) in [(2, (0, 1)), (1, (0, 2)), (0, (1, 2))] {
            if let Some(c) = Crossing::new(v[side.0], v[side.1], p, v[corner]) {
                opposite = c.point;
            }
            let whole = opposite.distance(v[corner]).s();
            let part = p.distance(v[corner]).s();
            if !(part > 0.0 && whole > 0.0) {
                continue;
            }
            let weight = (1.0 - r(part) / whole).s();
            let bytes = colours[t.vertices[corner] as usize].to_le_bytes();
            for (sum, byte) in sum.iter_mut().zip(bytes) {
                let c = f32::from(byte as i8);
                let c = if c < 0.0 { c + 255.0 } else { c };
                *sum = (r(weight) * c + *sum).s();
            }
        }
        let [r, g, b] = sum.map(|c| c.clamp(0.0, 255.0) as u8);
        u32::from_le_bytes([b, g, r, 0xff])
    }
}

/// 0x45e150: material numbers of the wall kinds by name.
fn wall_material(name: &str) -> u8 {
    match name.to_ascii_uppercase().as_str() {
        "METAL" => 2,
        "WOOD" => 3,
        "HEDGE" => 4,
        "STONE" => 5,
        _ => 1,
    }
}

/// 0x5233b0: the longest type name that the texture name begins with. The last type is the same as none.
fn surface_of(texture: &str, types: &[&str]) -> Option<u8> {
    let mut best: Option<(usize, usize)> = None;
    for (id, name) in types.iter().enumerate() {
        let begins = texture.get(..name.len()).is_some_and(|t| t.eq_ignore_ascii_case(name));
        if begins && best.is_none_or(|(_, n)| name.len() > n) {
            best = Some((id, name.len()));
        }
    }
    best.filter(|&(id, _)| id + 1 != types.len()).map(|(id, _)| id as u8)
}
