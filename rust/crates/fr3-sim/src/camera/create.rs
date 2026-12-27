//! The cameras of a race (`camera.md` 2.1, 7.2).

use super::follow_own_car;
use crate::data::{CameraRecord, CameraSet};
use crate::track::line;
use crate::world::camera::{Binding, Blend, Chase, Eliminated, ReverseChase, Shake, group, subtype};
use crate::world::modes::mode;
use crate::world::{Camera, CameraId, Director, Mounting, World};
use fr3_base::mem::Field;
use fr3_base::{Vec3, r};
use fr3_formats::data::cameras as file;
use std::sync::Arc;

/// Distance of the points at which the zones are tested, as a part of the lap (0x55dad4).
const ZONE_STEP: f32 = 0.0025;
/// 0x55c424.
const DEGREES: f32 = 57.295_78;
/// How long the view stays with a car that is out, s.
const STAY: f32 = 3.0;
/// 0x4e40e0: score of a car in the demo by AI behaviour.
const SCORES: [i32; 15] = [0, 13, 12, 5, 11, 14, 1, 7, 9, 2, 6, 4, 10, 3, 8];

/// 0x4eb500: a director for each human, one without any, each with cameras of its own. The cars must stand on the grid.
pub fn create(w: &mut World, set: &CameraSet) {
    w.generic_box = set.generic_box;
    w.directors.clear();
    let mut cameras = cameras(set);
    zones(w, &mut cameras);
    let count = w.session.humans.max(1);
    let copies = std::iter::repeat_n(cameras, count as usize).flatten();
    (w.cameras, w.mountings) = copies.unzip();
    let shape = (w.session.humans - 1).max(0) as usize;
    for player in 0..count {
        let views = [1, 2].map(|config| set.viewports[config][0][shape][player as usize].edges);
        w.directors.push(director(player, views, w.mode()));
    }
    for d in 0..w.directors.len() {
        follow_own_car(w, d);
        // it films with the first one of the list until the race sets another
        super::activate(w, d, CameraId::new(super::cameras_of(w, d).start), false);
    }
}

/// 0x4e3cb0.
fn director(player: i32, views: [[f32; 4]; 2], mode: i32) -> Director {
    Director {
        sequence_group: group::INTRO,
        plays_wanted: 1,
        lead_distance: 5.0,
        spring: 100.0,
        damping: f32::from_bits(0x4066_6666),
        scores: SCORES,
        views,
        player,
        enabled: 1,
        // 0x4e41d0
        eliminated: (mode == mode::ELIMINATION).then(|| Box::new(Eliminated { time: 0.0, stay: STAY })),
        ..Director::zero()
    }
}

/// 0x4e3e60: the cameras of a director. Each new one goes to the head of the list.
fn cameras(set: &CameraSet) -> Vec<(Camera, Mounting)> {
    let mut list: Vec<_> = set.database.iter().map(driving).collect();
    let stored = |kind: i32, group: i32| move |c: &CameraRecord| stored(c, kind, group);
    list.extend(set.track.iter().map(stored(subtype::ARTIST_TRACK, group::TV_TRACK)));
    list.extend(set.car.iter().map(stored(subtype::ARTIST_CAR, group::TV_CAR)));
    list.reverse();
    list
}

/// Gives the cameras of a world that was read from an image the records that they point to.
pub fn attach(w: &mut World, set: &CameraSet) {
    let models: Vec<_> = cameras(set).into_iter().map(|(c, _)| c.model).collect();
    assert_eq!(
        w.cameras.len(),
        models.len() * w.directors.len(),
        "cameras of another track"
    );
    for (camera, model) in w.cameras.iter_mut().zip(models.into_iter().cycle()) {
        camera.model = model;
    }
}

/// 0x4d2c50, 0x4d63b0: a camera and its mounting before the file is read.
fn blank(kind: i32) -> (Camera, Mounting) {
    let camera = Camera {
        subtype: kind,
        subject_visible: 1,
        reset_position: 1,
        reset_type: 1,
        viewport: [0.0, 0.0, 1.0, 1.0],
        intro_rate: (kind == subtype::INTRO_PROGRAMMED).then(|| Box::new(0.0)),
        transition: (kind == subtype::SUBJECT_TRANSITION).then(|| Box::new(Blend::START)),
        ..Camera::zero()
    };
    let bound = [
        subtype::ARTIST_CAR,
        subtype::BONNET,
        subtype::CAR,
        subtype::REVERSE_BONNET,
    ];
    // 0x4d6530. The mounting's own subtype stays 0
    let mounting = Mounting {
        scale: 1.0,
        binding: bound.contains(&kind).then(|| Box::new(Binding::zero())),
        chase: (kind == subtype::CHASE).then(|| Box::new(Chase::zero())),
        intro_rate: (kind == subtype::INTRO_PROGRAMMED).then(|| Box::new(0.0)),
        transition: (kind == subtype::SUBJECT_TRANSITION).then(|| Box::new(Blend::START)),
        reverse: (kind == subtype::REVERSE_CHASE).then(|| Box::new(ReverseChase::zero())),
        ..Mounting::zero()
    };
    (camera, mounting)
}

/// 0x4d3940, 0x4d7390.
fn shake(s: &file::Shake) -> Box<Shake> {
    let [multiplier, interval, amplitude, rate] = s.values;
    Box::new(Shake {
        interval,
        amplitude,
        multiplier,
        rate,
        on: s.on,
        ..Shake::zero()
    })
}

/// 0x4d36e0: a camera of CAMERAS.DAT.
fn driving(c: &file::Camera) -> (Camera, Mounting) {
    let (mut camera, mut mounting) = blank(c.kind);
    camera.group = c.group;
    camera.name.clone_from(&c.name);
    camera.level = c.level;
    camera.fov = c.fov.unwrap_or(camera.fov);
    camera.reset_position = c.base_on_change.unwrap_or(camera.reset_position);
    camera.reset_type = c.specific_on_change.unwrap_or(camera.reset_type);
    camera.look_at_offset = c.offset.unwrap_or_default();
    camera.secondary_group = c.secondary.unwrap_or(0);
    camera.shake = c.shake.as_ref().map(shake);
    camera.subject_visible = c.subject_visible.unwrap_or(camera.subject_visible);
    camera.duration = c.time.unwrap_or(0.0);
    camera.viewport = c.viewport.unwrap_or(camera.viewport);
    if let file::CameraSpecific::Intro(rate) = c.specific {
        camera.intro_rate = Some(Box::new(rate));
    }
    mounting.offset = c.mounting_offset.unwrap_or_default();
    mounting.shake = c.mounting_shake.as_ref().map(shake);
    mounting.scales.clone_from(&c.subject_scales);
    match c.mounting {
        file::MountingSpecific::Bonnet { binding, flags } => {
            mounting.binding = Some(Box::new(Binding {
                edge: binding,
                axes: flags,
            }));
        }
        file::MountingSpecific::Chase([speed, height_speed, max_expansion, multiplier, shrink]) => {
            mounting.chase = Some(Box::new(Chase {
                expansion: 0.0,
                max_expansion,
                multiplier,
                height: 0.0,
                height_speed,
                shrink,
                speed,
            }));
        }
        file::MountingSpecific::Intro(rate) => mounting.intro_rate = Some(Box::new(rate)),
        file::MountingSpecific::ReverseChase([rate, limit]) => {
            mounting.reverse = Some(Box::new(ReverseChase {
                limit,
                rate,
                position: Vec3::ZERO,
            }));
        }
        file::MountingSpecific::LookAhead(_) | file::MountingSpecific::None => {}
    }
    (camera, mounting)
}

/// 0x4d2980: a camera of a model file.
fn stored(c: &CameraRecord, kind: i32, group: i32) -> (Camera, Mounting) {
    let (camera, mounting) = blank(kind);
    let camera = Camera {
        level: 1,
        // 0x4d4c70; no shipped track has one
        group: if c.role == "FINISH_LINE" {
            group::FINISH_LINE_REPLAY
        } else {
            group
        },
        reset_position: 0,
        reset_type: 1,
        duration: c.duration(),
        fov: (r(c.fov_range()[1]) * DEGREES).s(),
        // 0x4d2a70
        shake: Some(Box::new(Shake {
            interval: 0.1,
            amplitude: 0.8,
            multiplier: 1.0,
            rate: 1.0,
            on: true,
            ..Shake::zero()
        })),
        model: Some(Arc::new(c.clone())),
        ..camera
    };
    (camera, mounting)
}

/// 0x4e3fa0: from where to where on the lap each track camera sees the centre line in its area. An area across the start line begins behind it.
fn zones(w: &World, cameras: &mut [(Camera, Mounting)]) {
    let mut state = vec![(false, false, false); cameras.len()];
    let mut u = 0.0;
    loop {
        let p = line::centre(&w.line, u);
        for ((camera, _), (entered, left, again)) in cameras.iter_mut().zip(&mut state) {
            let Some(model) = camera.model.as_ref().filter(|_| camera.group == group::TV_TRACK) else {
                continue;
            };
            if model.volume.iter().any(|t| inside(t, p)) {
                // 0x4d2e50
                if !*entered || *left && !*again {
                    camera.zone[0] = u;
                    *again = *entered;
                    *entered = true;
                }
            } else if *entered && !*left {
                // 0x4d2ed0
                camera.zone[1] = u;
                *left = true;
            }
        }
        if u == 1.0 {
            return;
        }
        u = (r(u) + ZONE_STEP).s().min(1.0);
    }
}

/// 0x436bd0: whether a triangle holds a point of the ground plane; its edge does.
fn inside(t: &[f32; 6], p: Vec3) -> bool {
    let [a, b, c] = [[t[0], t[1]], [t[2], t[3]], [t[4], t[5]]];
    let left_of = |a: [f32; 2], b: [f32; 2]| {
        let turn = (r(a[1]) - b[1]) * (r(b[0]) - p.x) - (r(a[0]) - b[0]) * (r(b[1]) - p.z);
        turn >= 0.0
    };
    left_of(a, b) && left_of(c, a) && left_of(b, c)
}
