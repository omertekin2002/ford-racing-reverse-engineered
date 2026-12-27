//! Track map (0x52f330..0x52fae0, `hud.md` 5).

use super::paint::Painter;
use fr3_api::ui2d::{Argb, Picture, Prim};
use fr3_base::{Real, r};
use fr3_sim::overlay::colour::{GREY, MAP_BLUE, RED};
use fr3_sim::world::camera::group;
use fr3_sim::world::car::finish;
use fr3_sim::world::{CarId, World};

/// Set and texture names of the line and of a dot.
const SET: &str = "3DDATA/MISC";
const LINE: &str = "MAP_TRACK";
const DOT: &str = "MAP_DOT";
/// The line is drawn in strips of so many points; two strips share one.
const STRIP: usize = 47;
const WHITE: Argb = 0xffff_ffff;
/// Layout units to parts of the screen.
const PER_WIDTH: f32 = 1.0 / 640.0;
const PER_HEIGHT: f32 = 1.0 / 480.0;
/// Units of the map per metre and scale (0x580e58).
const UNIT: f32 = 0.075;
/// Half sizes of the dots: start line and viewer, other cars.
const BIG: f32 = 6.0;
const SMALL: f32 = 5.0;

/// The map of the loaded track.
pub struct Map {
    /// Window size.
    screen: [f32; 2],
    /// 0x8fc2e0: the line in pixels.
    points: Vec<[f32; 2]>,
    /// 0x595300.
    scale: f32,
    /// 0x5952e8: centre of the map before it is put in its place.
    centre: [f32; 2],
    /// 0x5a5298: where the centre stands.
    at: [f32; 2],
    /// 0x8fa798: camera group of each player for which the map was placed last.
    placed: [i32; 2],
}

/// 0x52f640: smallest and largest corner of the line at a scale. The original counts on twice after the first point and so never sees the second one: where
/// that is the outermost, the map is a little larger than it should be and out of its centre.
fn bounds(points: &[[f32; 2]], scale: f32) -> [[f32; 2]; 2] {
    let unit = (r(scale) * UNIT).s();
    let at = |p: &[f32; 2]| [(r(p[0]) * unit).s(), (-r(unit) * p[1]).s()];
    let first = points.first().map_or([0.0; 2], at);
    points.iter().skip(2).map(at).fold([first; 2], |[a, b], p| {
        [[a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]]
    })
}

impl Map {
    /// 0x52f330: with its centre at 0, 0.
    pub fn new(w: &World) -> Self {
        let screen = w.window.map(|v| Real::int(v as i32).s());
        let line = &w.line.points;
        let mut map = Self {
            screen,
            points: Vec::new(),
            scale: 0.0,
            centre: [0.0; 2],
            at: [0.0; 2],
            placed: [0; 2],
        };
        if line.len() < 2 {
            return map;
        }
        // about 13.2 pixels between two points, then as large as the map shall be
        let mut points: Vec<[f32; 2]> = line.iter().step_by(line.len() / 127 + 1).map(|p| [p.x, p.z]).collect();
        points.push(points[0]);
        let apart = line[0].distance_xz(*line[1]).s();
        let scale = (r(13.2) / apart).s();
        let [low, high] = bounds(&points, scale);
        let size = [0, 1].map(|i| (r(high[i]) - low[i]).s());
        let longer = if size[0] > size[1] { size[0] } else { size[1] };
        map.scale = (r(100.0) / longer * scale).s();
        let [low, high] = bounds(&points, map.scale);
        map.centre = [0, 1].map(|i| ((r(high[i]) - low[i]) * 0.5 + low[i]).s());
        let unit = (r(map.scale) * UNIT).s();
        let pixels = |[x, z]: [f32; 2]| {
            let x = (r((r(x) * unit + map.at[0]).s()) - map.centre[0]).s();
            let y = (r((-r(unit) * z).s()) + map.at[1]).s();
            [
                (r(x) * screen[0] * PER_WIDTH).s(),
                ((r(y) - map.centre[1]) * screen[1] * PER_HEIGHT).s(),
            ]
        };
        map.points = points.into_iter().map(pixels).collect();
        map
    }

    /// 0x52c420: the bonnet view with its two dials has it higher. Other cameras leave it where it is.
    pub fn place(&mut self, player: usize, group: i32) {
        let Some(placed) = self.placed.get_mut(player).filter(|p| **p != group) else {
            return;
        };
        let to = match group {
            group::BONNET => [85.0, 310.0],
            group::CHASE_HIGH | group::CHASE_LOW => [85.0, 390.0],
            _ => return,
        };
        *placed = group;
        // 0x52f740
        let [w, h] = self.screen;
        let from = [
            (r(PER_WIDTH) * (r(w) * self.at[0])).s(),
            (r(h) * self.at[1] * PER_HEIGHT).s(),
        ];
        let new = [(r(to[0]) * w * PER_WIDTH).s(), (r(to[1]) * h * PER_HEIGHT).s()];
        for p in &mut self.points {
            *p = [0, 1].map(|i| (r(p[i]) - from[i] + new[i]).s());
        }
        self.at = to;
    }

    /// 0x52f8b0.
    pub fn draw(&self, p: &mut Painter, w: &World, viewer: CarId) {
        let width = (r(self.screen[0]) * 8.0f32 * PER_WIDTH).s();
        let mut from = 0;
        while from + 1 < self.points.len() {
            let rest = self.points.len() - from;
            let n = if rest > STRIP + 1 { STRIP } else { rest };
            p.prim(Prim::Line {
                points: self.points[from..from + n].to_vec(),
                width,
                colour: WHITE,
                picture: Some(Picture::Model(SET.into(), LINE.into())),
            });
            from += n - 1;
        }
        let Some(&[x, y]) = self.points.first() else { return };
        let [w_, h_] = self.screen;
        let half = [r(w_) * BIG * PER_WIDTH, r(BIG) * h_ * PER_HEIGHT];
        let edges = [
            (r(x) - half[0]).s(),
            (r(y) - half[1]).s(),
            (half[0] + x).s(),
            (half[1] + y).s(),
        ];
        dot(p, edges, GREY);
        for &car in w.car_order.iter().filter(|&&c| c != viewer) {
            let c = &w.cars[car.i()];
            if c.finish != finish::OUT && !c.hidden {
                dot(p, self.car(w, car, SMALL), MAP_BLUE);
            }
        }
        dot(p, self.car(w, viewer, BIG), RED);
    }

    /// 0x52fa00: edges of the dot of a car, where it really is.
    fn car(&self, w: &World, car: CarId, half: f32) -> [f32; 4] {
        let at = w.cars[car.i()].matrix.pos;
        let unit = r(self.scale) * UNIT;
        let x = r(at.x) * unit + self.at[0] - self.centre[0];
        let y = -unit * at.z + self.at[1] - self.centre[1];
        let [w, h] = self.screen;
        [
            ((x - half) * w * PER_WIDTH).s(),
            ((y - half) * h * PER_HEIGHT).s(),
            (r(PER_WIDTH) * (r(w) * (x + half))).s(),
            (r(h) * (y + half) * PER_HEIGHT).s(),
        ]
    }
}

/// 0x4185d0, with the alpha b4. Its corners are not moved by half a pixel.
fn dot(p: &mut Painter, [x0, y0, x1, y1]: [f32; 4], colour: Argb) {
    p.textured(
        Picture::Model(SET.into(), DOT.into()),
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
        colour & 0x00ff_ffff | 0xb400_0000,
    );
}
