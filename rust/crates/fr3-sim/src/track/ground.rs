//! Walls and ground mesh of a track (`collision.md` 3.4, 3.5). Owner: sim-collision.

use fr3_base::Vec3;
use fr3_formats::scene;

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

/// Walls, ground and surfaces of a track, built from its files.
#[derive(Clone, Debug, Default)]
pub struct Geometry {}

impl Geometry {
    /// Builds grid, walls and quadtrees (0x45e800, 0x463300). `surface_types` are the names of SURFACE.DAT by id and
    /// `default` the surface of textures that match none (0x501870).
    pub fn new(track: &scene::SceneDatabase, surface_types: &[String], default: u8) -> Result<Self, String> {
        let _ = (track, surface_types, default);
        todo!("sim-collision: 0x45e800")
    }

    /// 0x4676b0: the ground under (x, z). `last` is the triangle, height and normal of the caller's last query.
    pub fn query(&self, x: f32, z: f32, last: &Ground) -> Ground {
        let _ = (x, z, last);
        todo!("sim-collision: 0x4676b0")
    }

    /// 0x45e560: the walls of the cell that holds (x, z), in file order.
    pub fn walls(&self, x: f32, z: f32) -> &[Wall] {
        let _ = (x, z);
        todo!("sim-collision: 0x45e560")
    }

    /// 0x465300: METAL 2, WOOD 3, HEDGE 4, STONE 5, else 1.
    pub fn wall_material(&self, wall: &Wall) -> u8 {
        let _ = wall;
        todo!("sim-collision: 0x465300")
    }

    /// 0x466ed0: texture index and surface id of a triangle, `None` without a material.
    pub fn surface(&self, triangle: TriangleRef) -> Option<(u32, u8)> {
        let _ = triangle;
        todo!("sim-collision: 0x466ed0")
    }

    /// Vertex colour of the ground at a point of a triangle, ARGB, for the dirt (`effects.md` 4).
    pub fn colour(&self, triangle: TriangleRef, x: f32, z: f32) -> u32 {
        let _ = (triangle, x, z);
        todo!("sim-collision")
    }
}
