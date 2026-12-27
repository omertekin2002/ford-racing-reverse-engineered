//! Tachometer, speedometer and gear (`hud.md` 4).

use super::View;
use super::paint::Painter;
use fr3_base::{Real, r};
use fr3_sim::overlay::colour::GREY;
use fr3_sim::world::camera::group;

/// Tops of the speed faces with their pictures (0x582a60), in mph and km/h.
const FACES: [[(i32, &str); 6]; 2] = [
    [
        (90, "spdn90m"),
        (140, "spdn140m"),
        (160, "spdn160m"),
        (180, "spdn180m"),
        (200, "spdn200m"),
        (240, "spdn240m"),
    ],
    [
        (140, "spdn140k"),
        (240, "spdn240k"),
        (280, "spdn280k"),
        (320, "spdn320k"),
        (320, "spdn320k"),
        (400, "spdn400k"),
    ],
];
/// Start and sweep of the needles, half turns.
const CHASE: [f32; 2] = [0.24, 0.68];
const BONNET: [f32; 2] = [0.66, 0.67];
const SPLIT: [f32; 2] = [0.715, 0.281];

/// 0x52da00, 0x52dac0: thousands of the dial for the highest engine speed of a car, as an index into three lists of pictures.
fn dial(max_rpm: f32) -> usize {
    let tops = [4000.0, 6000.0, 7000.0, 8000.0, 9000.0];
    tops.iter().position(|&top| max_rpm <= top).unwrap_or(tops.len())
}

impl View<'_> {
    /// The dials of the camera group, 1 to 3.
    pub(super) fn dials(&self, p: &mut Painter, group: i32) {
        if self.split {
            self.split_dial(p);
        } else if group == group::BONNET {
            self.bonnet_dials(p);
        } else {
            self.chase_dial(p);
        }
    }

    fn miles(&self) -> bool {
        self.settings.units != 1
    }

    /// 0x52def0, 0x52df10: speed of the car in the unit of the profile.
    fn speed(&self) -> f32 {
        let unit = if self.miles() { 0.000_621_504_03 } else { 0.001f32 };
        (r(self.world.cars[self.car.i()].speed) * 3600.0f32 * unit).s()
    }

    fn put_speed(&self, p: &mut Painter, at: [f32; 2]) {
        p.number(format!("D{:3}", r(self.speed()).to_i32()), at, 4);
    }

    /// 0x52e750.
    fn put_gear(&self, p: &mut Painter, at: [f32; 2]) {
        let text = match self.world.models[self.car.i()].gear {
            0 => "DN".into(),
            -1 => "DR".into(),
            gear if gear > 0 => format!("D{gear}"),
            _ => String::new(),
        };
        p.number(text, at, 4);
    }

    fn max_rpm(&self) -> f32 {
        let w = self.world;
        let engine = w.cars[self.car.i()].record.and_then(|c| w.db.cars[c.i()].engine);
        engine.map_or(0.0, |e| w.db.engines[e.i()].max_rpm)
    }

    fn rpm(&self) -> f32 {
        self.world.models[self.car.i()].rpm
    }

    /// 0x52bf90.
    fn chase_dial(&self, p: &mut Painter) {
        const FACES: [&str; 6] = ["revcn4", "revcn6", "revcn7", "revcn8", "revcn9", "revcn10"];
        let at = [627.0, 466.0];
        p.picture("revc", at, 3, GREY);
        p.picture(FACES[dial(self.max_rpm())], at, 3, GREY);
        p.needle("needle", [627.0, 350.0], self.rpm(), self.max_rpm(), CHASE);
        self.put_speed(p, [576.0, 365.0]);
        self.put_gear(p, [576.0, 341.0]);
    }

    /// 0x52c0e0.
    fn bonnet_dials(&self, p: &mut Painter) {
        const REVS: [&str; 6] = ["revbn4", "revbn6", "revbn7", "revbn8", "revbn9", "revbn10"];
        let (left, right) = ([190.0, 425.0], [450.0, 425.0]);
        p.picture("revb", left, 4, GREY);
        p.picture(REVS[dial(self.max_rpm())], left, 4, GREY);
        p.needle("needle", [190.0, 491.0], self.rpm(), self.max_rpm(), BONNET);
        p.picture("spd", right, 4, GREY);
        let (top, face) = self.speed_face();
        p.picture(face, right, 4, GREY);
        p.needle("needle", [450.0, 491.0], self.speed(), top, BONNET);
        self.put_gear(p, [190.0, 432.0]);
        self.put_speed(p, [450.0, 432.0]);
    }

    /// 0x52db80. A car that is faster than every face has none: the original draws the picture before its table and measures against 0.
    fn speed_face(&self) -> (f32, &'static str) {
        let w = self.world;
        let top = w.cars[self.car.i()].record.map_or(0.0, |c| w.db.cars[c.i()].top_speed);
        let (faces, top) = if self.miles() {
            (&FACES[0], (r(top) + 5.0f32).to_i32())
        } else {
            (&FACES[1], ((r(top) + 5.0f32) * 1.609_344f32).to_i32())
        };
        let face = faces.iter().find(|f| top <= f.0);
        face.map_or((0.0, "plus1"), |f| (Real::int(f.0).s(), f.1))
    }

    /// 0x52c270.
    fn split_dial(&self, p: &mut Painter) {
        const FACES: [&str; 6] = ["spdmn4", "spdmn6", "spdmn7", "spdmn8", "spdmn9", "spdmn10"];
        let [gear, speed, at, pivot] = self.layout.dial;
        p.picture("spdm", at, 3, GREY);
        p.picture(FACES[dial(self.max_rpm())], at, 3, GREY);
        p.needle("needlem", pivot, self.rpm(), self.max_rpm(), SPLIT);
        self.put_gear(p, gear);
        self.put_speed(p, speed);
    }
}
