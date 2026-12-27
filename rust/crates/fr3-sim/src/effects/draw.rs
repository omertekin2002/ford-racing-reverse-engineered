//! What the renderer needs of the effects (0x51ba30, 0x46f400).

use super::{light, particles};
use crate::world::World;
use crate::world::effects::{LeafBox, Light, STRIPS};
use fr3_api::draw::{
    CarLight, EffectVertex, EffectsDraw, FlakeDraw, GroupSphere, LeavesDraw, ParticleDraw, SparkDraw, StripDraw,
};
use fr3_base::{Vec3, r};

/// Everything that is alive.
pub fn draw(w: &World) -> EffectsDraw {
    let e = &w.effects;
    let p = &e.particles;
    let mut out = EffectsDraw {
        blur_phase: e.blur_phase,
        streaks: e.streaks.iter().map(|s| [s.fade, s.scroll]).collect(),
        strips: strips(w),
        car_lights: (0..w.cars.len()).map(|car| light::on_car(e, car).map(plain)).collect(),
        ghost_lights: (w.ghosts.iter().zip(&e.ghost_lights))
            .filter_map(|(g, l)| Some((g.car?.i() as u8, light::shining(l).map(plain))))
            .collect(),
        ..EffectsDraw::default()
    };
    for (number, id) in p.order.iter().enumerate() {
        let g = &p.groups[id.i()];
        out.groups.push(GroupSphere {
            centre: g.centre,
            radius: g.radius,
        });
        for q in g.particles.iter().flatten().map(|id| &p.pool[id.i()]) {
            let def = q.emitter.map(|id| &e.defs[p.emitters[id.i()].effect()]);
            out.particles.push(ParticleDraw {
                group: number as u32,
                position: q.position,
                size: q.size,
                colour: particles::colour(q),
                slot: q.slot,
                additive: q.bucket == 2,
                fade_distance: def.map_or(0.0, |d| d.fade_distance),
            });
        }
    }
    for (i, s) in e.sparks.sparks.iter().enumerate().filter(|(_, s)| s.alive != 0) {
        out.sparks.push(SparkDraw {
            index: i as u16,
            position: s.position,
            tail: s.tail,
            age: s.age,
            brightness: s.brightness,
        });
    }
    for (flakes, snow) in out.snow.iter_mut().zip(&e.snow) {
        let used = &snow.flakes[..snow.count.max(0) as usize];
        flakes.extend(used.iter().enumerate().map(|(i, f)| {
            let grown = (r(f.age) * 1.2f32).s();
            FlakeDraw {
                index: i as u16,
                position: f.position,
                alpha: if f.top_alpha >= grown { grown } else { f.top_alpha },
            }
        }));
    }
    if e.thrown.live > 0 {
        let leaves = e.thrown.leaves.iter().map(|l| (l.alive, l.position, l.age));
        out.leaves.push(LeavesDraw {
            time: e.thrown.time,
            centre: None,
            leaves: shown(leaves),
        });
    }
    let drawn = |b: &&LeafBox| b.near != 0;
    for b in e.leaf_boxes.iter().filter(drawn) {
        out.leaves.push(LeavesDraw {
            time: b.time,
            centre: Some(b.centre),
            leaves: shown(b.leaves.iter().map(|l| (l.alive, l.position, l.age))),
        });
    }
    out
}

fn plain(l: &Light) -> CarLight {
    CarLight {
        direction: l.direction,
        diffuse: l.diffuse,
        ambient: l.ambient,
    }
}

/// Leaves with their alpha (0x4713da).
fn shown(leaves: impl Iterator<Item = (i32, Vec3, f32)>) -> Vec<FlakeDraw> {
    leaves
        .enumerate()
        .filter(|(_, (alive, ..))| *alive != 0)
        .map(|(i, (_, position, age))| FlakeDraw {
            index: i as u16,
            position,
            alpha: (r(age) * 1.6f32).s().min(1.0),
        })
        .collect()
}

/// The marks with at least two pairs, the newest strip first: the order in which a cell of the track holds them.
fn strips(w: &World) -> Vec<StripDraw> {
    let e = &w.effects;
    let next = e.next_strip as usize;
    (0..STRIPS)
        .map(|i| &e.strips[(next + 2 * STRIPS - 1 - i) % STRIPS])
        .filter(|s| s.points > 3)
        .map(|s| {
            let first = s.first_vertex as usize;
            let vertices = &e.strip_vertices[first..first + s.points as usize];
            StripDraw {
                kind: s.kind as u8,
                cell: w.geometry.place(vertices[0].position.x, vertices[0].position.z),
                bounds: [s.box_min, s.box_max],
                vertices: vertices
                    .iter()
                    .map(|v| EffectVertex {
                        position: v.position,
                        colour: v.colour,
                        uv: v.uv,
                    })
                    .collect(),
            }
        })
        .collect()
}
