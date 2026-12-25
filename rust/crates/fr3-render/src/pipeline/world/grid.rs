//! The cells of a track and what can be seen of them (0x45e800, 0x465d10, 0x466a80, 0x466ce0).

use std::sync::Arc;

use super::Scenery;
use crate::pipeline::math::{M4, cross, dot, normalise};
use crate::pipeline::model::{ModelSet, transform_bounds};
use crate::pipeline::object::{Object, Scene};
use crate::pipeline::view::{View, ViewKind};

/// Column and row of a cell.
pub type CellIndex = [usize; 2];

/// One square of the track.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    /// The ground.
    pub sector: Option<Object>,
    /// Radius about the centre at y = 0 of everything in the cell, and the same on the ground plane.
    pub radii: [f32; 2],
    /// Scenery.
    pub objects: Vec<Scenery>,
    /// Scenery that is shown only from near by.
    pub details: Vec<Scenery>,
    /// A wall line goes through the cell: its objects are tested one by one.
    pub touches_wall: bool,
    /// Street lamps: position and radius.
    pub lamps: Vec<([f32; 3], f32)>,
}

/// A cell in the list of a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibleCell {
    /// Which.
    pub index: CellIndex,
    /// Squared distance of its centre from the eye.
    pub distance_squared: f32,
}

/// A line on the ground that hides what is behind it, whatever its height.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wall {
    ends: [[f32; 2]; 2],
    normal: [f32; 3],
    offset: f32,
}

/// All cells of a track.
#[derive(Clone, Debug)]
pub struct Grid {
    /// Length of a cell's side, m.
    pub size: f32,
    /// x and z of the corner of the first cell.
    pub origin: [f32; 2],
    /// Number of columns (x) and rows (z).
    pub count: CellIndex,
    /// Largest draw distance of a detail object.
    pub detail_far: f32,
    cells: Vec<Cell>,
    walls: Vec<Wall>,
}

/// Walls as a view sees them.
pub struct Walls<'a> {
    walls: &'a [Wall],
    /// For each wall the planes through the eye and its two ends, and the side on which the eye is.
    planes: Vec<([[f32; 4]; 2], f32)>,
}

impl Grid {
    /// The ground: one placed shape for each cell.
    pub fn new(scene: &Arc<Scene>, ground: usize) -> Self {
        let shape = &scene.set.shapes[ground];
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        let mut size = 64.0;
        for sector in &shape.placed {
            // The second number of a sector's position is the size of its cell.
            if sector.position[1] != 0.0 {
                size = sector.position[1];
            }
            for (axis, at) in [sector.position[0], sector.position[2]].into_iter().enumerate() {
                low[axis] = low[axis].min(at);
                high[axis] = high[axis].max(at);
            }
        }
        let count = std::array::from_fn(|axis| ((high[axis] - low[axis]) / size) as usize + 1);
        let mut grid = Self {
            size,
            origin: low.map(|x| x - size * 0.5),
            count,
            detail_far: 0.0,
            cells: vec![Cell::default(); count[0] * count[1]],
            walls: shape
                .boundaries
                .iter()
                .map(|&[x, z, dx, dz, length]| {
                    let normal = normalise(cross([dx, 0.0, dz], [0.0, 1.0, 0.0]));
                    Wall {
                        ends: [[x, z], [dx * length + x, dz * length + z]],
                        normal,
                        offset: dot([x, 0.0, z], normal),
                    }
                })
                .collect(),
        };
        for sector in &shape.placed {
            let matrix = M4::from_angles(
                sector.angles[0],
                0.0,
                0.0,
                [sector.position[0], 0.0, sector.position[2]],
            );
            if let Some(cell) = grid.cell_mut(sector.position).filter(|_| sector.link == 0xffff) {
                cell.sector = Some(Object::new(scene, sector.shape, matrix));
            }
        }
        grid
    }

    /// Computes the radii of all cells and which of them a wall crosses, when all scenery is in place.
    pub fn finish(&mut self, set: &ModelSet) {
        let size = self.size;
        for row in 0..self.count[1] {
            for column in 0..self.count[0] {
                let centre = self.centre([column, row]);
                let cell = &mut self.cells[row * self.count[0] + column];
                let mut bounds = match &cell.sector {
                    Some(sector) => first_bounds(set, sector.shape),
                    None => [-size, size, 0.0, 0.0, -size, size],
                };
                for scenery in &cell.objects {
                    let matrix = &scenery.object.matrix;
                    let [x, y, z] = matrix.position();
                    let matrix = matrix.at([x - centre[0], y, z - centre[2]]);
                    let b = transform_bounds(first_bounds(set, scenery.object.shape), &matrix);
                    for axis in 0..3 {
                        bounds[axis * 2] = bounds[axis * 2].min(b[axis * 2]);
                        bounds[axis * 2 + 1] = bounds[axis * 2 + 1].max(b[axis * 2 + 1]);
                    }
                }
                let [x, y, z] = [0, 2, 4].map(|i| (bounds[i] * bounds[i]).max(bounds[i + 1] * bounds[i + 1]));
                cell.radii = [(x + y + z).sqrt(), (x + z).sqrt()];
                let r = cell.radii[1];
                cell.touches_wall = self
                    .walls
                    .iter()
                    .any(|w| crosses_square(w.ends, [centre[0], centre[2]], r));
                for scenery in &cell.details {
                    self.detail_far = self.detail_far.max(set.shapes[scenery.object.shape].last_distance());
                }
            }
        }
    }

    /// Cell of a position (0x45e3a0): the cut is toward zero, so half a cell outside still counts.
    pub fn cell_at(&self, [x, _, z]: [f32; 3]) -> Option<CellIndex> {
        let column = ((x - self.origin[0]) / self.size) as i32;
        let row = ((z - self.origin[1]) / self.size) as i32;
        let inside = |i: i32, n: usize| usize::try_from(i).ok().filter(|i| *i < n);
        Some([inside(column, self.count[0])?, inside(row, self.count[1])?])
    }

    /// A cell.
    pub fn cell(&self, [column, row]: CellIndex) -> &Cell {
        &self.cells[row * self.count[0] + column]
    }

    /// The cell of a position, to be changed.
    pub fn cell_mut(&mut self, position: [f32; 3]) -> Option<&mut Cell> {
        let [column, row] = self.cell_at(position)?;
        self.cells.get_mut(row * self.count[0] + column)
    }

    /// All scenery in cells, to be changed.
    pub fn scenery_mut(&mut self) -> impl Iterator<Item = &mut Scenery> {
        self.cells
            .iter_mut()
            .flat_map(|c| c.objects.iter_mut().chain(&mut c.details))
    }

    /// All cells with their index, by rows.
    pub fn cells(&self) -> impl Iterator<Item = (CellIndex, &Cell)> {
        let columns = self.count[0];
        self.cells
            .iter()
            .enumerate()
            .map(move |(i, cell)| ([i % columns, i / columns], cell))
    }

    fn centre(&self, [column, row]: CellIndex) -> [f32; 3] {
        let half = self.size * 0.5;
        [
            column as f32 * self.size + self.origin[0] + half,
            0.0,
            row as f32 * self.size + self.origin[1] + half,
        ]
    }

    /// The cells that a view shows, row by row (0x465d10): in a circle of 12 cells (reflection 4), touching the
    /// picture, not behind a wall.
    pub fn visible(&self, view: &View) -> Vec<VisibleCell> {
        let ring: i32 = match view.kind {
            ViewKind::Main => 12,
            ViewKind::Reflection => 4,
        };
        // (q + 0.5)^2 to the nearest whole number, in the chopping mode of the game: 156 and 20.
        let limit = ((ring as f32 + 0.5) * (ring as f32 + 0.5)) as i32;
        let here = [
            ((view.centre[0] - self.origin[0]) / self.size) as i32,
            ((view.centre[2] - self.origin[1]) / self.size) as i32,
        ];
        let range = |axis: usize| {
            let last = self.count[axis] as i32 - 1;
            (here[axis] - ring).clamp(0, last)..=(here[axis] + ring).clamp(0, last)
        };
        let walls = self.walls(view);
        let mut out = Vec::new();
        for row in range(1) {
            for column in range(0) {
                let (dx, dz) = (column - here[0], row - here[1]);
                let index = [column as usize, row as usize];
                let cell = self.cell(index);
                let empty = cell.sector.is_none() && cell.objects.is_empty() && cell.lamps.is_empty();
                if dx * dx + dz * dz > limit || empty {
                    continue;
                }
                let centre = self.centre(index);
                let from_eye = view.to_view(centre);
                if view.sees(from_eye, cell.radii[0]) && !walls.hide(centre, cell.radii[1]) {
                    out.push(VisibleCell {
                        index,
                        distance_squared: dot(from_eye, from_eye),
                    });
                }
            }
        }
        out
    }

    /// Prepares the walls for a view (0x466a80).
    pub fn walls(&self, view: &View) -> Walls<'_> {
        let eye = view.eye();
        let planes = self
            .walls
            .iter()
            .map(|wall| {
                let plane = |end: [f32; 2]| {
                    let to_end = [end[0] - eye[0], 0.0, end[1] - eye[2]];
                    let [x, y, z] = normalise(cross(to_end, [0.0, 1.0, 0.0]));
                    [x, y, z, dot(eye, [x, y, z])]
                };
                (wall.ends.map(plane), dot(eye, wall.normal) - wall.offset)
            })
            .collect();
        Walls {
            walls: &self.walls,
            planes,
        }
    }
}

impl Walls<'_> {
    /// Whether a sphere is wholly behind a wall (0x466ce0).
    pub fn hide(&self, centre: [f32; 3], radius: f32) -> bool {
        self.walls.iter().zip(&self.planes).any(|(wall, (ends, side))| {
            let behind = dot(centre, wall.normal) - wall.offset;
            if radius > behind.abs() || side * behind >= 0.0 {
                return false;
            }
            let [first, second] = ends.map(|[x, y, z, d]| dot(centre, [x, y, z]) - d);
            if radius > first.abs() || radius > second.abs() {
                return false;
            }
            if *side >= 0.0 {
                first >= 0.0 && second <= 0.0
            } else {
                first <= 0.0 && second >= 0.0
            }
        })
    }
}

/// Box of the first mesh of a shape: its own, or that of its first child (0x43f240).
fn first_bounds(set: &ModelSet, shape: usize) -> [f32; 6] {
    use crate::pipeline::model::Children;
    let shape = &set.shapes[shape];
    let mesh = match (&shape.children, shape.mesh) {
        (_, mesh) if mesh != 0 => mesh,
        (Children::Nodes(nodes), _) => nodes.first().map_or(0, |n| n.mesh),
        (Children::Meshes(meshes), _) => match meshes.first() {
            Some(0) | None => meshes.last().copied().unwrap_or(0),
            Some(mesh) => *mesh,
        },
    };
    if mesh == 0 { [0.0; 6] } else { set.meshes[mesh].bounds }
}

/// Whether a line touches the square with this half side (0x460d7a..0x46111f).
fn crosses_square(ends: [[f32; 2]; 2], centre: [f32; 2], half: f32) -> bool {
    let (mut from, mut to) = (0.0f32, 1.0f32);
    for axis in 0..2 {
        let (a, d) = (ends[0][axis] - centre[axis], ends[1][axis] - ends[0][axis]);
        if d == 0.0 {
            if a.abs() > half {
                return false;
            }
            continue;
        }
        let (t0, t1) = ((-half - a) / d, (half - a) / d);
        from = from.max(t0.min(t1));
        to = to.min(t0.max(t1));
    }
    from <= to
}
