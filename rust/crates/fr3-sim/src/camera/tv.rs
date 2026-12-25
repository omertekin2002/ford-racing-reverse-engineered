//! The cameras along the track and at the car that film without a driver: after the race, in replays, in the demo, and in ELIMINATION once the
//! player is out (`camera.md` 7).

use super::{active_group, aim, driving_view_after, find, follow, follow_own_car, own_car};
use crate::world::camera::group;
use crate::world::car::finish;
use crate::world::{Camera, CameraId, CarId, World};
use fr3_base::r;

/// A TV camera films longer than this, s (0x55ddac).
const LEAST_TIME: f32 = 2.0;
/// The demo stays with a car longer than this, s (0x55ddb0).
const LEAST_SUBJECT_TIME: f32 = 7.0;
/// More cameras are not considered.
const CANDIDATES: usize = 10;

/// 0x4e5280.
pub(super) fn set_mode(w: &mut World, d: usize, tv: bool, automatic_subject: bool) {
    let director = &w.directors[d];
    if director.enabled != 1 {
        return;
    }
    if director.automatic_subject == 1 && !automatic_subject {
        follow_own_car(w, d);
    }
    let (tv, director) = (i32::from(tv), &mut w.directors[d]);
    (director.tv_mode, director.automatic_subject) = (tv, i32::from(automatic_subject));
    director.tv_camera_chosen = 0;
    director.post_effects = [tv; 2];
}

/// 0x4e52e0.
pub(super) fn update(w: &mut World, d: usize) {
    let director = &w.directors[d];
    let (chosen, automatic) = (director.tv_camera_chosen, director.automatic_subject == 1);
    if director.tv_mode != 1 {
        if automatic {
            choose_subject(w, d);
        }
        return;
    }
    // 0x4e5410
    let time = director.active.map_or(0.0, |c| w.cameras[c.i()].time);
    if chosen != 0 && time <= LEAST_TIME {
        return;
    }
    if chosen == 1 && automatic {
        choose_subject(w, d);
    }
    if let Some(car) = w.directors[d].subject
        && let Some(camera) = choose_camera(w, d, car)
    {
        w.directors[d].tv_camera_chosen = 1;
        super::activate(w, d, camera, false);
    }
}

/// 0x4e54e0: the camera for a car: the one that films if it still can, else one by chance.
fn choose_camera(w: &mut World, d: usize, car: CarId) -> Option<CameraId> {
    let candidates = candidates(w, d, w.cars[car.i()].u);
    let active = w.directors[d].active;
    if candidates.is_empty() || active.is_some_and(|a| candidates.contains(&a)) {
        return active;
    }
    let chance = w.rng.game.draw() as usize;
    Some(candidates[chance % candidates.len()])
}

/// 0x4e55b0: the cameras whose zone holds the lap fraction `u`. A track camera may name another one that films instead; the walk through the list
/// then goes on from that one, so it can meet the same cameras again.
pub(super) fn candidates(w: &World, d: usize, u: f32) -> Vec<CameraId> {
    let own = super::cameras_of(w, d);
    let mut list = Vec::new();
    let mut at = own.start;
    while at < own.end {
        let c = &w.cameras[at];
        if matches!(c.group, group::TV_CAR | group::TV_TRACK) && list.len() < CANDIDATES && in_zone(c, u) {
            at = replacement(w, d, c).unwrap_or(at);
            list.push(CameraId::new(at));
        }
        at += 1;
    }
    list
}

/// 0x4d3e60.
fn in_zone(c: &Camera, u: f32) -> bool {
    let [start, end] = c.zone;
    if end > start {
        u >= start && u <= end
    } else {
        end < start && (u >= start || u <= end)
    }
}

/// 0x4e5310, 0x4e5380: a track camera with the role `CAR_<name>` stands for a driving camera of that name or a camera of the car with that role.
fn replacement(w: &World, d: usize, camera: &Camera) -> Option<usize> {
    if camera.group != group::TV_TRACK {
        return None;
    }
    let name = camera.model.as_ref()?.role.strip_prefix("CAR_")?;
    super::cameras_of(w, d).find(|&i| {
        let c = &w.cameras[i];
        // 0x4d4d20
        match c.group {
            group::BONNET | group::CHASE_HIGH | group::CHASE_LOW => c.name == name,
            group::TV_CAR => c.model.as_ref().is_some_and(|m| m.role == name),
            _ => false,
        }
    })
}

/// 0x4e5660: the demo turns to the car with the most interesting behaviour, unless the camera that films would do for it too.
fn choose_subject(w: &mut World, d: usize) {
    let director = &w.directors[d];
    if director.subject_time <= LEAST_SUBJECT_TIME {
        return;
    }
    // 0x4e5700
    let mut best = (0, None);
    for &car in &w.car_order {
        let behaviour = w.cars[car.i()].behaviour as usize;
        let score = director.scores.get(behaviour).copied().unwrap_or(0);
        if score > best.0 {
            best = (score, Some(car));
        }
    }
    let Some(car) = best.1.filter(|&car| director.subject != Some(car)) else {
        return;
    };
    let (tv, active) = (director.tv_mode == 1, director.active);
    if tv && choose_camera(w, d, car) == active {
        return;
    }
    follow(w, d, car);
}

/// 0x4e32b0: the next view of a replay: TV, bonnet, the four chase views, TV.
pub(super) fn next_view(w: &mut World, d: usize, camera: CameraId) {
    let next = match active_group(w, d) {
        Some(group::TV_CAR | group::TV_TRACK) => find(w, d, Some(camera), &[group::BONNET]),
        Some(group::BONNET | group::CHASE_HIGH | group::CHASE_LOW) => {
            let next = driving_view_after(w, d, camera);
            if next.is_some_and(|c| w.cameras[c.i()].group == group::BONNET) {
                // 0x4e3210
                set_mode(w, d, true, false);
                if let Some(track) = find(w, d, None, &[group::TV_TRACK]) {
                    super::activate(w, d, track, false);
                }
                return;
            }
            next
        }
        _ => return,
    };
    if let Some(next) = next {
        super::activate(w, d, next, false);
        set_mode(w, d, false, false);
    }
}

/// 0x4e5940: ELIMINATION: when the player's car is out, the view stays with it for a while and then goes to another car, chosen anew in every tick.
pub(super) fn follow_survivors(w: &mut World, d: usize) {
    let dt = w.clock.tick_dt;
    if !is_out(w, d) {
        return;
    }
    let Some(e) = w.directors[d].eliminated.as_mut() else {
        return;
    };
    if e.time <= e.stay {
        e.time = (r(e.time) + dt).s();
        if let Some(camera) = w.directors[d].active {
            aim::reset(w, camera);
        }
        return;
    }
    if let Some(car) = survivor(w, d) {
        follow(w, d, car);
        set_mode(w, d, true, true);
    }
}

/// 0x4e5260.
fn is_out(w: &World, d: usize) -> bool {
    own_car(w, d).is_some_and(|car| w.cars[car.i()].finish == finish::OUT)
}

/// 0x4e5100: the last car but one by lap fraction, or the last one if that is out or both players are.
fn survivor(w: &World, d: usize) -> Option<CarId> {
    // 0x4e51d0
    let free = |car: CarId| {
        let followed = w
            .directors
            .iter()
            .any(|other| other.enabled == 1 && other.subject == Some(car));
        let followed = followed && w.directors[d].subject != Some(car);
        !followed && w.cars[car.i()].finish != finish::OUT
    };
    let out = (0..w.directors.len()).filter(|&d| is_out(w, d)).count();
    let last = w.car_order.iter().rposition(|&car| free(car))?;
    let ahead = w.car_order[last.checked_sub(1)?];
    Some(if !free(ahead) || out > 1 {
        w.car_order[last]
    } else {
        ahead
    })
}
