//! Particles, tyre smoke, dirt, skid marks, sparks, snow, leaves, blur, streaks (`effects.md`), and the moving parts and the light of the drawn cars
//! (`render-cars.md` 3, 6, 9). Owner: sim-effects.
//!
//! | when | what |
//! |---|---|
//! | a race is made | [`create`] for the track, then [`create_car`] for each car, before the first [`parts::pose`]; [`carry_on`] after a race before |
//! | update of a car | [`exhausts`], [`wheels`], or [`car_off`] when it is out |
//! | a contact | [`sparks`] |
//! | once per tick, after all entities | [`update`] |
//! | after that, before the cameras | [`after_tick`]: what the original does when it draws |
//! | for the renderer | [`draw`] |

pub mod colour;
pub mod draw;
mod exhaust;
pub mod files;
pub mod leaves;
pub mod light;
pub mod particles;
pub mod parts;
pub mod skids;
pub mod snow;
pub mod sparks;
pub mod streaks;
pub mod wheels;

use crate::data::{CarModel, EffectSet};
use crate::world::car::Exhaust;
use crate::world::effects::{Effects, Particles};
use crate::world::{CarId, World};
use fr3_base::mem::Field;
use fr3_base::rng::{Lcg, Lcg16};
use fr3_base::{Vec3, r};

pub use draw::draw;

/// The number of an effect that must exist. A missing one stops the original too.
fn effect(e: &Effects, name: &str) -> usize {
    particles::find(&e.defs, name).unwrap_or_else(|| panic!("no effect {name} in EFFECTS/INCLUDE.INC"))
}

/// The eye of each player's view (0x4ebd30).
fn eyes(w: &World) -> [Option<Vec3>; 2] {
    std::array::from_fn(|player| {
        let director = w.directors.iter().find(|d| d.player == player as i32)?;
        Some(w.cameras[director.active?.i()].matrix.pos)
    })
}

/// 0x514f60, once per tick after all entities.
pub fn update(w: &mut World) {
    let eyes = eyes(w);
    let dt = w.clock.tick_dt;
    let (e, engine) = (&mut w.effects, &mut w.rng.engine);
    if !e.no_particles {
        e.particles.update(&mut particles::Births {
            defs: &e.defs,
            rng: &mut w.rng.particles,
            share: e.share,
            counter: &mut e.share_counter,
            camera: eyes[0],
            dt,
        });
    }
    for (snow, eye) in e.snow.iter_mut().zip(eyes) {
        if let Some(eye) = eye {
            snow::update(snow, engine, eye, dt);
        }
    }
    sparks::update(&mut e.sparks, dt);
    leaves::update_boxes(&mut e.leaf_boxes, engine, &eyes, dt);
    leaves::update_thrown(&mut e.thrown, dt);
    streaks::update(&mut e.streaks, dt);
    e.blur_phase = (r(e.blur_phase) + dt).s();
}

/// What the original changes while it draws the cars after a tick (0x514ac0, then 0x4df0d0 for each car): light, parts, exhaust smoke.
pub fn after_tick(w: &mut World) {
    light::update(w);
    for car in w.car_updates.clone() {
        parts::pose(w, car, w.clock.tick_dt);
    }
    // 0x4e2090
    for (l, ghost) in w.effects.ghost_lights.iter_mut().zip(&w.ghosts) {
        l.place = ghost.matrix.pos;
    }
}

/// 0x517930: wheel effects of a car, at the end of its update.
pub fn wheels(w: &mut World, car: CarId) {
    wheels::update(w, car);
}

/// 0x4e06b0: boost flame of a car. (Its exhaust smoke belongs to the picture: [`after_tick`].)
pub fn exhausts(w: &mut World, car: CarId) {
    exhaust::flame(w, car);
}

/// 0x4dcee0: switches all emitters of a car off.
pub fn car_off(w: &mut World, car: CarId) {
    let c = &w.cars[car.i()];
    let p = &mut w.effects.particles;
    for wheel in c.wheel_effects.iter().flat_map(|w| w.iter()) {
        if let Some(group) = wheel.group {
            p.group_off(group);
        }
    }
    for id in c.boost_emitters.iter().chain(&c.exhaust_emitters) {
        if let Some(e) = p.emitter(*id) {
            e.off();
        }
    }
}

/// 0x46bd50: sparks at a contact.
pub fn sparks(w: &mut World, contact: Vec3, up: Vec3, velocity: Vec3, ground: f32) {
    sparks::emit(&mut w.effects.sparks, &mut w.rng.engine, contact, up, velocity, ground);
}

/// 0x514f20 and 0x44d850, at program start, in the original's order: snow of two players, sparks, thrown leaves, streaks. The engine's generator
/// begins with the time of day there.
fn at_program_start(e: &mut Effects, rng: &mut Lcg) {
    e.snow = vec![snow::start(rng), snow::start(rng)];
    e.sparks = sparks::start(rng);
    e.thrown = leaves::ring(rng);
    e.streaks = streaks::start(rng);
    e.streak_views.iter_mut().for_each(|v| v.colour = 0xff00_0000);
}

/// The effects of a program that has just started, without a track. They go on by [`idle`] and into the first race by [`Before`].
pub fn first(rng: &mut Lcg) -> Effects {
    let mut e = Effects::zero();
    at_program_start(&mut e, rng);
    e
}

/// The race is taken down, and with it the emitters of its cars; those of the track too, but when the race is made again (`track_stays`).
pub fn taken_down(w: &World, track_stays: bool) -> Effects {
    let mut e = w.effects.clone();
    if !track_stays {
        e.particles = Particles::new();
        return e;
    }
    // the cars' groups were made after those of the track
    let of_cars = w.cars.iter().filter_map(|c| c.wheel_effects.as_ref());
    let first = of_cars
        .flat_map(|c| c.iter())
        .filter_map(|w| w.group)
        .map(|g| g.i())
        .min();
    let p = &mut e.particles;
    p.groups.truncate(first.unwrap_or(p.groups.len()));
    let emitters = p.groups.iter().map(|g| g.emitters.len()).sum();
    p.emitters.truncate(emitters);
    p.order.retain(|g| g.i() < p.groups.len());
    e
}

/// 0x514f60 in a pass without a race: sparks and leaves of the last race end behind the menus, streaks and blur go on, and the sparks that
/// a race may use up are saved.
pub fn idle(e: &mut Effects, rng: &mut Lcg16, dt: f32) {
    if !e.no_particles {
        e.particles.update(&mut particles::Births {
            defs: &e.defs,
            rng,
            share: e.share,
            counter: &mut e.share_counter,
            camera: None,
            dt,
        });
    }
    sparks::update(&mut e.sparks, dt);
    leaves::update_thrown(&mut e.thrown, dt);
    streaks::update(&mut e.streaks, dt);
    e.blur_phase = (r(e.blur_phase) + dt).s();
}

/// What the race before has left behind.
#[derive(Clone, Debug)]
pub struct Before {
    /// Its effects.
    pub effects: Effects,
    /// The new race is the same made again (RESTART, RETRY, VIEW REPLAY; 0x461920): the track was not loaded anew.
    pub again: bool,
}

/// 0x469110, 0x46b450, 0x463120, 0x46f050: pools and emitters of the first race of the program. [`create_car`] follows for each car.
pub fn create(w: &mut World, set: &EffectSet) {
    create_after(w, set, None);
}

/// [`create`] for any race. Only the start of the program makes the flakes, the ring of sparks, the leaves that wheels threw up and the wedges of the speed streaks (0x514f20,
/// 0x436280): they, the phase of the blur and the count of the particles left out in split screen go on from race to race. The leaves that fall in boxes and the
/// clocks of the track's own emitters go on when the race is made again, since they come with the track.
pub fn create_after(w: &mut World, set: &EffectSet, before: Option<Before>) {
    let e = &mut w.effects;
    *e = Effects::zero();
    let mut leaf_boxes = None;
    let mut emitters = Particles::new();
    if let Some(Before { effects: old, again }) = before {
        (e.snow, e.sparks, e.thrown, e.streaks) = (old.snow, old.sparks, old.thrown, old.streaks);
        (e.blur_phase, e.share_counter) = (old.blur_phase, old.share_counter);
        e.no_particles = old.no_particles;
        for (new, old) in e.streak_views.iter_mut().zip(&old.streak_views) {
            new.colour = old.colour;
        }
        if again {
            leaf_boxes = Some(old.leaf_boxes);
            emitters = old.particles;
        }
    } else {
        at_program_start(e, &mut w.rng.engine);
    }
    e.defs = set.defs.clone();
    e.particles = Particles::new();
    for &(effect, position, direction, speed) in &set.emitters {
        let group = e.particles.add_group(&e.defs, &[effect]);
        let id = e.particles.groups[group.i()].emitters[0];
        if let Some(emitter) = e.particles.emitter(id) {
            emitter.position = position;
            (emitter.direction, emitter.speed) = (direction, speed);
            emitter.on = 1;
        }
        // those of a track that stays go on as they are, but without their particles
        let (own, i) = (&mut e.particles, group.i());
        if let (Some(id), Some(old), Some(place)) = (id, emitters.emitters.get(i), emitters.groups.get(i)) {
            own.emitters[id.i()] = old.clone();
            (own.groups[i].centre, own.groups[i].radius) = (place.centre, place.radius);
        }
    }
    for snow in &mut e.snow {
        snow::set_density(snow, set.snow);
    }
    e.leaf_boxes = leaf_boxes.unwrap_or_else(|| leaves::boxes(&set.leaf_boxes, &mut w.rng.engine));
    e.strips = skids::empty();
    e.car_lights = vec![Field::zero(); w.cars.len()];
    e.sun = set.sun.clone().unwrap_or_else(files::no_sun);
    e.light_areas = set.light_areas.clone();
    e.texture_colours = set.texture_colours.clone();
    // 0x49f847: with two humans every second particle is left out
    e.share = if w.flow.race.humans == 2 { 0.5 } else { 1.0 };
}

/// 0x518440 and 0x4de410: the emitters of a car and the parts of its model that move. The cars follow in the order in which they are made; then
/// `parts::pose(w, car, 0.0)` puts the parts in place when the body has settled (0x4de28f). When all cars stand on the grid, [`light::start`] finds their light.
pub fn create_car(w: &mut World, car: CarId, model: &CarModel) {
    let e = &mut w.effects;
    let c = &mut w.cars[car.i()];
    c.hubs = model.hubs;
    c.far_hubs = model.far_hubs;
    c.has_flames = model.has_flames;
    c.has_spoiler = model.has_spoiler;
    c.exhausts = model.exhausts.len() as i32;
    let point = |&(position, angles): &(Vec3, Vec3)| Exhaust { position, angles };
    c.exhaust_points = model.exhausts.iter().map(point).collect();
    c.wheel_effects = Some(wheels::create(e));
    let mut emitters = |name: &str, n: usize| {
        let effects = vec![effect(e, name); n];
        let group = e.particles.add_group(&e.defs, &effects);
        e.particles.groups[group.i()].emitters.clone()
    };
    c.boost_emitters.copy_from_slice(&emitters("BOOST", 2));
    if !c.exhaust_points.is_empty() {
        let n = c.exhaust_points.len().min(c.exhaust_emitters.len());
        c.exhaust_emitters[..n].copy_from_slice(&emitters("EXHAUST", n));
    }
}
