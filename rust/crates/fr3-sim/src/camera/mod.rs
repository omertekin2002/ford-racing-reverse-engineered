//! Cameras, mountings, directors, TV mode (`camera.md`). Owner: sim-camera.
//!
//! | file | what |
//! |---|---|
//! | [`self`] | the directors: which camera films, keys, sequences; what the outside reads |
//! | `tv` | the cameras after the race, in replays and in the demo |
//! | `eye` | mountings: where the eye is |
//! | `aim` | look-at point, axes, field of view |
//! | `shake` | shake of both |
//! | `record` | cameras stored in model files |
//! | `create` | the cameras of a race |
//! | [`between`] | pictures between two ticks (FR3AddOns) |
//! | [`free`] | the free camera (FR3AddOns) |
//!
//! A tick: controls set [`Director::pending`]; [`update_directors`] runs after the cars. Every change of the view is a hard cut.

mod aim;
pub mod between;
mod create;
mod eye;
pub mod free;
mod record;
mod shake;
mod tv;

pub use create::{attach, create};
pub use eye::car_centre;

use crate::replay::mode as replay_mode;
use crate::world::camera::group;
use crate::world::modes::mode;
use crate::world::{CameraId, CarId, Director, ViewRequest, World, car};
use fr3_api::draw::View;
use fr3_base::{Mat, Vec3, r};

/// Flow type of a race of two players on one screen.
const SPLIT_SCREEN: i32 = 3;
/// Farther than this from the old car to the new one there is no hand-over, m (0x55da88).
const HAND_OVER_RANGE: f32 = 1000.0;

/// 0x4e57a0 for every director, once per tick after the cars. The listener of 0x4e4ba0 is read by `sound`.
pub fn update_directors(w: &mut World) {
    update_all(w, w.clock.tick_dt);
}

/// 0x4eb5c0, when the race has been made: the directors turn to their cars and their cameras take their places. No time passes for them, but springs and
/// shake take a step of the length of a tick.
pub fn first_update(w: &mut World) {
    for d in (0..w.directors.len()).rev() {
        follow_own_car(w, d);
    }
    update_all(w, 0.0);
}

fn update_all(w: &mut World, step: f32) {
    // the list begins with the director made last
    for d in (0..w.directors.len()).rev() {
        update(w, d, step);
    }
}

/// 0x4e57a0. `step`: the time that passes.
fn update(w: &mut World, d: usize, step: f32) {
    match std::mem::take(&mut w.directors[d].pending) {
        ViewRequest::None => {}
        ViewRequest::ChangeView => next_view(w, d),
        ViewRequest::LookBehind => toggle_look_behind(w, d),
    }
    let director = &mut w.directors[d];
    if director.enabled != 1 {
        return;
    }
    director.subject_time = (r(director.subject_time) + step).s();
    if director.sequence_running == 1 {
        update_sequence(w, d);
    } else {
        tv::update(w, d);
    }
    // 0x4e58d0
    match w.mode() {
        mode::ELIMINATION => tv::follow_survivors(w, d, step),
        mode::RELAY => finish_hand_over(w, d),
        _ => {}
    }
    for camera in active_cameras(w, d) {
        aim::update(w, camera, step);
    }
}

/// 0x4ddfd0: publishes the opacity of cars near a camera.
pub fn fade_near_cars(w: &mut World) {
    for car in w.car_order.clone() {
        // 0x4de030
        let c = &mut w.cars[car.i()];
        for view in 0..2 {
            let opacity = [c.camera_opacity[view], c.network_opacity[view]]
                .into_iter()
                .fold(c.opacity.min(1.0), f32::min);
            c.view_opacity[view] = opacity.clamp(0.0, 1.0);
            c.network_opacity[view] = 1.0;
        }
    }
}

/// 0x4eb700: the intro and the driving camera after it.
pub fn play_intro(w: &mut World) {
    for d in (0..w.directors.len()).rev() {
        let next = default_group(w, d);
        let car = own_car(w, d);
        play_sequence(w, d, group::INTRO, next, car);
    }
}

/// 0x4eb7a0: every director is asked for group OUTRO, then for the cameras along the track (0x4e49b0), at the end of a race.
pub fn play_outro(w: &mut World) {
    for d in (0..w.directors.len()).rev() {
        let car = own_car(w, d);
        play_sequence(w, d, group::OUTRO, group::TV_TRACK, car);
    }
}

/// 0x4e49b0: films with a camera of a group as long as it wants, then with one of the group `next`. Without a camera of the first the second one
/// comes at once.
fn play_sequence(w: &mut World, d: usize, first: i32, next: i32, car: Option<CarId>) {
    if w.directors[d].enabled != 1 {
        return;
    }
    let Some(camera) = find(w, d, None, &[first]) else {
        if let Some(camera) = find(w, d, None, &[next]) {
            activate(w, d, camera, false);
        }
        if let Some(car) = car {
            follow(w, d, car);
        }
        return;
    };
    w.directors[d].sequence_running = 1;
    w.directors[d].sequence_group = first;
    activate(w, d, camera, false);
    let director = &mut w.directors[d];
    (director.repeat, director.next_subject, director.next_group) = (0, car, next);
}

/// 0x4e4b10: the sequence ends in the first tick that begins after the time of its camera.
fn update_sequence(w: &mut World, d: usize) {
    let Some(camera) = active_cameras(w, d).last().copied() else {
        return;
    };
    let c = &w.cameras[camera.i()];
    if c.duration >= c.time {
        return;
    }
    let director = &w.directors[d];
    let plays = director.plays_done + 1;
    if plays >= director.plays_wanted && director.repeat != 1 {
        end_sequence(w, d);
        return;
    }
    if let Some(next) = find(w, d, Some(camera), &[director.sequence_group]) {
        activate(w, d, next, false);
    }
    w.directors[d].plays_done = plays;
}

/// 0x4e4a70: ends the running sequence.
pub fn end_sequence(w: &mut World, player: usize) {
    let director = &mut w.directors[player];
    director.sequence_running = 0;
    let (group, car) = (director.next_group, director.next_subject);
    let next = find(w, player, None, &[group]);
    if let Some(car) = car {
        follow(w, player, car);
    }
    if let Some(next) = next {
        activate(w, player, next, false);
    }
}

/// 0x4ebc60: only the views of this player's director stay on.
pub fn single_view(w: &mut World, player: usize) {
    for d in (0..w.directors.len()).rev() {
        let director = &mut w.directors[d];
        if director.player == player as i32 {
            // 0x4e5bf0
            director.enabled = 1;
            follow_own_car(w, d);
        } else {
            // 0x4e5c10
            (director.enabled, director.sequence_running, director.subject) = (0, 0, None);
        }
    }
}

/// 0x4ebc00: TV mode of all directors.
pub fn set_tv_mode(w: &mut World, tv: bool, automatic_subject: bool) {
    for d in (0..w.directors.len()).rev() {
        tv::set_mode(w, d, tv, automatic_subject);
    }
}

/// 0x4e4e40 for the director of a player: another car. `transition`: the RELAY hand-over (0x4e3390).
pub fn change_subject(w: &mut World, player: usize, car: CarId, transition: bool) {
    follow(w, player, car);
    if transition {
        hand_over(w, player);
    }
}

/// 0x4e4e40.
fn follow(w: &mut World, d: usize, car: CarId) {
    let director = &w.directors[d];
    if director.enabled != 1 || director.subject == Some(car) {
        return;
    }
    let followed = w.directors.iter().any(|d| d.subject == Some(car));
    let director = &mut w.directors[d];
    director.subject_time = 0.0;
    if !followed && director.subject.is_some() {
        director.previous_subject = director.subject;
    }
    director.subject = Some(car);
    director.tv_camera_chosen = 0;
    for camera in active_cameras(w, d) {
        if w.cameras[camera.i()].reset_position == 1 {
            aim::activate(w, camera, false);
        }
        if w.cameras[camera.i()].reset_type == 1 {
            aim::reset_type(w, camera);
        }
    }
}

/// 0x4e3390: blends from the old car's view to that of the new one, unless they are far apart or a replay is watched.
fn hand_over(w: &mut World, d: usize) {
    if w.clock.replay_mode == replay_mode::PLAYING {
        return;
    }
    if matches!(active_group(w, d), Some(group::REVERSE_BONNET | group::REVERSE_CHASE)) {
        toggle_look_behind(w, d);
    }
    let director = &w.directors[d];
    let (Some(new), Some(old)) = (director.subject, director.previous_subject) else {
        return;
    };
    let [new, old] = [new, old].map(|car| car_centre(&w.cars[car.i()]));
    if old.minus(new).length() > HAND_OVER_RANGE {
        return;
    }
    if let Some(camera) = find(w, d, None, &[group::SUBJECT_TRANSITION]) {
        activate(w, d, camera, false);
    }
}

/// 0x4e59d0: back to the driving camera when the hand-over is done.
fn finish_hand_over(w: &mut World, d: usize) {
    let Some(camera) = w.directors[d].active else { return };
    let done = |b: &Option<Box<crate::world::camera::Blend>>| b.as_ref().is_some_and(|b| b.left <= 0.0);
    if w.cameras[camera.i()].subtype == crate::world::camera::subtype::SUBJECT_TRANSITION
        && done(&w.cameras[camera.i()].transition)
        && done(&w.mountings[camera.i()].transition)
        && let Some(driving) = w.directors[d].previous
    {
        activate(w, d, driving, false);
    }
}

/// 0x4eba00: the key of a player for the next view. It does nothing once his car is not his any more. When only one view of two is on, it acts
/// there.
pub fn request_next_view(w: &mut World, player: usize) {
    if let Some(Some(car)) = w.session.players.get(player)
        && w.cars[car.i()].control != car::control::PLAYER_ACTIVE
    {
        return;
    }
    let d = if enabled(w) == 1 && w.directors.len() > 1 {
        w.directors.iter().position(|d| d.enabled == 1)
    } else {
        Some(player)
    };
    if let Some(director) = d.and_then(|d| w.directors.get_mut(d)) {
        director.pending = ViewRequest::ChangeView;
    }
}

/// 0x4eb970: the key to look behind, held or not.
pub fn request_look_behind(w: &mut World, player: usize, held: bool) {
    if player >= w.directors.len() {
        return;
    }
    let behind = matches!(
        active_group(w, player),
        Some(group::REVERSE_BONNET | group::REVERSE_CHASE)
    );
    if behind != held {
        w.directors[player].pending = ViewRequest::LookBehind;
    }
}

/// 0x4ebb00: the view of the other player's car, when a race of two is shown in one view.
pub fn show_other_player(w: &mut World) {
    if enabled(w) != 1 || w.directors.len() < 2 {
        return;
    }
    if let Some(d) = w.directors.iter().position(|d| d.enabled == 1) {
        // the list begins with the director made last
        let next = if d == 0 { w.directors.len() - 1 } else { d - 1 };
        single_view(w, w.directors[next].player as usize);
    }
}

/// 0x4e3140.
fn next_view(w: &mut World, d: usize) {
    let Some(camera) = w.directors[d].active else { return };
    if matches!(
        w.cameras[camera.i()].group,
        group::REVERSE_BONNET | group::REVERSE_CHASE
    ) {
        return;
    }
    if w.clock.replay_mode == replay_mode::PLAYING {
        tv::next_view(w, d, camera);
        return;
    }
    let next = driving_view_after(w, d, camera);
    tv::set_mode(w, d, false, false);
    if let Some(next) = next {
        activate(w, d, next, true);
    }
}

/// 0x4e2f30: the next driving view. The high one does not exist on a split screen.
fn driving_view_after(w: &World, d: usize, camera: CameraId) -> Option<CameraId> {
    let groups: &[i32] = if w.directors.len() > 1 {
        &[group::BONNET, group::CHASE_LOW]
    } else {
        &[group::BONNET, group::CHASE_HIGH, group::CHASE_LOW]
    };
    find(w, d, Some(camera), groups)
}

/// 0x4e3080.
fn toggle_look_behind(w: &mut World, d: usize) {
    let to = match active_group(w, d) {
        Some(group::BONNET) => find(w, d, w.directors[d].active, &[group::REVERSE_BONNET]),
        Some(group::CHASE_HIGH | group::CHASE_LOW) => find(w, d, w.directors[d].active, &[group::REVERSE_CHASE]),
        Some(group::REVERSE_BONNET | group::REVERSE_CHASE) => w.directors[d].previous,
        _ => return,
    };
    if let Some(to) = to {
        activate(w, d, to, false);
    }
}

/// 0x4e5e90: films with a camera from now on, unless it does already.
fn activate(w: &mut World, d: usize, camera: CameraId, store: bool) {
    let director = &mut w.directors[d];
    if director.active == Some(camera) {
        return;
    }
    if director.active.is_some() {
        director.previous = director.active;
    }
    for old in active_cameras(w, d) {
        w.cameras[old.i()].next_active = None;
    }
    // 0x4e4270, 0x4e5f50: the camera with the second one that belongs to it
    let second = find(w, d, None, &[w.cameras[camera.i()].secondary_group]);
    if let Some(second) = second {
        aim::activate(w, second, false);
        w.cameras[second.i()].next_active = None;
    }
    w.directors[d].active = Some(camera);
    w.cameras[camera.i()].next_active = second;
    for camera in active_cameras(w, d) {
        aim::activate(w, camera, store);
    }
}

/// 0x4e2e30: the next camera after `start` whose group is one of `groups`; from the first one on without `start`.
fn find(w: &World, d: usize, start: Option<CameraId>, groups: &[i32]) -> Option<CameraId> {
    let own = cameras_of(w, d);
    let wanted = |i: &usize| {
        let group = w.cameras[*i].group;
        group != 0 && groups.contains(&group)
    };
    let found = match start {
        None => own.into_iter().find(wanted),
        Some(start) => (start.i() + 1..own.end).chain(own.start..start.i()).find(wanted),
    };
    found.map(CameraId::new)
}

/// The cameras of a director.
fn cameras_of(w: &World, d: usize) -> std::ops::Range<usize> {
    let count = w.cameras.len() / w.directors.len().max(1);
    d * count..(d + 1) * count
}

fn director_index(w: &World, camera: CameraId) -> usize {
    camera.i() / (w.cameras.len() / w.directors.len())
}

fn director_of(w: &World, camera: CameraId) -> &Director {
    &w.directors[director_index(w, camera)]
}

/// The camera that films and the second one with it.
fn active_cameras(w: &World, d: usize) -> Vec<CameraId> {
    std::iter::successors(w.directors[d].active, |c| w.cameras[c.i()].next_active).collect()
}

fn active_group(w: &World, d: usize) -> Option<i32> {
    w.directors[d].active.map(|c| w.cameras[c.i()].group)
}

/// 0x4ebcd0: number of views.
fn enabled(w: &World) -> usize {
    w.directors.iter().filter(|d| d.enabled == 1).count()
}

/// 0x4e5cc0: group of the view with which the player drives.
fn default_group(w: &World, d: usize) -> i32 {
    match w.settings[w.directors[d].player as usize].camera {
        group::CHASE_HIGH if w.flow.flow == SPLIT_SCREEN => group::CHASE_LOW,
        setting => setting,
    }
}

/// 0x4d5460, 0x4d90f0: the camera to which the intro leads. Its end is always behind the car.
fn driving_camera(w: &World, camera: CameraId) -> Option<CameraId> {
    let d = director_index(w, camera);
    let group = match default_group(w, d) {
        group::CHASE_HIGH => group::CHASE_HIGH,
        _ => group::CHASE_LOW,
    };
    find(w, d, None, &[group])
}

/// 0x4e4d90: the car that the player drives, or drove until the end of the race.
fn own_car(w: &World, d: usize) -> Option<CarId> {
    let player = w.directors[d].player;
    let mut cars = w.car_order.iter().copied();
    cars.find(|c| w.clock.attract_demo == 0 && w.drivers[c.i()].player == player)
}

/// 0x4e4350: the player's car, or in the demo the one at his place in the order of the cars (0x4e4fa0).
fn follow_own_car(w: &mut World, d: usize) {
    let place = w.directors[d].player as usize;
    if let Some(car) = own_car(w, d).or(w.car_order.get(place).copied()) {
        follow(w, d, car);
    }
}

/// 0x4e4ba0: place of a player's ears: the axes of his camera, and the speed of the car that it follows. `None` when his view is off; the ears then
/// stay where they were.
pub fn listener(w: &World, player: usize) -> Option<(Mat, Vec3)> {
    let director = w.directors.get(player).filter(|d| d.enabled == 1)?;
    let camera = director.active?;
    Some((w.cameras[camera.i()].matrix, w.mountings[camera.i()].velocity))
}

/// 0x4ebd30: the eye of a player, also when his view is off.
pub fn eye(w: &World, player: usize) -> Option<Vec3> {
    let camera = w.directors.get(player)?.active?;
    Some(w.cameras[camera.i()].matrix.pos)
}

/// The views for the renderer (0x4d5e40, 0x51a710).
pub fn views(w: &World) -> Vec<View> {
    let single = enabled(w) == 1;
    let shown = w.directors.iter().filter(|d| d.enabled == 1);
    shown
        .filter_map(|d| {
            let camera = &w.cameras[d.active?.i()];
            let car = d.subject?;
            // 0x4d4dd0
            let [x0, y0, x1, y1] = d.views[usize::from(!single)];
            let place = |part: f32, from: f32, to: f32| (r(part) * (r(to) - from) + from).s();
            let part = camera.viewport;
            // the boost blur, 0x51b740
            let drives = matches!(camera.group, group::BONNET | group::CHASE_HIGH | group::CHASE_LOW);
            Some(View {
                player: d.player as u8,
                rect: [
                    place(part[0], x0, x1),
                    place(part[1], y0, y1),
                    place(part[2], x0, x1),
                    place(part[3], y0, y1),
                ],
                camera: camera.matrix,
                fov: camera.fov,
                free: None,
                group: camera.group,
                cut: false,
                car: car.i() as u8,
                hide_own_car: camera.subject_visible == 0,
                // 0x4e3a00
                depth_of_field: w.directors.len() == 1 && d.post_effects[0] == 1,
                boost_blur: if drives && w.session.paused == 0 {
                    w.cars[car.i()].flame
                } else {
                    0.0
                },
                streaks: w
                    .effects
                    .streak_views
                    .get(d.player as usize)
                    .filter(|s| s.on != 0)
                    .map_or(0.0, |s| s.strength),
            })
        })
        .collect()
}
