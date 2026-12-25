//! What hangs over cars: the markers of DRAFTING, RELAY and split screen (0x51bfd0) and, in a network race, the names of the other drivers (0x51bb20).

use std::collections::HashMap;

use fr3_api::draw::{CarDraw, Marker, RaceDraw};
use fr3_base::{Mat, Vec3, r};
use fr3_formats::data;

use super::particles::Projector;
use super::{Material, screen_quads};
use crate::pipeline::Files;
use crate::pipeline::gpu::{Frame, ScreenVertex, State};
use crate::pipeline::model::ModelSet;
use crate::pipeline::view::View;

/// Size of a car model.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    /// Right side of its box.
    pub right: f32,
    /// Top of its box.
    pub height: f32,
    /// Radius from the origin.
    pub radius: f32,
}

/// Sizes of the car models, read when a marker first needs one.
pub struct Sizes {
    files: Files,
    cars: Vec<String>,
    known: HashMap<u8, Option<Size>>,
}

impl Sizes {
    /// For the cars of a race by grid index.
    pub fn new(files: &Files, cars: &[(String, u8)]) -> Self {
        Self {
            files: files.clone(),
            cars: cars.iter().map(|(name, _)| name.clone()).collect(),
            known: HashMap::new(),
        }
    }

    /// The game's files.
    pub fn files(&self) -> &Files {
        &self.files
    }

    /// Of a car.
    pub fn of(&mut self, car: u8) -> Option<Size> {
        let (files, cars) = (&self.files, &self.cars);
        *self.known.entry(car).or_insert_with(|| {
            let text = |path: &str| files(path);
            let databases = data::cars::Databases::load(&text).ok()?;
            let car = databases.car(cars.get(usize::from(car))?)?;
            let folder = databases.shape(car).to_ascii_uppercase();
            let (bounds, radius) = ModelSet::measure(files, &format!("3DDATA/CARS/{folder}"), &folder)?;
            Some(Size {
                right: bounds[1],
                height: bounds[3],
                radius,
            })
        })
    }
}

/// Draws the markers of a view. `icons`: `CAR_DRAFT_ICON`, `CAR_PLAYER_ICON`.
pub fn markers(
    frame: &mut Frame<'_>,
    view: &View,
    player: u8,
    race: &RaceDraw,
    sizes: &mut Sizes,
    icons: [Option<Material>; 2],
) {
    let projector = Projector::new(view);
    let marked = |car: &&CarDraw| car.marker.is_some_and(|m| m.view == player);
    // Only cars in the picture are in the view's list. The far end of it is drawn first.
    let mut cars: Vec<_> = (race.cars.iter().filter(marked))
        .filter_map(|car| {
            let size = sizes.of(car.car)?;
            let place = projector.to_view(car.matrix.pos);
            let listed = view.sees([place.x, place.y, place.z], size.radius);
            let marker = car.marker?;
            listed.then(|| (place.z, over(car, size.height), marker))
        })
        .collect();
    cars.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, at, marker) in cars {
        let Some(corners) = square(&projector, projector.to_view(at), &marker) else {
            continue;
        };
        if let Some(icon) = icons[usize::from(marker.player_icon)] {
            screen_quads(frame, &corners, State::OPAQUE.alpha(), icon);
        }
    }
}

/// The point over a car where its marker or name stands.
pub fn over(car: &CarDraw, height: f32) -> Vec3 {
    let up = Mat {
        pos: Vec3::ZERO,
        ..car.matrix
    };
    up.point(Vec3::new(0.0, (r(height) * 1.05f32).s(), 0.0))
        .plus(car.matrix.pos)
}

/// A square of 1 m about the point `at` in the axes of the camera (0x4187d0).
fn square(projector: &Projector, at: Vec3, marker: &Marker) -> Option<[ScreenVertex; 4]> {
    if at.z <= 1.0 {
        return None;
    }
    let away = ((at.length() - 50.0) * 0.006_666_667f32).s().clamp(0.0, 1.0);
    let alpha = ((1.0 - r(away)) * 255.0).to_i32() as u32;
    let bounce = if marker.player_icon {
        r(0.0)
    } else {
        r((r(marker.phase) * std::f32::consts::PI).sin().s()) * 2.0
    };
    let bottom = (r(at.y) + bounce).s();
    let top = (r((r(at.y) + 1.0).s()) + bounce).s();
    let project = |x: f32, y: f32| projector.point(Vec3::new(x, y, at.z));
    let [x0, y0, ..] = project((r(at.x) - 0.5).s(), top);
    let [x1, y1, depth, rhw] = project((r(at.x) + 0.5).s(), bottom);
    let colour = alpha << 24 | 0x00ff_ffff;
    let corner = |x, y, u, v| ScreenVertex {
        position: [x, y, depth, rhw],
        colour,
        uv: [u, v],
    };
    Some([
        corner(x0, y0, 0.0, 0.0),
        corner(x1, y0, 1.0, 0.0),
        corner(x1, y1, 1.0, 1.0),
        corner(x0, y1, 0.0, 1.0),
    ])
}
