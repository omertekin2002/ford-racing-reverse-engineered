//! A view of the race: camera, projection, clipping, visibility tests, fog (0x515f00, 0x5167a0, 0x4359b0, 0x43f300).

use fr3_api::draw;
use fr3_base::{Real, r};

use super::gpu::{Constants, Frame, Target};
use super::math::{M4, dot, sub};
use fr3_base::num::sin_cos;

/// Fog of a track (`render-world.md` 4.6).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fog {
    /// ARGB; alpha is the largest amount.
    pub colour: u32,
    /// Distance at which it begins, m.
    pub start: f32,
    /// Distance at which it is at its largest amount, m.
    pub end: f32,
}

impl Fog {
    /// Constant register 2: slope, offset, 0, floor (0x459e6d).
    pub fn constants(&self) -> [f32; 4] {
        let amount = r(f32::from((self.colour >> 24) as u8)) * (1.0f32 / 255.0);
        let stored = amount.s();
        let per_metre = Real::ONE / (r(self.end) - self.start);
        [
            (-amount * per_metre).s(),
            (r(self.start) * stored * per_metre + 1.0).s(),
            0.0,
            (Real::ONE - stored).s(),
        ]
    }

    /// Red, green, blue 0..1.
    pub fn rgb(&self) -> [f32; 3] {
        let [b, g, r, _] = self.colour.to_le_bytes();
        [r, g, b].map(|c| f32::from(c) / 255.0)
    }
}

/// What a view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    /// A player's picture.
    Main,
    /// The 256x256 picture that car paint and glass reflect.
    Reflection,
}

/// A view that is ready to draw.
#[derive(Clone, Debug)]
pub struct View {
    /// Main or reflection.
    pub kind: ViewKind,
    /// Player 0 or 1.
    pub player: usize,
    /// Where it is drawn.
    pub target: Target,
    /// Left, top, width, height in pixels of the target.
    pub rect: [u32; 4],
    /// Left, top, right, bottom as the original reckons with them (0x73a470): the far ends are a thousandth of a pixel nearer.
    pub area: [f32; 4],
    /// Eye and axes.
    pub camera: M4,
    /// Those of the picture for reflections: the game's own camera, also while the free one films.
    pub mirrored: M4,
    /// Middle of the cells that are shown: the car that the camera follows, not the camera (+0x298, 0x4d6040).
    pub centre: [f32; 3],
    /// Cells are shown up to this many cells away (+0x23c, table 0x8f6e70).
    pub ring: i32,
    /// Horizontal and vertical angle, radians.
    pub angles: [f32; 2],
    /// Near and far plane, m.
    pub range: [f32; 2],
    /// Factor k on distances for draw distances and detail levels (+0x20). Ground and scenery of a main view have a rule
    /// of their own for it; [`View::after_scenery`] changes over to that of all other passes.
    pub distance_factor: f32,
    /// Factor k of the other passes.
    other_factor: f32,
    /// Fog of the track.
    pub fog: Fog,
    /// LOD bias of stage 0 for model surfaces (0x51ac50): it is set with the first ground of the program and never changed.
    pub lod_bias: f32,
    /// Fog is on: off for translucent surfaces and everything after them (fog mode 2).
    pub fog_on: bool,
    /// View to clip space (0x42a560).
    projection: M4,
    borders: Borders,
}

/// Radians of a degree (0x55c81c).
const RADIANS: f32 = 0.017_453_292;
/// Twice 35 degrees: the horizontal angle of the race camera (0x54a790), and its half (0x54a798).
const RACE_ANGLE: f64 = 1.221_730_476_396_111;
const HALF_RACE_ANGLE: f64 = 0.610_865_238_198_055_6;
/// 0x57e2a4: near plane times tan(hfov / 2).
const NEAR_ANGLE: f64 = 0.474_991_355_930_288_1;

/// Near plane for the tangent of half the horizontal angle at 4:3 (0x51680d).
fn near(half: f32) -> f32 {
    (Real::new(NEAR_ANGLE).tan() / half).s()
}

/// The plugin's horizontal and vertical angle of a view (P:bea0). Its numbers are ordinary single precision ones, but for sine and cosine, and they are rounded to the
/// nearest. The free camera brings its own horizontal angle, in degrees.
fn plugin_angles(free: Option<f32>, vertical: f32, [width, height]: [f32; 2]) -> [f32; 2] {
    let tan = |half: f32| f64::from(half).tan() as f32;
    let twice_atan = |x: f32| 2.0 * f64::from(x).atan() as f32;
    match free {
        None => {
            let half = tan(vertical * 0.5);
            [twice_atan(half * width / height), twice_atan(half)]
        }
        Some(degrees) => {
            let half = tan(degrees * 0.5 * RADIANS);
            [degrees * RADIANS, twice_atan(half * height / width)]
        }
    }
}

/// 0x42a560: view to clip space, for the near and far plane and the horizontal and vertical angle.
pub fn projection([near, far]: [f32; 2], angles: [f32; 2]) -> M4 {
    let [across, down] = angles.map(|angle| (Real::ONE / (r(angle) * 0.5).tan()).s());
    let depth = (r(far) / (r(far) - near)).s();
    M4([
        [across, 0.0, 0.0, 0.0],
        [0.0, down, 0.0, 0.0],
        [0.0, 0.0, depth, 1.0],
        [0.0, 0.0, (-r(depth) * near).s(), 0.0],
    ])
}

/// How much smaller things look than through the race camera's horizontal angle (0x435a4c).
fn angle_factor(horizontal: f32) -> f32 {
    ((r(horizontal) * 0.5).tan().s() / Real::new(HALF_RACE_ANGLE).tan()).s()
}

/// 0x4359b0, method 4: how much smaller the view is than the window, the mean of width and height.
fn size_factor(window: [u32; 2], rect: [u32; 4]) -> f32 {
    let part = |i: usize| r(window[i] as f32) / rect[2 + i] as f32;
    ((part(1) + part(0).s()) * 0.5).s().clamp(0.1, 2.0)
}

/// 0x57e21c
const SHORT: f32 = -0.001;

/// 0x515f00, 0x441570: left, top, width, height of the pixels of an area; every number is cut, not rounded.
fn pixels([left, top, right, bottom]: [f32; 4]) -> [u32; 4] {
    let size = |from: f32, to: f32| (f64::from(to) - 0.001 - f64::from(from) + 0.99).max(1.0) as u32;
    [left as u32, top as u32, size(left, right), size(top, bottom)]
}

/// What decides whether something lies in the picture.
#[derive(Clone, Copy, Debug)]
pub struct Borders {
    /// Cosine and sine of the side planes, then of top and bottom.
    pub planes: [f32; 4],
    /// Near plane, m.
    pub near: f32,
    /// World to view, rotation only: columns are the camera's axes (0x753640).
    pub rotation: M4,
}

impl Borders {
    const NONE: Self = Self {
        planes: [0.0; 4],
        near: 0.0,
        rotation: M4::IDENTITY,
    };

    /// 0x43f300: the planes are those of a view two pixels larger. `area` is left, top, right, bottom in pixels; 0x515f00 takes a thousandth off its far ends.
    pub fn new([left, top, right, bottom]: [f32; 4], [horizontal, vertical]: [f32; 2], near: f32, camera: &M4) -> Self {
        let wide = |from: f32, to: f32, angle: f32| {
            let size = r((r(to) + SHORT).s()) - from;
            r(angle) / size * 2.0 + angle
        };
        let (side_sin, side_cos) = sin_cos((wide(left, right, horizontal) * 0.5).s());
        // unlike the other one this sum was stored
        let (top_sin, top_cos) = sin_cos((r(wide(top, bottom, vertical).s()) * 0.5).s());
        let axes = &camera.0;
        Self {
            planes: [side_cos, side_sin, top_cos, top_sin],
            near,
            rotation: M4([
                [axes[0][0], axes[1][0], axes[2][0], 0.0],
                [axes[0][1], axes[1][1], axes[2][1], 0.0],
                [axes[0][2], axes[1][2], axes[2][2], 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]),
        }
    }

    /// Whether a sphere in view space touches the picture (0x43f470; 0x43f4e0, which the cells use, comes to the same).
    pub fn sees(&self, [x, y, z]: [f32; 3], radius: f32) -> bool {
        let [side_cos, side_sin, top_cos, top_sin] = self.planes;
        -radius <= z
            && r(x.abs()) * side_cos - r(z) * side_sin <= radius
            && r(y.abs()) * top_cos - r(z) * top_sin <= radius
    }

    /// Whether a mesh with this box and radius can be seen (0x43eed0). `centre` is its place in the axes of the camera; that of the matrix does not matter.
    pub fn sees_box(&self, matrix: &M4, centre: [f32; 3], bounds: [f32; 6], radius: f32) -> bool {
        let ([side_cos, side_sin, top_cos, top_sin], near) = (self.planes, self.near);
        let crosses = |across: f32, cos: f32, sin: f32| {
            let (across, inside) = ((r(across) * cos).s(), (r(-centre[2]) * sin + radius).s());
            across < inside || -across < inside
        };
        let (side, top) = (
            crosses(centre[0], side_cos, side_sin),
            crosses(centre[1], top_cos, top_sin),
        );
        if r(near) + radius <= centre[2] && !side && !top {
            return true;
        }
        let to_view = matrix.at([0.0; 3]).then(&self.rotation).at(centre);
        let mut outside = 0x3fu32;
        for corner in 0..8 {
            let [x, y, z] = to_view.transform([
                bounds[corner >> 2],
                bounds[2 + (corner >> 1 & 1)],
                bounds[4 + (corner & 1)],
            ]);
            let (side, across) = (r(z) * side_sin, r(x) * side_cos);
            let (top, up) = (r(z) * top_sin, r(y) * top_cos);
            let mut code = u32::from(side + across < 0.0);
            code |= u32::from(side - across < 0.0) << 2;
            code |= u32::from(top - up < 0.0) << 1;
            code |= u32::from(top + up < 0.0) << 3;
            code |= u32::from(z < near) << 5;
            outside &= code;
            if outside == 0 {
                return true;
            }
        }
        false
    }
}

impl View {
    /// The main view of a player in a window (0x5167a0 with the plugin's rule for the window's shape). While the free
    /// camera films in any view, all views see farther (`addons-plugin.md` 11).
    pub fn main(view: &draw::View, size: [u32; 2], fog: Fog, free_camera: bool) -> Self {
        let [left, top, right, bottom] = [
            view.rect[0] * size[0] as f32,
            view.rect[1] * size[1] as f32,
            view.rect[2] * size[0] as f32,
            view.rect[3] * size[1] as f32,
        ];
        let rect = pixels([left, top, right, bottom]);
        // 0x4d6169, 0x5167cd
        let angle = (r(view.fov) * RADIANS).s();
        let half = (r(angle) * 0.5).tan().s();
        // 4 to 3, 4 to 1.5 in one half of the window (0x516d80)
        let shape = if view.rect[3] - view.rect[1] > 0.5 { 0.75 } else { 0.375 };
        let vertical = ((r(half) * shape).atan() * 2.0).s();
        let angles = plugin_angles(view.free, vertical, [right - left, bottom - top]);
        let mut v = Self {
            kind: ViewKind::Main,
            player: usize::from(view.player),
            target: Target::MAIN,
            rect,
            area: [0.0; 4],
            camera: M4::from(&view.camera),
            mirrored: M4::from(view.mirrored.as_ref().unwrap_or(&view.camera)),
            centre: M4::from(&view.camera).position(),
            ring: if free_camera { 48 } else { 12 },
            angles,
            range: [near(half), if free_camera { 30_000.0 } else { 4000.0 }],
            distance_factor: 1.0,
            other_factor: 1.0,
            fog,
            lod_bias: -1.0,
            fog_on: fog.colour >> 24 != 0,
            projection: M4::IDENTITY,
            borders: Borders::NONE,
        };
        // 0x4359b0, methods 3 and 4: an angle wider than that of the race camera brings nothing nearer for ground and
        // scenery.
        let factor = angle_factor(v.angles[0]);
        v.distance_factor = if f64::from(v.angles[0]) > RACE_ANGLE {
            1.0
        } else {
            factor
        };
        v.other_factor = (r(factor) * size_factor(size, rect)).s();
        v.finish([left, top, right, bottom]);
        v
    }

    /// The view of a model in a menu page (0x4a6830): an area of the window (left, top, right, bottom in pixels), and the
    /// horizontal angle that it had with a shape of 4:3. No fog. `lod_bias` is 0 until there was a race.
    pub fn menu(area: [f32; 4], camera: M4, horizontal: f32, lod_bias: f32, size: [u32; 2]) -> Self {
        let half = (r(horizontal) * 0.5).tan().s();
        let vertical = ((r(half) * 0.75).atan() * 2.0).s();
        let angles = plugin_angles(None, vertical, [area[2] - area[0], area[3] - area[1]]);
        let rect = pixels(area);
        let factor = (r(angle_factor(angles[0])) * size_factor(size, rect)).s();
        let mut v = Self {
            kind: ViewKind::Main,
            player: 0,
            target: Target::MAIN,
            rect,
            area: [0.0; 4],
            camera,
            mirrored: camera,
            centre: camera.position(),
            ring: 12,
            angles,
            range: [near(half), 4000.0],
            distance_factor: factor,
            other_factor: factor,
            fog: Fog::default(),
            lod_bias,
            fog_on: false,
            projection: M4::IDENTITY,
            borders: Borders::NONE,
        };
        v.finish(area);
        v
    }

    /// The reflection picture of one of `players` players, seen from the place of the game's camera (`render-world.md` 1).
    pub fn reflection(main: &Self, players: usize, target: Target, window: [u32; 2]) -> Self {
        let rect = [0, 0, 256, 256];
        let factor = (r(angle_factor(1.745_329_3)) * size_factor(window, rect)).s();
        let mut v = Self {
            kind: ViewKind::Reflection,
            target,
            rect,
            ring: if players > 1 { 3 } else { 4 } * if main.ring > 12 { 4 } else { 1 },
            angles: [1.745_329_3, 1.308_996_9],
            range: [0.25, main.range[1]],
            distance_factor: factor,
            other_factor: factor,
            camera: main.mirrored,
            ..main.clone()
        };
        v.finish([0.0, 0.0, 256.0, 256.0]);
        v
    }

    fn finish(&mut self, area: [f32; 4]) {
        self.projection = projection(self.range, self.angles);
        let [left, top, right, bottom] = area;
        self.area = [left, top, (r(right) + SHORT).s(), (r(bottom) + SHORT).s()];
        // The original asks for one pixel more in width and height (0x515f00). That is more than the target has, and the
        // pictures show that it gets the size of the view.
        self.borders = Borders::new(area, self.angles, self.range[0], &self.camera);
    }

    /// To be called when ground and scenery are queued: props, cars and faded surfaces use the general factor.
    pub fn after_scenery(&mut self) {
        self.distance_factor = self.other_factor;
    }

    /// Makes the target and the rectangle of the view current.
    pub fn begin(&self, frame: &mut Frame<'_>) {
        frame.target(self.target);
        frame.viewport(self.rect);
    }

    /// Eye position.
    pub fn eye(&self) -> [f32; 3] {
        self.camera.position()
    }

    /// A world position in the axes of the camera (0x43ed20).
    pub fn to_view(&self, p: [f32; 3]) -> [f32; 3] {
        let p = sub(p, self.eye());
        std::array::from_fn(|i| dot(p, [0, 1, 2].map(|c| self.camera.0[i][c])))
    }

    /// Projection of a point in view space: pixels in the Direct3D 9 sense, the depth 0..1, and 1 / z (0x446200).
    pub fn project(&self, [x, y, z]: [f32; 3]) -> [f32; 4] {
        let [left, top, right, bottom] = self.area;
        let half_w = ((r(right) - left) * 0.5).s();
        let half_h = ((r(bottom) - top) * 0.5).s();
        let clip = [
            (r(x) * self.projection.0[0][0]).s(),
            (r(y) * self.projection.0[1][1]).s(),
        ];
        let rhw = (Real::ONE / z).s();
        let across = (r(clip[0]) * (r(rhw) * half_w).s()).s();
        let down = (r(clip[1]) * (r(-half_h) * rhw).s()).s();
        [
            (r(half_w) + left + across).s(),
            (r(half_h) + top + down).s(),
            (r(self.clip_depth(z)) * rhw).s(),
            rhw,
        ]
    }

    /// z in clip space at a distance along the view axis.
    fn clip_depth(&self, z: f32) -> f32 {
        let p = (r(z) * self.projection.0[2][2]).s();
        (r(p) + self.projection.0[3][2]).s()
    }

    /// Depth of a point that lies `nearer` than the distance `z` along the view axis (0x446387).
    pub fn depth_before(&self, z: f32, nearer: f32) -> f32 {
        let z = (r(z) - nearer).s();
        (r(self.clip_depth(z)) / z).s()
    }

    /// Size in pixels of what is a metre high at a distance of 1 m (+0x04 of the view, 0x4359ee).
    pub fn focal(&self) -> f32 {
        (r(self.rect[3] as f32) / ((r(self.angles[1]) * 0.5).tan() * 2.0)).s()
    }

    /// Value of the depth buffer at a distance along the view axis.
    pub fn depth(&self, z: f32) -> f32 {
        self.projection.0[2][2] + self.projection.0[3][2] / z
    }

    /// The planes of the picture's borders (0x7535b0): cosine and sine for the sides, then for top and bottom.
    pub fn planes(&self) -> [f32; 4] {
        self.borders.planes
    }

    /// Whether a sphere in view space touches the picture.
    pub fn sees(&self, centre: [f32; 3], radius: f32) -> bool {
        self.borders.sees(centre, radius)
    }

    /// Whether a mesh with this box and radius can be seen. `centre` is its place in the axes of the camera; that of the matrix does not matter.
    pub fn sees_box(&self, matrix: &M4, centre: [f32; 3], bounds: [f32; 6], radius: f32) -> bool {
        self.borders.sees_box(matrix, centre, bounds, radius)
    }

    /// SetTransform: registers 3..6 the projection, 7..10 world times view, for a world that is moved by `offset`. Direct3D multiplies them, not the game: so not in the
    /// game's way of rounding.
    pub fn transforms(&self, offset: [f32; 3]) -> Constants {
        let mut c = self.constants(&M4::IDENTITY);
        c.set(3, &self.projection.transpose());
        let mut world = self.borders.rotation;
        world.0[3] = std::array::from_fn(|column| {
            let sum: f64 = (0..3)
                .map(|row| f64::from(offset[row]) * f64::from(world.0[row][column]))
                .sum();
            if column == 3 { 1.0 } else { sum as f32 }
        });
        c.set(7, &world.transpose());
        c
    }

    /// Constant registers of a mesh whose matrix is relative to the eye: 2 fog, 3..6 to clip space, 7..10 to view space, 22 half a pixel
    /// (0x45aef0 and its sisters).
    pub fn constants(&self, matrix: &M4) -> Constants {
        let mut c = Constants::default();
        let view = M4(matrix.then(&self.borders.rotation).transpose());
        c.set(7, &view.0);
        c.set(3, &M4(self.projection.transpose()).then(&view).0);
        // Direct3D 9 puts x = -1 at the pixel position `left`, which is the centre of the first pixel.
        let [_, _, w, h] = self.rect.map(|x| x as f32);
        c.0[22] = [1.0 / w, -1.0 / h, 0.0, 0.0];
        c.0[2] = self.fog.constants();
        if self.fog_on {
            c.fog(self.fog.rgb());
        }
        c
    }
}
