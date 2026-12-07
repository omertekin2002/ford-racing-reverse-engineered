//! What the vehicle simulation asks of a track (the queries `VehiclePhysics` makes of `TrackSpatial` in
//! `engine/src/physics/trackSpatial.ts`), and [`PlaneTrack`], a flat or sloped test plane with an optional wall that
//! answers them until the track mesh is ported.

use crate::jsmath::hypot;

/// The surface record fields a wheel reads (`SurfaceRecord`'s `FRICTION`, `DRAG` and `VALID_RACING_SURFACE`), each
/// `None` when the record leaves it unset.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundSurface {
    pub friction: Option<f64>,
    pub drag: Option<f64>,
    pub valid_racing_surface: Option<bool>,
}

/// One ground query's result (`GroundHit`). `surface_name` is an id the track gives its surface names (0 for none,
/// TypeScript's `""`); `surface` is the surface's record, `None` for TypeScript's `undefined`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundHit {
    pub hit: bool,
    pub height: f64,
    pub normal: [f64; 3],
    pub surface_name: u32,
    pub surface: Option<GroundSurface>,
}

impl GroundHit {
    /// TypeScript's miss: no hit at height `y`, normal straight up.
    pub fn miss(y: f64) -> Self {
        GroundHit {
            hit: false,
            height: y,
            normal: [0.0, 1.0, 0.0],
            surface_name: 0,
            surface: None,
        }
    }
}

/// A collision sphere in world space (`WorldSphere`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSphere {
    pub center: [f64; 3],
    pub radius: f64,
}

/// A sphere touching a barrier (`BarrierContact`): `normal` points into the permitted side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarrierContact {
    pub sphere_index: usize,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub penetration: f64,
}

/// The track queries the vehicle simulation makes.
pub trait Track {
    /// `queryGroundBelowInto(x, top, z)`: the ground a ray cast straight down from height `top` meets first.
    fn ground_below(&self, x: f64, top: f64, z: f64) -> GroundHit;
    /// `queryGroundInto(x, y, z)`: the ground nearest height `y` at (x, z).
    fn ground(&self, x: f64, y: f64, z: f64) -> GroundHit;
    /// `queryBarrierContacts(spheres)`, appended to `out`, which the caller has cleared.
    fn barrier_contacts(&self, spheres: &[WorldSphere], out: &mut Vec<BarrierContact>);
    /// The `point` and `forward` of `queryProgress(x, z)`, where `resetToTrack` puts a car back.
    fn reset_point(&self, x: f64, z: f64) -> ([f64; 3], [f64; 3]);
    /// The name a `surface_name` id stands for.
    fn surface_name(&self, id: u32) -> &str {
        let _ = id;
        ""
    }
}

/// An endless plane `y = height + slope_x * x + slope_z * z` of one surface, and optionally a wall at `x = wall_x`
/// facing −x. The TypeScript oracle `engine/scripts/rust-oracle-drive.ts` builds the same track as a `TrackSpatial`
/// stub with the same arithmetic.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneTrack {
    pub height: f64,
    pub slope_x: f64,
    pub slope_z: f64,
    /// The plane's unit normal, `(-slope_x, 1, -slope_z) / Math.hypot(-slope_x, 1, -slope_z)`.
    pub normal: [f64; 3],
    pub surface_name: String,
    pub surface: Option<GroundSurface>,
    pub wall_x: Option<f64>,
}

impl PlaneTrack {
    pub fn new(
        height: f64,
        slope_x: f64,
        slope_z: f64,
        surface_name: impl Into<String>,
        surface: Option<GroundSurface>,
        wall_x: Option<f64>,
    ) -> Self {
        let length = hypot([-slope_x, 1.0, -slope_z]);
        PlaneTrack {
            height,
            slope_x,
            slope_z,
            normal: [-slope_x / length, 1.0 / length, -slope_z / length],
            surface_name: surface_name.into(),
            surface,
            wall_x,
        }
    }

    /// The plane's height at (x, z).
    pub fn height_at(&self, x: f64, z: f64) -> f64 {
        self.height + self.slope_x * x + self.slope_z * z
    }

    fn hit(&self, x: f64, z: f64) -> GroundHit {
        GroundHit {
            hit: true,
            height: self.height_at(x, z),
            normal: self.normal,
            surface_name: u32::from(!self.surface_name.is_empty()),
            surface: self.surface,
        }
    }
}

impl Track for PlaneTrack {
    fn ground_below(&self, x: f64, _top: f64, z: f64) -> GroundHit {
        self.hit(x, z)
    }

    fn ground(&self, x: f64, _y: f64, z: f64) -> GroundHit {
        self.hit(x, z)
    }

    fn barrier_contacts(&self, spheres: &[WorldSphere], out: &mut Vec<BarrierContact>) {
        let Some(wall) = self.wall_x else { return };
        for (sphere_index, sphere) in spheres.iter().enumerate() {
            let penetration = sphere.center[0] + sphere.radius - wall;
            if penetration > 0.0 {
                out.push(BarrierContact {
                    sphere_index,
                    point: [wall, sphere.center[1], sphere.center[2]],
                    normal: [-1.0, 0.0, 0.0],
                    penetration,
                });
            }
        }
    }

    fn reset_point(&self, x: f64, z: f64) -> ([f64; 3], [f64; 3]) {
        ([x, self.height_at(x, z), z], [0.0, 0.0, 1.0])
    }

    fn surface_name(&self, id: u32) -> &str {
        if id == 1 { &self.surface_name } else { "" }
    }
}
