//! The collision world of a real track, ported from `TrackSpatial` in `engine/src/physics/trackSpatial.ts`: the
//! upward triangles of the track mesh in a grid (ground height, normal and surface), the racing line's spline (track
//! progress, the corridor and its fallback ground), and the scene's boundary segments (barriers and walls), with the
//! queries the vehicle simulation and the race logic make of them.
//!
//! Every query returns the same `f64`s as TypeScript, bit for bit, and lists contacts and candidates in the same order:
//! the grid walks cells in TypeScript's order and lists each value at its first occurrence, which this port works out
//! from the value's cell range instead of TypeScript's per-query stamps, so the queries take `&self` and allocate
//! nothing on the ground path.
//!
//! Not ported: the `surfaceNameForPart` option (no caller passes it; every triangle takes the default surface).

// `!(a > b)` is TypeScript's test, true for NaN; the ports keep it as written.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::collections::HashMap;

use fr3_formats::databases::{Database, RacingLine, SurfaceRecord};
use fr3_formats::scene::SceneDatabase;
use fr3_formats::xbx::{MeshPartGeometry, MeshSlot};

use crate::js::{clamp, js_max, js_min, lerp, pow};
use crate::jsmath::hypot;
use crate::track::{BarrierContact, GroundHit, GroundSurface, Track, WorldSphere};

type Vec3 = [f64; 3];

/// `TrackSpatialOptions`, without `surfaceNameForPart`.
#[derive(Clone, Copy, Debug, Default)]
pub struct TrackSpatialOptions<'a> {
    pub surfaces: Option<&'a Database<SurfaceRecord>>,
    /// `defaultSurfaceName`, `""` when absent.
    pub default_surface_name: &'a str,
    pub cell_size: Option<f64>,
    /// `slotOffsetsApplied`: `Some(false)` when the model was parsed without its sector offsets.
    pub slot_offsets_applied: Option<bool>,
    pub corridor_margin: Option<f64>,
    /// `boundaryTypes`, indexed by each root boundary's first word.
    pub boundary_types: Option<&'a [String]>,
}

/// `TrackProgress`: where (x, z) is along the racing line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackProgress {
    pub interpolant: f64,
    pub segment_index: f64,
    pub distance_along_track: f64,
    pub lateral_offset: f64,
    pub half_width: f64,
    pub point: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub curvature_radius: f64,
}

#[derive(Clone, Copy, Debug)]
struct Triangle {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    normal: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    x: f64,
    z: f64,
    dx: f64,
    dz: f64,
    length: f64,
    nx: f64,
    nz: f64,
}

/// `Number.isSafeInteger`.
fn is_safe_integer(value: f64) -> bool {
    value.is_finite() && value.trunc() == value && value.abs() <= 9_007_199_254_740_991.0
}

/// `Grid<T>` over value indices `0..n`: a cell map keyed by integer cell coordinates, the cells in creation order and
/// the oversized values.
#[derive(Clone, Debug)]
struct Grid {
    size: f64,
    cells: HashMap<(i64, i64), u32>,
    /// Cell contents, in creation order.
    all_cells: Vec<Vec<u32>>,
    oversized: Vec<u32>,
    /// Each indexed value's cell range `[left, near, right, far]` (unused for oversized values).
    ranges: Vec<[i64; 4]>,
}

impl Grid {
    fn new(size: f64) -> Self {
        Grid {
            size,
            cells: HashMap::new(),
            all_cells: Vec::new(),
            oversized: Vec::new(),
            ranges: Vec::new(),
        }
    }

    /// `insert`, for the next value index, which it returns.
    fn insert(&mut self, min_x: f64, min_z: f64, max_x: f64, max_z: f64) -> u32 {
        let value = self.ranges.len() as u32;
        let [left, near, right, far] = [min_x, min_z, max_x, max_z].map(|n| (n / self.size).floor());
        if ![left, near, right, far].into_iter().all(is_safe_integer)
            || (right - left + 1.0) * (far - near + 1.0) > 1024.0
        {
            self.ranges.push([0; 4]);
            self.oversized.push(value);
            return value;
        }
        let range = [left as i64, near as i64, right as i64, far as i64];
        self.ranges.push(range);
        for x in range[0]..=range[2] {
            for z in range[1]..=range[3] {
                match self.cells.get(&(x, z)) {
                    Some(&cell) => self.all_cells[cell as usize].push(value),
                    None => {
                        self.cells.insert((x, z), self.all_cells.len() as u32);
                        self.all_cells.push(vec![value]);
                    }
                }
            }
        }
        value
    }

    /// The integer cell coordinate of `n`, `None` where TypeScript's `Map` lookup could find no cell.
    fn key(&self, n: f64) -> Option<i64> {
        let cell = (n / self.size).floor();
        is_safe_integer(cell).then_some(cell as i64)
    }

    /// `cell(x, z)`: the values indexed in the cell containing (x, z), without the oversized ones.
    fn cell(&self, x: f64, z: f64) -> &[u32] {
        match (self.key(x), self.key(z)) {
            (Some(x), Some(z)) => self
                .cells
                .get(&(x, z))
                .map_or(&[], |&cell| &self.all_cells[cell as usize]),
            _ => &[],
        }
    }

    /// `near(x, z, radius)`: calls `visit` with each distinct value within `radius` of (x, z), oversized values first,
    /// then cell by cell (X outer, Z inner), each value at its first occurrence.
    fn near(&self, x: f64, z: f64, radius: f64, mut visit: impl FnMut(u32)) {
        for &value in &self.oversized {
            visit(value);
        }
        let left = ((x - radius) / self.size).floor();
        let right = ((x + radius) / self.size).floor();
        let near = ((z - radius) / self.size).floor();
        let far = ((z + radius) / self.size).floor();
        if !(is_safe_integer(left) && is_safe_integer(near) && is_safe_integer(right) && is_safe_integer(far))
            || (right - left + 1.0) * (far - near + 1.0) > 1024.0
        {
            // Every cell in creation order: a value comes first in the earliest-created of its cells.
            for (index, cell) in self.all_cells.iter().enumerate() {
                for &value in cell {
                    if self.first_created_cell(value) == index as u32 {
                        visit(value);
                    }
                }
            }
            return;
        }
        let [left, near, right, far] = [left as i64, near as i64, right as i64, far as i64];
        for cx in left..=right {
            for cz in near..=far {
                let Some(&cell) = self.cells.get(&(cx, cz)) else {
                    continue;
                };
                for &value in &self.all_cells[cell as usize] {
                    // Every cell of a value's range exists, so its first cell in this walk is the first of the window.
                    let [value_left, value_near, ..] = self.ranges[value as usize];
                    if cx == value_left.max(left) && cz == value_near.max(near) {
                        visit(value);
                    }
                }
            }
        }
    }

    fn first_created_cell(&self, value: u32) -> u32 {
        let [left, near, right, far] = self.ranges[value as usize];
        let mut first = u32::MAX;
        for x in left..=right {
            for z in near..=far {
                first = first.min(self.cells[&(x, z)]);
            }
        }
        first
    }
}

/// `unit(x, y, z)`: the unit vector, or straight up for a near-zero one.
fn unit(x: f64, y: f64, z: f64) -> Vec3 {
    let length = hypot([x, y, z]);
    if length > 1e-9 {
        [x / length, y / length, z / length]
    } else {
        [0.0, 1.0, 0.0]
    }
}

/// `wrap(value, count)`: JavaScript's `((value % count) + count) % count`.
fn wrap(value: f64, count: f64) -> f64 {
    ((value % count) + count) % count
}

/// `edgeSide`: which side of the XZ edge p → q the point (x, z) lies on.
#[inline]
fn edge_side(p: &Vec3, q: &Vec3, x: f64, z: f64) -> f64 {
    (q[0] - p[0]) * (z - p[2]) - (q[2] - p[2]) * (x - p[0])
}

/// `Math.round`: halves round towards +∞.
fn js_round(value: f64) -> f64 {
    let up = value.ceil();
    if up - 0.5 > value { up - 1.0 } else { up }
}

/// `wrapTrackProgress` (`engine/src/game/aiDriver.ts`): `u - Math.floor(u)`.
pub fn wrap_track_progress(u: f64) -> f64 {
    u - u.floor()
}

/// `trackProgressDelta(previous, current)`: the signed change in track progress, wrapped to [-0.5, 0.5).
pub fn track_progress_delta(previous: f64, current: f64) -> f64 {
    wrap_track_progress(current - previous + 0.5) - 0.5
}

/// A track's collision world: `TrackSpatial`.
#[derive(Clone, Debug)]
pub struct TrackSpatial {
    ground: Grid,
    triangles: Vec<Triangle>,
    barriers: Grid,
    barrier_segments: Vec<Segment>,
    segments: Grid,
    positions: Vec<Vec3>,
    /// The racing line's points: `width`, `curvature_radius` and `forward`, by point.
    line: Vec<(f64, f64, Vec3)>,
    edge_modifier: f64,
    segment_count: usize,
    length: f64,
    default_surface_name: String,
    default_surface: Option<GroundSurface>,
    /// The surface every mesh triangle takes (`surfaces.get(defaultSurfaceName)`; without `surfaceNameForPart` they
    /// all take the default).
    triangle_surface: Option<GroundSurface>,
    corridor_margin: f64,
    cell_size: f64,
    has_scene_barriers: bool,
}

fn ground_surface(record: &SurfaceRecord) -> GroundSurface {
    GroundSurface {
        friction: record.fields.friction,
        drag: record.fields.drag,
        valid_racing_surface: record.fields.valid_racing_surface,
    }
}

impl TrackSpatial {
    /// `new TrackSpatial(model, scene, racingLine, options)`.
    ///
    /// # Panics
    ///
    /// Where TypeScript throws: a cell size that is not a positive finite number.
    pub fn new(
        model: &[MeshSlot<'_, MeshPartGeometry<'_>>],
        scene: Option<&SceneDatabase<'_>>,
        racing_line: &RacingLine,
        options: TrackSpatialOptions<'_>,
    ) -> Self {
        // The authored sector spacing: the smallest gap between the distinct X (or Z) offsets of the cut-up meshes.
        let spacing = |axis: fn(&MeshSlot<'_, MeshPartGeometry<'_>>) -> f32| {
            let mut values: Vec<f64> = model
                .iter()
                .filter(|slot| slot.flags & 0x80 != 0)
                .map(|slot| f64::from(axis(slot)))
                .collect();
            // `[...new Set(values)].sort((a, b) => a - b)`: NaN offsets cannot come from a parsed f32 grid in practice,
            // but keep JavaScript's set semantics (SameValueZero) and numeric sort for finite values.
            values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            values.dedup_by(|a, b| a == b);
            values
                .windows(2)
                .fold(f64::INFINITY, |min, pair| js_min(min, pair[1] - pair[0]))
        };
        let authored = js_min(spacing(|slot| slot.offset_x), spacing(|slot| slot.offset_z));
        let cell_size = options.cell_size.unwrap_or(if authored.is_finite() && authored >= 1.0 {
            authored
        } else {
            64.0
        });
        assert!(cell_size.is_finite() && cell_size > 0.0, "Invalid track cell size");
        let default_surface_name = options.default_surface_name.to_owned();
        let lookup = |name: &str| {
            options
                .surfaces
                .and_then(|surfaces| surfaces.get(&name.to_lowercase()))
                .map(ground_surface)
        };
        let default_surface = lookup(&default_surface_name);
        let mut track = TrackSpatial {
            ground: Grid::new(cell_size),
            triangles: Vec::new(),
            barriers: Grid::new(cell_size),
            barrier_segments: Vec::new(),
            segments: Grid::new(cell_size),
            positions: Vec::new(),
            line: racing_line
                .points
                .iter()
                .map(|p| (p.width, p.curvature_radius, p.forward))
                .collect(),
            edge_modifier: racing_line.edge_modifier,
            segment_count: 0,
            length: 0.0,
            triangle_surface: default_surface,
            default_surface,
            default_surface_name,
            corridor_margin: options.corridor_margin.unwrap_or(0.0),
            cell_size,
            has_scene_barriers: false,
        };

        // Sector vertices are in world space; other meshes are local props, used only when there are no sectors.
        let sector_slots: Vec<_> = model.iter().filter(|slot| slot.flags & 0x80 != 0).collect();
        let slots: Vec<_> = if sector_slots.is_empty() {
            model.iter().collect()
        } else {
            sector_slots
        };
        let tagged_ground = slots.iter().any(|slot| {
            slot.groups
                .iter()
                .any(|group| group.iter().any(|part| part.part.g & 2 != 0))
        });
        let offsets_unapplied = options.slot_offsets_applied == Some(false);
        for slot in slots {
            let sector = offsets_unapplied && slot.flags & 0x80 != 0;
            let x = if sector { f64::from(slot.offset_x) } else { 0.0 };
            let z = if sector { f64::from(slot.offset_z) } else { 0.0 };
            for group in &slot.groups {
                for part in group {
                    if tagged_ground && part.part.g & 2 == 0 {
                        continue;
                    }
                    let positions = &part.positions;
                    // `positions[i * 3]! + x`: an index past the end reads `undefined`, which makes NaN.
                    let read = |i: usize| positions.get(i).map_or(f64::NAN, |&v| f64::from(v));
                    let vertex = |i: u16| {
                        let i = usize::from(i) * 3;
                        [read(i) + x, read(i + 1), read(i + 2) + z]
                    };
                    for triangle in part.part.indices.as_chunks::<3>().0 {
                        let a = vertex(triangle[0]);
                        let b = vertex(triangle[1]);
                        let c = vertex(triangle[2]);
                        let [abx, aby, abz] = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                        let [acx, acy, acz] = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                        let ny = abz * acx - abx * acz;
                        if !(ny > 1e-8) || !(aby + acy + ny).is_finite() {
                            continue;
                        }
                        let normal = unit(aby * acz - abz * acy, ny, abx * acy - aby * acx);
                        if normal[1] < 0.05 {
                            continue;
                        }
                        let min3 = |p: f64, q: f64, r: f64| js_min(js_min(p, q), r);
                        let max3 = |p: f64, q: f64, r: f64| js_max(js_max(p, q), r);
                        track.ground.insert(
                            min3(a[0], b[0], c[0]),
                            min3(a[2], b[2], c[2]),
                            max3(a[0], b[0], c[0]),
                            max3(a[2], b[2], c[2]),
                        );
                        track.triangles.push(Triangle { a, b, c, normal });
                    }
                }
            }
        }

        track.positions = racing_line
            .points
            .iter()
            .map(|point| {
                let [x, y, z] = point.position;
                let height = track.mesh_ground(x, y, z, false).map_or(y, |(height, _)| height);
                [x, height, z]
            })
            .collect();
        track.segment_count = if track.positions.len() == 2 {
            1
        } else {
            track.positions.len()
        };
        let mut geometric_length = 0.0;
        for i in 0..track.segment_count {
            let a = track.position(i as f64);
            let b = track.position(i as f64 + 1.0);
            geometric_length += hypot([b[0] - a[0], b[2] - a[2]]);
            track.segments.insert(
                js_min(a[0], b[0]),
                js_min(a[2], b[2]),
                js_max(a[0], b[0]),
                js_max(a[2], b[2]),
            );
        }
        track.length = if racing_line.length > 0.0 {
            racing_line.length
        } else {
            geometric_length
        };
        if let Some(scene) = scene {
            track.add_scene_barriers(scene, options.boundary_types);
        }
        track
    }

    fn position(&self, index: f64) -> Vec3 {
        self.positions[wrap(index, self.positions.len() as f64) as usize]
    }

    /// The racing line's length used for `distanceAlongTrack`.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The grid's cell size.
    pub fn cell_size(&self) -> f64 {
        self.cell_size
    }

    /// The number of upward mesh triangles indexed for ground queries.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// The number of scene barrier segments kept.
    pub fn barrier_count(&self) -> usize {
        self.barrier_segments.len()
    }

    /// The scene barrier segments kept, as `[x, z, end_x, end_z]`.
    pub fn barrier_segments(&self) -> impl Iterator<Item = [f64; 4]> + '_ {
        self.barrier_segments
            .iter()
            .map(|s| [s.x, s.z, s.x + s.dx * s.length, s.z + s.dz * s.length])
    }

    /// The racing line's ground-snapped points (`positions`), in line order.
    pub fn line_positions(&self) -> &[Vec3] {
        &self.positions
    }

    /// `lineHeights()`: the ground height under each racing-line point.
    pub fn line_heights(&self) -> Vec<f64> {
        self.positions.iter().map(|p| p[1]).collect()
    }

    /// The default surface's name (`defaultSurfaceName`).
    pub fn default_surface_name(&self) -> &str {
        &self.default_surface_name
    }

    /// `meshGround(x, y, z, out, below)`: the height and triangle of the closest upward triangle under (x, z) to height
    /// `y` (ties to the higher), or with `below` the highest at or below `y`.
    fn mesh_ground(&self, x: f64, y: f64, z: f64, below: bool) -> Option<(f64, usize)> {
        let mut best: Option<usize> = None;
        let mut best_height = 0.0;
        let mut best_gap = f64::INFINITY;
        for list in [self.ground.cell(x, z), &self.ground.oversized[..]] {
            for &index in list {
                let Triangle { a, b, c, normal } = &self.triangles[index as usize];
                if edge_side(a, b, x, z) > 1e-7 || edge_side(b, c, x, z) > 1e-7 || edge_side(c, a, x, z) > 1e-7 {
                    continue;
                }
                let height = a[1] + ((a[0] - x) * normal[0] + (a[2] - z) * normal[2]) / normal[1];
                if below {
                    if height <= y && (best.is_none() || height > best_height) {
                        best = Some(index as usize);
                        best_height = height;
                    }
                } else {
                    let gap = (y - height).abs();
                    let floor = if best.is_some() { best_height } else { f64::NEG_INFINITY };
                    if gap < best_gap || (gap == best_gap && height > floor) {
                        best = Some(index as usize);
                        best_height = height;
                        best_gap = gap;
                    }
                }
            }
        }
        best.map(|index| (best_height, index))
    }

    fn mesh_hit(&self, height: f64, index: usize) -> GroundHit {
        GroundHit {
            hit: true,
            height,
            normal: self.triangles[index].normal,
            surface_name: self.surface_id(),
            surface: self.triangle_surface,
        }
    }

    fn surface_id(&self) -> u32 {
        u32::from(!self.default_surface_name.is_empty())
    }

    /// `queryGroundBelowInto(x, top, z)`: the highest upward triangle at or below `top`, else `queryGroundInto`.
    pub fn query_ground_below(&self, x: f64, top: f64, z: f64) -> GroundHit {
        match self.mesh_ground(x, top, z, true) {
            Some((height, index)) => self.mesh_hit(height, index),
            None => self.query_ground(x, top, z),
        }
    }

    /// `queryGroundInto(x, y, z)`: the closest mesh triangle to height `y`, else the racing line's corridor.
    pub fn query_ground(&self, x: f64, y: f64, z: f64) -> GroundHit {
        if let Some((height, index)) = self.mesh_ground(x, y, z, false) {
            return self.mesh_hit(height, index);
        }
        let progress = self.query_progress(x, z, None);
        let distance = hypot([x - progress.point[0], z - progress.point[2]]);
        let hit = !self.positions.is_empty() && distance <= self.corridor_half_width(&progress) + 2.0;
        let TrackProgress { forward, point, .. } = progress;
        GroundHit {
            hit,
            height: if hit { point[1] } else { y },
            normal: if hit {
                unit(
                    -forward[0] * forward[1],
                    1.0 - pow(forward[1], 2.0),
                    -forward[2] * forward[1],
                )
            } else {
                [0.0, 1.0, 0.0]
            },
            surface_name: if hit { self.surface_id() } else { 0 },
            surface: if hit { self.default_surface } else { None },
        }
    }

    fn corridor_half_width(&self, progress: &TrackProgress) -> f64 {
        let edge = if self.edge_modifier > 0.0 {
            self.edge_modifier
        } else {
            1.0
        };
        js_max(0.0, progress.half_width * edge + self.corridor_margin)
    }

    /// `curve(i, t)`: the Catmull-Rom point and tangent of segment `i` at `t`.
    fn curve(&self, i: f64, t: f64) -> (Vec3, Vec3) {
        let (p0, p1, p2, p3) = (
            self.position(i - 1.0),
            self.position(i),
            self.position(i + 1.0),
            self.position(i + 2.0),
        );
        let sample = |axis: usize| {
            let (a, b, c, d) = (p0[axis], p1[axis], p2[axis], p3[axis]);
            let m1 = (c - a) / 2.0;
            let m2 = (d - b) / 2.0;
            let q = 3.0 * (c - b) - 2.0 * m1 - m2;
            let r = 2.0 * (b - c) + m1 + m2;
            (b + t * (m1 + t * (q + t * r)), m1 + t * (2.0 * q + t * 3.0 * r))
        };
        let (x, dx) = sample(0);
        let (y, dy) = sample(1);
        let (z, dz) = sample(2);
        ([x, y, z], [dx, dy, dz])
    }

    /// `queryProgress(x, z, hintIndex)`.
    pub fn query_progress(&self, x: f64, z: f64, hint_index: Option<f64>) -> TrackProgress {
        let count = self.positions.len();
        let count_f = count as f64;
        let segment_count = self.segment_count as f64;
        let mut segment_index = 0.0;
        let mut t = 0.0;
        let mut best = f64::INFINITY;
        let test = |i: f64, segment_index: &mut f64, t: &mut f64, best: &mut f64| {
            let a = self.position(i);
            let b = self.position(i + 1.0);
            let dx = b[0] - a[0];
            let dz = b[2] - a[2];
            let length_sq = dx * dx + dz * dz;
            let fraction = if length_sq > 0.0 {
                clamp(((x - a[0]) * dx + (z - a[2]) * dz) / length_sq, 0.0, 1.0)
            } else {
                0.0
            };
            let distance = pow(x - a[0] - dx * fraction, 2.0) + pow(z - a[2] - dz * fraction, 2.0);
            if distance < *best {
                *best = distance;
                *segment_index = i;
                *t = fraction;
            }
        };
        if count > 0 {
            if let Some(hint) = hint_index.filter(|hint| hint.is_finite()) {
                test(wrap(hint.trunc(), segment_count), &mut segment_index, &mut t, &mut best);
            }
            self.segments.near(x, z, self.cell_size, |i| {
                test(f64::from(i), &mut segment_index, &mut t, &mut best)
            });
            if best > pow(self.cell_size, 2.0) {
                for i in 0..self.segment_count {
                    test(i as f64, &mut segment_index, &mut t, &mut best);
                }
            }
        }
        if count >= 3 {
            // Compare the adjacent cubics too: the closest chord may sit on the other side of a join from the closest
            // spline point.
            let (initial_index, initial_t) = (segment_index, t);
            best = f64::INFINITY;
            for (i, start) in [
                (initial_index, initial_t),
                (wrap(initial_index - 1.0, count_f), 1.0),
                (wrap(initial_index + 1.0, count_f), 0.0),
            ] {
                let mut fraction = start;
                for _ in 0..4 {
                    let (point, [dx, _, dz]) = self.curve(i, fraction);
                    let length_sq = dx * dx + dz * dz;
                    if length_sq < 1e-9 {
                        break;
                    }
                    let next = clamp(
                        fraction + ((x - point[0]) * dx + (z - point[2]) * dz) / length_sq,
                        0.0,
                        1.0,
                    );
                    if (next - fraction).abs() < 1e-6 {
                        break;
                    }
                    fraction = next;
                }
                let (point, _) = self.curve(i, fraction);
                let distance = pow(x - point[0], 2.0) + pow(z - point[2], 2.0);
                if distance < best {
                    best = distance;
                    segment_index = i;
                    t = fraction;
                }
            }
        }
        if count >= 3 && t >= 1.0 {
            segment_index = wrap(segment_index + 1.0, count_f);
            t = 0.0;
        }

        let a = self.line.get(segment_index as usize).copied();
        let b = if count > 0 {
            self.line.get(wrap(segment_index + 1.0, count_f) as usize).copied()
        } else {
            None
        };
        let start = if count > 0 {
            self.position(segment_index)
        } else {
            [x, 0.0, z]
        };
        let end = if count >= 3 {
            self.position(segment_index + 1.0)
        } else {
            self.positions.get(1).copied().unwrap_or(start)
        };
        let (point, tangent) = if count >= 3 {
            self.curve(segment_index, t)
        } else {
            (
                [
                    lerp(start[0], end[0], t),
                    lerp(start[1], end[1], t),
                    lerp(start[2], end[2], t),
                ],
                [end[0] - start[0], end[1] - start[1], end[2] - start[2]],
            )
        };
        let [dx, dy, dz] = if hypot([tangent[0], tangent[2]]) > 1e-9 {
            tangent
        } else {
            a.map_or([0.0, 0.0, 1.0], |a| a.2)
        };
        let forward = if hypot([dx, dz]) > 1e-9 {
            unit(dx, dy, dz)
        } else {
            [0.0, 0.0, 1.0]
        };
        let right = unit(forward[2], 0.0, -forward[0]);
        let interpolant = if self.segment_count > 0 {
            (segment_index + t) / segment_count
        } else {
            0.0
        };
        let a_width = a.map_or(0.0, |a| a.0);
        let a_radius = a.map_or(0.0, |a| a.1);
        TrackProgress {
            interpolant,
            segment_index,
            distance_along_track: interpolant * self.length,
            point,
            forward,
            right,
            lateral_offset: (x - point[0]) * right[0] + (z - point[2]) * right[2],
            half_width: js_max(0.0, lerp(a_width, b.map_or(a_width, |b| b.0), t) / 2.0),
            curvature_radius: lerp(a_radius, b.map_or(a_radius, |b| b.1), t),
        }
    }

    fn add_scene_barriers(&mut self, scene: &SceneDatabase<'_>, boundary_types: Option<&[String]>) {
        let mut seen: std::collections::HashSet<[u64; 4]> = std::collections::HashSet::new();
        // `${Math.round(x * 100)},...`: the string of each rounded number, so -0 and +0 are one key.
        let key = |value: f64| {
            let rounded = js_round(value * 100.0);
            (if rounded == 0.0 { 0.0 } else { rounded }).to_bits()
        };
        let f32_at = |raw: &[u8], at: usize| f64::from(f32::from_le_bytes(raw[at..at + 4].try_into().unwrap()));
        for root in &scene.roots {
            for raw in root.boundaries {
                let type_index = u32::from_le_bytes(raw[0..4].try_into().unwrap());
                let kind = boundary_types
                    .and_then(|types| types.get(type_index as usize))
                    .map(|kind| kind.to_uppercase());
                // Installed tracks put telegraph links on object placement lists; the cut-up roots also carry default
                // boundaries, so index 0 stays.
                if kind
                    .as_deref()
                    .is_some_and(|kind| kind.starts_with("TELEGRAPH_LINK_TYPE_"))
                    || (kind.is_none() && type_index != 0 && !root.secondary_records.is_empty())
                {
                    continue;
                }
                let x = f32_at(raw, 4);
                let z = f32_at(raw, 8);
                let length = f32_at(raw, 20);
                let end_x = x + f32_at(raw, 12) * length;
                let end_z = z + f32_at(raw, 16) * length;

                let length = hypot([end_x - x, end_z - z]);
                if !length.is_finite() || length < 1e-5 {
                    continue;
                }
                if !seen.insert([key(x), key(z), key(end_x), key(end_z)]) {
                    continue;
                }
                if self.crosses_racing_line(x, z, end_x, end_z) {
                    continue;
                }
                let dx = (end_x - x) / length;
                let dz = (end_z - z) / length;
                self.barriers
                    .insert(js_min(x, end_x), js_min(z, end_z), js_max(x, end_x), js_max(z, end_z));
                self.barrier_segments.push(Segment {
                    x,
                    z,
                    dx,
                    dz,
                    length,
                    nx: -dz,
                    nz: dx,
                });
                self.has_scene_barriers = true;
            }
        }
    }

    /// `crossesRacingLine`: whether the wall from (x, z) to (endX, endZ) crosses a racing-line chord.
    fn crosses_racing_line(&self, x: f64, z: f64, end_x: f64, end_z: f64) -> bool {
        let dx = end_x - x;
        let dz = end_z - z;
        let mut crosses = false;
        self.segments.near(
            (x + end_x) / 2.0,
            (z + end_z) / 2.0,
            js_max(dx.abs(), dz.abs()) / 2.0,
            |i| {
                if crosses {
                    return;
                }
                let [ax, _, az] = self.position(f64::from(i));
                let [bx, _, bz] = self.position(f64::from(i) + 1.0);
                let side_a = dx * (az - z) - dz * (ax - x);
                let side_b = dx * (bz - z) - dz * (bx - x);
                if side_a * side_b >= 0.0 {
                    return;
                }
                let side_start = (bx - ax) * (z - az) - (bz - az) * (x - ax);
                let side_end = (bx - ax) * (end_z - az) - (bz - az) * (end_x - ax);
                if side_start * side_end < 0.0 {
                    crosses = true;
                }
            },
        );
        crosses
    }

    /// `queryBarrierContacts(spheres)`, appended to `out`.
    pub fn query_barrier_contacts(&self, spheres: &[WorldSphere], out: &mut Vec<BarrierContact>) {
        for (sphere_index, sphere) in spheres.iter().enumerate() {
            let WorldSphere {
                center: [x, y, z],
                radius,
            } = *sphere;
            if !(radius > 0.0) || !(x + y + z + radius).is_finite() {
                continue;
            }
            self.barriers.near(x, z, radius, |k| {
                let s = &self.barrier_segments[k as usize];
                let delta_x = x - s.x;
                let delta_z = z - s.z;
                let along = delta_x * s.dx + delta_z * s.dz;
                let signed = delta_x * s.nx + delta_z * s.nz;
                if along >= -1e-5 && along <= s.length + 1e-5 {
                    if signed > -radius && signed < radius {
                        out.push(BarrierContact {
                            sphere_index,
                            point: [x - signed * s.nx, y, z - signed * s.nz],
                            penetration: radius - signed,
                            normal: [s.nx, 0.0, s.nz],
                        });
                    }
                } else if signed >= 0.0 && signed < radius {
                    let clamped = clamp(along, 0.0, s.length);
                    let px = s.x + s.dx * clamped;
                    let pz = s.z + s.dz * clamped;
                    let rx = x - px;
                    let rz = z - pz;
                    let dist_sq = rx * rx + rz * rz;
                    if dist_sq < radius * radius {
                        let dist = dist_sq.sqrt();
                        let nx = if dist > 1e-9 { rx / dist } else { s.nx };
                        let nz = if dist > 1e-9 { rz / dist } else { s.nz };
                        out.push(BarrierContact {
                            sphere_index,
                            point: [px, y, pz],
                            penetration: radius - dist,
                            normal: [nx, 0.0, nz],
                        });
                    }
                }
            });

            if self.has_scene_barriers || self.positions.is_empty() {
                continue;
            }
            let progress = self.query_progress(x, z, None);
            let TrackProgress {
                point,
                right,
                lateral_offset,
                ..
            } = progress;
            let half_width = self.corridor_half_width(&progress);
            let side = if lateral_offset < 0.0 { -1.0 } else { 1.0 };
            let penetration = lateral_offset.abs() + radius - half_width;
            if penetration > 0.0 && half_width > 0.0 {
                out.push(BarrierContact {
                    sphere_index,
                    point: [
                        point[0] + side * half_width * right[0],
                        y,
                        point[2] + side * half_width * right[2],
                    ],
                    normal: [-side * right[0], 0.0, -side * right[2]],
                    penetration,
                });
            }
        }
    }

    /// `queryProgress(x, z, 0)` at the racing line's first point (the origin without a line): where
    /// `new VehiclePhysics` puts a car given no position, through [`crate::sim::Vehicle::reset_to`].
    pub fn start_progress(&self) -> TrackProgress {
        let [x, _, z] = self.positions.first().copied().unwrap_or([0.0; 3]);
        // TypeScript reads the authored point, whose X and Z the ground snap keeps.
        self.query_progress(x, z, Some(0.0))
    }
}

impl Track for TrackSpatial {
    fn ground_below(&self, x: f64, top: f64, z: f64) -> GroundHit {
        self.query_ground_below(x, top, z)
    }

    fn ground(&self, x: f64, y: f64, z: f64) -> GroundHit {
        self.query_ground(x, y, z)
    }

    fn barrier_contacts(&self, spheres: &[WorldSphere], out: &mut Vec<BarrierContact>) {
        self.query_barrier_contacts(spheres, out);
    }

    fn reset_point(&self, x: f64, z: f64) -> ([f64; 3], [f64; 3]) {
        let progress = self.query_progress(x, z, None);
        (progress.point, progress.forward)
    }

    fn surface_name(&self, id: u32) -> &str {
        if id == 1 { &self.default_surface_name } else { "" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_round_rounds_halves_up() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert_eq!(js_round(-0.4).to_bits(), (-0.0f64).to_bits());
    }

    #[test]
    fn grid_lists_each_value_once_in_typescript_order() {
        let mut grid = Grid::new(10.0);
        let wide = grid.insert(-15.0, -15.0, 15.0, 15.0);
        let small = grid.insert(1.0, 1.0, 2.0, 2.0);
        let huge = grid.insert(-1e6, 0.0, 1e6, 1.0);
        let mut seen = Vec::new();
        grid.near(0.0, 0.0, 12.0, |v| seen.push(v));
        assert_eq!(seen, vec![huge, wide, small]);
        seen.clear();
        grid.near(f64::NAN, 0.0, 1.0, |v| seen.push(v));
        assert_eq!(seen, vec![huge, wide, small]);
    }

    #[test]
    fn progress_delta_wraps() {
        assert_eq!(track_progress_delta(0.95, 0.05), 0.10000000000000009);
        assert_eq!(track_progress_delta(0.05, 0.95), -0.10000000000000009);
    }
}
