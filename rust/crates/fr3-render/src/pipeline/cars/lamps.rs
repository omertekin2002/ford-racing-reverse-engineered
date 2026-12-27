//! Flares of car lamps (0x515710; `render-cars.md` 11).

use fr3_base::r;

use crate::pipeline::math::M4;
use crate::pipeline::model::{Light, ModelSet};
use crate::pipeline::world::flares::{Flare, FlareKind, SLOTS};

/// Lists of lights of a model that shine, with kind and half size of the flare in metres.
const LISTS: [(&str, FlareKind, f32); 3] = [
    ("HEADLIGHTS", FlareKind::Headlight, 1.2),
    ("REARLIGHTS", FlareKind::Rearlight, 0.3),
    ("BRAKELIGHTS", FlareKind::Rearlight, 0.3),
];
/// Place of the brake lights in the lists.
const BRAKE: usize = 2;
/// Brake lights are never weaker than this (0x57e200).
const LEAST: f32 = 0.2;
/// Most lamps of a model (CHIEF250 has 29).
const MOST: usize = 40;

/// First [`Flare::slot`] of a car, the same in the views of both players. The first one belongs to the sun.
pub const fn first_slot(car: usize) -> usize {
    let first = 1 + car * MOST;
    if first + MOST <= SLOTS { first } else { SLOTS - MOST }
}

/// The lamps of a car model.
pub struct Lamps {
    lists: [Vec<Light>; 3],
}

impl Lamps {
    /// Collects the lights of a shape by their names (0x4dde20: the last one is at the head of its list).
    pub fn new(set: &ModelSet, shape: usize) -> Self {
        let list = |name: &str| -> Vec<Light> {
            let kind = set.lights.iter().position(|n| n == name);
            let lights = set.shapes[shape].lights.iter().rev();
            lights.filter(|l| Some(l.kind as usize) == kind).copied().collect()
        };
        Self {
            lists: LISTS.map(|(name, ..)| list(name)),
        }
    }

    /// 0x515710: adds the flares of a car. `strength` is that of the track, `brake` the fade of the brake lights.
    pub fn add(
        &self,
        matrix: &M4,
        strength: f32,
        brake: f32,
        opacity: Option<u8>,
        first: usize,
        flares: &mut Vec<Flare>,
    ) {
        let (mut on, mut braking) = (strength, (r(brake) * strength.max(LEAST)).s());
        if let Some(opacity) = opacity {
            let fade = r(f32::from(opacity)) * 0.003_921_569;
            (on, braking) = ((fade * on).s(), (fade * braking).s());
        }
        let mut slot = first;
        for (list, (lights, (_, kind, size))) in self.lists.iter().zip(LISTS).enumerate() {
            let strength = if list == BRAKE { braking } else { on };
            for light in lights {
                let [x, y, z, _] = light.direction;
                let byte = |c: f32| (r(c) * 255.0 * strength).to_i32() as u8;
                let [r, g, b, _] = light.colour;
                flares.push(Flare {
                    kind,
                    position: matrix.transform(light.position),
                    direction: matrix.rotate([x, y, z]),
                    colour: u32::from_be_bytes([255, byte(r), byte(g), byte(b)]),
                    size,
                    slot: slot.min(SLOTS - 1),
                });
                slot += 1;
            }
        }
    }
}
