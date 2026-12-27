//! The names of the other drivers over their cars in a network race (0x51bb20, `multiplayer.md` 8.4). They belong to the 3D pass, but are written with the
//! functions of the 2D layer, without a Z test, and the plugin squeezes them on wide screens as if they were part of the HUD.

use fr3_api::draw::{CarDraw, RaceDraw};
use fr3_api::ui2d::{Blend, Corner, Layer, Picture, Prim, Rect};
use fr3_base::{Vec3, r};

use super::Ui2d;
use crate::pipeline::Passes;
use crate::pipeline::effects::marker::over;
use crate::pipeline::effects::particles::Projector;
use crate::pipeline::gpu::Frame;
use crate::pipeline::view::View;

/// Font slot of the names.
const FONT: u8 = 3;

/// 0x435ec0: pixels of a point in the axes of the camera. The picture is taken for almost a pixel larger than it is. `None` nearer than 1 m.
fn project(view: &View, rect: [f32; 4], at: Vec3) -> Option<[f32; 2]> {
    if at.z <= 1.0 {
        return None;
    }
    let [left, top, right, bottom] = rect;
    let size = |from: f32, to: f32| ((r(to) - from).s() + r(0.99f32)).s();
    let (w, h) = (size(left, right), size(top, bottom));
    let slope = |angle: f32| ((r(angle) * 0.5).cos() / (r(angle) * 0.5).sin()).s();
    let [x, y] = [
        (r(at.x) * slope(view.angles[0])).s(),
        (r(at.y) * slope(view.angles[1])).s(),
    ];
    let near = (1.0 / r(at.z)).s();
    Some([
        (r(w) * 0.5 + left + r(near) * w * 0.5 * x).s(),
        (r(h) * 0.5 + top + r(-h) * 0.5 * near * y).s(),
    ])
}

impl Ui2d {
    /// Draws the names of the cars that a view shows, far ones first.
    pub(super) fn name_tags(&mut self, frame: &mut Frame<'_>, race: &RaceDraw, view: &View) {
        if race.cars.iter().all(|c| c.name.is_none()) {
            return;
        }
        let Some(files) = self.sizes.as_ref().map(|s| s.files().clone()) else {
            return;
        };
        let projector = Projector::new(view);
        // The view's own car leads its list, whatever its distance, and is not in it in a bonnet view (0x5154c0).
        let seen = &race.views[view.player];
        let own = |car: &CarDraw| !car.ghost && car.car == seen.car;
        let mut cars = Vec::new();
        for car in race.cars.iter().filter(|c| !(own(c) && seen.hide_own_car)) {
            let sizes = self.sizes.as_mut().expect("checked above");
            if let (Some(name), Some(size)) = (&car.name, sizes.of(car.car)) {
                let place = projector.to_view(car.matrix.pos);
                if view.sees([place.x, place.y, place.z], size.radius) {
                    let distance = if own(car) { f32::NEG_INFINITY } else { place.z };
                    cars.push((distance, projector.to_view(over(car, size.height)), size.right, name));
                }
            }
        }
        cars.sort_by(|a, b| b.0.total_cmp(&a.0));
        let [x0, y0, x1, y1] = projector.rect;
        self.clip = Some(Rect { x0, y0, x1, y1 });
        for (_, at, right, name) in cars {
            for prim in self.name_tag(frame, view, projector.rect, at, right, name) {
                self.primitive(frame, &files, Layer::Hud, &prim);
            }
        }
        self.clip = None;
    }

    /// A name with its plate; nothing when the car is too far away.
    fn name_tag(
        &mut self,
        frame: &mut Frame<'_>,
        view: &View,
        rect: [f32; 4],
        at: Vec3,
        right: f32,
        name: &str,
    ) -> Vec<Prim> {
        let window = frame.size();
        let Some(files) = self.sizes.as_ref().map(|s| s.files().clone()) else {
            return Vec::new();
        };
        let Some((width, line)) =
            (self.font(frame.gpu, &files, FONT)).map(|f| (f.width(name, window), f.line_height(window)))
        else {
            return Vec::new();
        };
        let side = Vec3 {
            x: (r(at.x) + (r(right) * 1.5).s()).s(),
            ..at
        };
        let (Some([x, y]), Some([side, _])) = (project(view, rect, at), project(view, rect, side)) else {
            return Vec::new();
        };
        if width < 1.0 {
            return Vec::new();
        }
        let half_car = (r(side) - x).abs().s().max(1.0);
        let ratio = (r(half_car) / width - 0.025f32).s();
        let strength = (r(ratio) * (40.0 / 3.0)).s().clamp(0.0, 1.0);
        let scale = ratio.clamp(1.0, 5.0);
        let alpha = (r(strength) * 255.0).to_i32() as u32;
        if alpha == 0 {
            return Vec::new();
        }
        let height = (r(line) * scale).s();
        let left = r(x) - r(width) * 0.5 * scale;
        let top = (r(y) - height).s();
        let (three, two) = (r(scale) * 3.0, r(scale) * 2.5);
        let plate = [
            (r(left.s()) - three - 1.0).s(),
            (two + top - 1.0).s(),
            (1.0 + r(width) * scale + (left + three)).s(),
            (1.0 + (r(top) - three + height)).s(),
        ];
        // 0x420d90 takes half a pixel off.
        let [x0, y0, x1, y1] = plate.map(|v| (r(v) - 0.5).s());
        let corner = |x, y, u, v| Corner { x, y, u, v };
        let left = left.s();
        vec![
            Prim::Picture {
                picture: Picture::Pcg("GRAPHICS/GAME/COMMON".into(), "BUTTON".into()),
                corners: [
                    corner(x0, y0, 0.0, 0.0),
                    corner(x1, y0, 1.0, 0.0),
                    corner(x1, y1, 1.0, 1.0),
                    corner(x0, y1, 0.0, 1.0),
                ],
                colour: ((r(strength) * 192.0).to_i32() as u32) << 24,
                blend: Blend::Alpha,
            },
            Prim::Text {
                text: name.to_owned(),
                x: left,
                y: top,
                font: FONT,
                style: 1,
                colour: alpha << 24 | 0x00e0_e0e0,
                scale,
                about: [left, top],
            },
        ]
    }
}
