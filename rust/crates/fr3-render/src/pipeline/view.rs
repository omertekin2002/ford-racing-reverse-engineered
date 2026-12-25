//! A view of the race: camera, projection, clipping, visibility tests, fog (0x515f00, 0x5167a0, 0x4359b0, 0x43f300).

use fr3_api::draw;

use super::gpu::{Constants, Frame, Target};
use super::math::{M4, sub};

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
    /// Constant register 2: slope, offset, 0, floor.
    pub fn constants(&self) -> [f32; 4] {
        let amount = f32::from((self.colour >> 24) as u8) * (1.0 / 255.0);
        let per_metre = 1.0 / (self.end - self.start);
        [
            -amount * per_metre,
            self.start * amount * per_metre + 1.0,
            0.0,
            1.0 - amount,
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
    /// Eye and axes.
    pub camera: M4,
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
    /// World to view, rotation only: columns are the camera's axes.
    rotation: M4,
    /// View to clip space, and that to the clip space of the whole target.
    projection: M4,
    pixels: M4,
    /// cos, sin of the side planes, then of the top planes.
    planes: [f32; 4],
}

/// tan(35 degrees): half the horizontal angle of the race camera.
const RACE_ANGLE: f32 = 1.221_730_5;
/// 0x57e2a4: near plane times tan(hfov / 2).
const NEAR_ANGLE: f64 = 0.474_991_355_930_288_1;

/// How much smaller things look than through the race camera's horizontal angle.
fn angle_factor(horizontal: f64) -> f32 {
    ((horizontal * 0.5).tan() / f64::from(35.0f32).to_radians().tan()) as f32
}

/// 0x4359b0, method 4: how much smaller the view is than the window, the mean of width and height.
fn size_factor(window: [u32; 2], rect: [u32; 4]) -> f32 {
    ((window[0] as f32 / rect[2] as f32 + window[1] as f32 / rect[3] as f32) * 0.5).clamp(0.1, 2.0)
}

/// 0x515f00, 0x441570: left, top, width, height of the pixels of an area; every number is cut, not rounded.
fn pixels([left, top, right, bottom]: [f32; 4]) -> [u32; 4] {
    let size = |from: f32, to: f32| (f64::from(to) - 0.001 - f64::from(from) + 0.99).max(1.0) as u32;
    [left as u32, top as u32, size(left, right), size(top, bottom)]
}

impl View {
    /// The main view of a player in a window (0x5167a0 with the plugin's rule for the window's shape). While the free
    /// camera films in any view, all views see farther (`addons-plugin.md` 11).
    pub fn main(view: &draw::View, players: usize, size: [u32; 2], fog: Fog, free_camera: bool) -> Self {
        let [left, top, right, bottom] = [
            view.rect[0] * size[0] as f32,
            view.rect[1] * size[1] as f32,
            view.rect[2] * size[0] as f32,
            view.rect[3] * size[1] as f32,
        ];
        let rect = pixels([left, top, right, bottom]);
        let half = (f64::from(view.fov).to_radians() * 0.5).tan();
        let vertical = (half * if players > 1 { 0.375 } else { 0.75 }).atan() * 2.0;
        let horizontal = ((vertical * 0.5).tan() * f64::from(rect[2]) / f64::from(rect[3])).atan() * 2.0;
        let mut v = Self {
            kind: ViewKind::Main,
            player: usize::from(view.player),
            target: Target::MAIN,
            rect,
            camera: M4::from(&view.camera),
            centre: M4::from(&view.camera).position(),
            ring: if free_camera { 48 } else { 12 },
            angles: [horizontal as f32, vertical as f32],
            range: [
                (NEAR_ANGLE.tan() / half) as f32,
                if free_camera { 30_000.0 } else { 4000.0 },
            ],
            distance_factor: 1.0,
            other_factor: 1.0,
            fog,
            lod_bias: -1.0,
            fog_on: fog.colour >> 24 != 0,
            rotation: M4::IDENTITY,
            projection: M4::IDENTITY,
            pixels: M4::IDENTITY,
            planes: [0.0; 4],
        };
        // The plugin changes the angles after the near plane was made.
        if let Some(degrees) = view.free {
            let half = (f64::from(degrees).to_radians() * 0.5).tan();
            let vertical = (half * f64::from(rect[3]) / f64::from(rect[2])).atan() * 2.0;
            v.angles = [degrees.to_radians(), vertical as f32];
        }
        // 0x4359b0, methods 3 and 4: an angle wider than that of the race camera brings nothing nearer for ground and
        // scenery.
        let factor = angle_factor(f64::from(v.angles[0]));
        v.distance_factor = if v.angles[0] > RACE_ANGLE { 1.0 } else { factor };
        v.other_factor = factor * size_factor(size, rect);
        v.finish(size);
        v
    }

    /// The view of a model in a menu page (0x4a6830): an area of the window (left, top, right, bottom in pixels), and the
    /// horizontal angle that it had with a shape of 4:3. No fog. `lod_bias` is 0 until there was a race.
    pub fn menu(area: [f32; 4], camera: M4, horizontal: f32, lod_bias: f32, size: [u32; 2]) -> Self {
        let half = (f64::from(horizontal) * 0.5).tan();
        let vertical = (half * 0.75).atan() * 2.0;
        let [width, height] = [area[2] - area[0], area[3] - area[1]].map(f64::from);
        let horizontal = ((vertical * 0.5).tan() * width / height).atan() * 2.0;
        let rect = pixels(area);
        let factor = angle_factor(horizontal) * size_factor(size, rect);
        let mut v = Self {
            kind: ViewKind::Main,
            player: 0,
            target: Target::MAIN,
            rect,
            camera,
            centre: camera.position(),
            ring: 12,
            angles: [horizontal as f32, vertical as f32],
            range: [(NEAR_ANGLE.tan() / half) as f32, 4000.0],
            distance_factor: factor,
            other_factor: factor,
            fog: Fog::default(),
            lod_bias,
            fog_on: false,
            rotation: M4::IDENTITY,
            projection: M4::IDENTITY,
            pixels: M4::IDENTITY,
            planes: [0.0; 4],
        };
        v.finish(size);
        v
    }

    /// The reflection picture of one of `players` players, seen from the same place (`render-world.md` 1).
    pub fn reflection(main: &Self, players: usize, target: Target, window: [u32; 2]) -> Self {
        let rect = [0, 0, 256, 256];
        let factor = angle_factor(f64::from(1.745_329_3f32)) * size_factor(window, rect);
        let mut v = Self {
            kind: ViewKind::Reflection,
            target,
            rect,
            ring: if players > 1 { 3 } else { 4 } * if main.ring > 12 { 4 } else { 1 },
            angles: [1.745_329_3, 1.308_996_9],
            range: [0.25, main.range[1]],
            distance_factor: factor,
            other_factor: factor,
            ..main.clone()
        };
        v.finish([256, 256]);
        v
    }

    fn finish(&mut self, target: [u32; 2]) {
        let axes = &self.camera.0;
        self.rotation = M4([
            [axes[0][0], axes[1][0], axes[2][0], 0.0],
            [axes[0][1], axes[1][1], axes[2][1], 0.0],
            [axes[0][2], axes[1][2], axes[2][2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]);
        let [horizontal, vertical] = self.angles.map(|a| f64::from(a) * 0.5);
        let [near, far] = self.range.map(f64::from);
        let depth = far / (far - near);
        self.projection = M4([
            [(1.0 / horizontal.tan()) as f32, 0.0, 0.0, 0.0],
            [0.0, (1.0 / vertical.tan()) as f32, 0.0, 0.0],
            [0.0, 0.0, depth as f32, 1.0],
            [0.0, 0.0, (-near * depth) as f32, 0.0],
        ]);
        // Direct3D 9 puts x = -1 at pixel position left, which is the centre of the first pixel.
        let [w, h] = target.map(f64::from);
        let [x, y] = [f64::from(self.rect[0]) + 0.5, f64::from(self.rect[1]) + 0.5];
        // The original asks for one pixel more in width and height (0x515f00). That is more than the target has, and the
        // pictures show that it gets the size of the view.
        let [vw, vh] = [f64::from(self.rect[2]), f64::from(self.rect[3])];
        self.pixels = M4([
            [(vw / w) as f32, 0.0, 0.0, 0.0],
            [0.0, (vh / h) as f32, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [
                ((2.0 * x + vw) / w - 1.0) as f32,
                (1.0 - (2.0 * y + vh) / h) as f32,
                0.0,
                1.0,
            ],
        ]);
        // 0x43f300: the planes for visibility are those of a view two pixels larger.
        let wide = |angle: f64, pixels: u32| (angle * (1.0 + 2.0 / f64::from(pixels))).sin_cos();
        let (side_sin, side_cos) = wide(horizontal, self.rect[2]);
        let (top_sin, top_cos) = wide(vertical, self.rect[3]);
        self.planes = [side_cos, side_sin, top_cos, top_sin].map(|x| x as f32);
    }

    /// To be called when ground and scenery are queued: props, cars and faded surfaces use the general factor.
    pub fn after_scenery(&mut self) {
        self.distance_factor = self.other_factor;
    }

    /// Makes the target and the rectangle of the view current.
    pub fn begin(&self, frame: &mut Frame<'_>) {
        frame.target(self.target);
        frame.clip(self.rect);
    }

    /// Eye position.
    pub fn eye(&self) -> [f32; 3] {
        self.camera.position()
    }

    /// A world position in the axes of the camera (0x43ed20).
    pub fn to_view(&self, p: [f32; 3]) -> [f32; 3] {
        self.camera.rotate_back(sub(p, self.eye()))
    }

    /// Projection of a point in view space: pixels in the Direct3D 9 sense, and the depth 0..1.
    pub fn project(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (sx, sy) = (self.projection.0[0][0], self.projection.0[1][1]);
        let [left, top, w, h] = self.rect.map(|x| x as f32);
        [
            left + (x * sx / z + 1.0) * 0.5 * w,
            top + (1.0 - y * sy / z) * 0.5 * h,
            self.depth(z),
        ]
    }

    /// Value of the depth buffer at a distance along the view axis.
    pub fn depth(&self, z: f32) -> f32 {
        self.projection.0[2][2] + self.projection.0[3][2] / z
    }

    /// The planes of the picture's borders (0x7535b0): cosine and sine for the sides, then for top and bottom.
    pub fn planes(&self) -> [f32; 4] {
        self.planes
    }

    /// Whether a sphere in view space touches the picture (0x43f470).
    pub fn sees(&self, [x, y, z]: [f32; 3], radius: f32) -> bool {
        let [side_cos, side_sin, top_cos, top_sin] = self.planes;
        -radius <= z && x.abs() * side_cos - z * side_sin <= radius && y.abs() * top_cos - z * top_sin <= radius
    }

    /// Whether a mesh with this box and radius can be seen; `matrix` has its position relative to the eye
    /// (0x43eed0).
    pub fn sees_box(&self, matrix: &M4, bounds: [f32; 6], radius: f32) -> bool {
        let centre = self.camera.rotate_back(matrix.position());
        let [side_cos, side_sin, top_cos, top_sin] = self.planes;
        let near = self.range[0];
        let crosses = |across: f32, inside: f32| across < inside || -across < inside;
        let side = crosses(centre[0] * side_cos, -centre[2] * side_sin + radius);
        let top = crosses(centre[1] * top_cos, -centre[2] * top_sin + radius);
        if near + radius <= centre[2] && !side && !top {
            return true;
        }
        let mut outside = 0x3fu32;
        for corner in 0..8 {
            let p = matrix.rotate([
                bounds[corner >> 2],
                bounds[2 + (corner >> 1 & 1)],
                bounds[4 + (corner & 1)],
            ]);
            let p = self.camera.rotate_back(p);
            let [x, y, z] = [p[0] + centre[0], p[1] + centre[1], p[2] + centre[2]];
            let mut code = u32::from(x * side_cos + z * side_sin < 0.0);
            code |= u32::from(-x * side_cos + z * side_sin < 0.0) << 2;
            code |= u32::from(z * top_sin - y * top_cos < 0.0) << 1;
            code |= u32::from(z * top_sin + y * top_cos < 0.0) << 3;
            code |= u32::from(z < near) << 5;
            outside &= code;
        }
        outside == 0
    }

    /// Constant registers of a mesh whose matrix is relative to the eye: 2 fog, 3..6 to clip space, 7..10 to view space
    /// (0x45aef0 and its sisters).
    pub fn constants(&self, matrix: &M4) -> Constants {
        let mut c = Constants::default();
        let view = matrix.then(&self.rotation);
        c.set(7, &view.transpose());
        c.set(3, &view.then(&self.projection).then(&self.pixels).transpose());
        c.0[2] = self.fog.constants();
        if self.fog_on {
            c.fog(self.fog.rgb());
        }
        c
    }
}
