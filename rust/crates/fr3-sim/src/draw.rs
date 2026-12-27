//! Border to `fr3-render`: what the race looks like after a tick. Owner: sim-core; the parts come from
//! [`crate::camera::views`], [`crate::effects::draw`] and [`crate::track::ghost::draw`].

use crate::effects::parts;
use crate::modes::{raceline, tokens};
use crate::replay;
use crate::world::car::control;
use crate::world::modes::mode;
use crate::world::{CarId, World};
use crate::{camera, effects, session, track};
use fr3_api::draw::{CarDraw, Marker, PropDraw, PropModel, RaceDraw, View};
use fr3_base::{Mat, Real, r};

/// Subtype of the props that the track file brings; the others are cones of a mode.
const FROM_TRACK: i32 = 3;
/// Flow type of a race of two players on one screen.
const SPLIT_SCREEN: i32 = 3;
/// Flow type of a race between computers.
const NETWORK: i32 = 6;
/// Radians per degree, half: half an angle from degrees.
const HALF_DEGREE: Real = Real::new(std::f64::consts::PI / 360.0);

/// State of cars, props, views and effects after a tick (car parts: 0x4df0d0). A plain copy.
///
/// Cars that are out are not in it; nor does it say which cars a view leaves out because they are outside the picture.
pub fn race_draw(w: &World) -> RaceDraw {
    let views = camera::views(w);
    let mut racing_line = [Vec::new(), Vec::new()];
    for v in &views {
        if let Some(line) = racing_line.get_mut(usize::from(v.player)) {
            *line = raceline::drawn(w, w.cars[usize::from(v.car)].matrix.pos);
        }
    }
    let mut cars: Vec<_> = (w.car_updates.iter())
        .filter(|c| !w.cars[c.i()].hidden)
        .map(|&c| car(w, c, &views))
        .collect();
    cars.extend(track::ghost::draw(w));
    RaceDraw {
        tick: w.ticks,
        animation_dt: (Real::int(session::passes(w.clock.time_scale)) * w.clock.tick_dt).s(),
        paused: w.session.paused != 0,
        views,
        first_eye: (w.directors.iter())
            .find(|d| d.player == 0 && d.enabled != 1)
            .and_then(|d| Some(w.cameras[d.active?.i()].matrix.pos)),
        cars,
        props: props(w),
        effects: effects::draw(w),
        racing_line,
    }
}

/// A picture of a race whose ticks do not draw ([`World::draws`]), as FR3AddOns makes them between two ticks (P:8590): what the original
/// changes in the state while it draws goes by the cars and views that the picture shows, and by the time `dt` of the ticks since the picture before.
///
/// `seen`: the state of the last tick with cars and views where the picture has them.
pub fn picture(w: &mut World, seen: &RaceDraw, dt: f32) -> RaceDraw {
    let clock = (w.clock.tick_dt, w.clock.inverse_tick_dt);
    w.clock.set_tick(dt);
    // the plugin writes the places over those of the cars while it draws
    let mut real = Vec::new();
    for shown in seen.cars.iter().filter(|c| !c.ghost) {
        let car = &mut w.cars[usize::from(shown.car)];
        real.push((usize::from(shown.car), car.matrix, car.shown));
        (car.matrix, car.shown) = (shown.matrix, shown.matrix);
    }
    crate::tick::pose_picture(w);
    mark_cars(w, &seen.views);
    w.cars.iter_mut().for_each(|c| c.opacity_drawn = c.view_opacity[1]);
    let mut draw = race_draw(w);
    draw.views.clone_from(&seen.views);
    draw.paused = seen.paused;
    for (car, matrix, shown) in real {
        (w.cars[car].matrix, w.cars[car].shown) = (matrix, shown);
    }
    (w.clock.tick_dt, w.clock.inverse_tick_dt) = clock;
    draw
}

fn car(w: &World, car: CarId, views: &[View]) -> CarDraw {
    let c = &w.cars[car.i()];
    let entrants = &w.flow.race.participants;
    let entrant = entrants.iter().find(|p| p.grid_index == car.i() as i32);
    let lamps = parts::lamps(w, car);
    let body = w.body(car);
    CarDraw {
        car: car.i() as u8,
        ghost: false,
        record: c.record.map_or(0, |c| w.db.cars[c.i()].index as u16),
        livery: entrant.map_or(0, |p| p.livery as u8),
        matrix: *c.picture_matrix(),
        // the plugin sees from the distance that a car was put somewhere ([`camera::between`])
        cut: false,
        wheels: std::array::from_fn(|i| parts::wheel(w, car, i)),
        brake_lights: lamps.brake,
        brake_flare: c.brake_flare,
        reverse_lights: lamps.reverse,
        exhaust_flame: parts::exhaust_flame(w, car),
        spoiler: c.spoiler,
        opacity: c.view_opacity,
        // above the ground under the first wheel (0x4df0f1)
        height: (r(body.state.position[0].y) - body.points[0].ground.y).s(),
        marker: marker(w, car, views),
        name: (w.flow.flow == NETWORK && c.control == control::NETWORK && !c.network_name.is_empty())
            .then(|| c.network_name.clone()),
    }
}

/// 0x51bfd0 with 0x4dd7a0 and 0x4dd860: which view points at a car. Nobody does while a replay plays, and only the view of a human who still drives points at a
/// target.
fn marker(w: &World, car: CarId, views: &[View]) -> Option<Marker> {
    if w.clock.replay_mode == replay::mode::PLAYING {
        return None;
    }
    let others = || views.iter().filter(|v| usize::from(v.car) != car.i());
    let own = |v: &&View| w.cars[usize::from(v.car)].control == control::PLAYER_ACTIVE;
    let target = |v: &&View| match w.mode() {
        mode::DRAFTING => w.modes.drafting.target == Some(car),
        mode::RELAY => {
            let s = &w.modes.relay;
            let viewer = Some(CarId::new(v.car.into()));
            let slot = s.runner.iter().position(|&r| r == viewer);
            slot.is_some_and(|i| s.partner[i] == Some(car))
        }
        _ => false,
    };
    let at = |view: &View, player_icon| Marker {
        player_icon,
        view: view.player,
        phase: w.cars[car.i()].marker_phase,
    };
    if let Some(v) = others().filter(own).find(target) {
        return Some(at(v, false));
    }
    let human = w.flow.flow == SPLIT_SCREEN && w.cars[car.i()].control == control::PLAYER_ACTIVE;
    others().find(|_| human).map(|v| at(v, true))
}

fn props(w: &World) -> Vec<PropDraw> {
    let cones = || PropModel::Cone("MARKER_CONE".to_owned());
    let objects = w.props.iter().map(|p| PropDraw {
        model: if p.subtype == FROM_TRACK {
            p.look.clone()
        } else {
            cones()
        },
        matrix: p.matrix,
        visible: p.drawn,
    });
    let tokens = w.bonuses.iter().map(|b| PropDraw {
        model: if b.kind == tokens::kind::BAD {
            PropModel::BadToken
        } else {
            PropModel::Token
        },
        matrix: b.matrix,
        visible: b.flags & tokens::VISIBLE != 0,
    });
    objects.chain(tokens).collect()
}

/// 0x5154c0, at the start of a tick, where the original draws: which views have a car in the picture ([`crate::world::Car::visible`]). Only such cars throw up dust
/// and smoke.
///
/// It depends on the shape of the window: [`World::window`].
pub(crate) fn mark_visible_cars(w: &mut World) {
    mark_cars(w, &camera::views(w));
}

/// The same for these views.
pub(crate) fn mark_cars(w: &mut World, views: &[View]) {
    for v in views {
        // a bit for each kind of view of a player; only the main ones look for cars
        let bit = 1 << (2 * v.player);
        let picture = Picture::new(v, w.window);
        for (c, slot) in w.cars.iter_mut().zip(&w.slots) {
            c.visible &= !bit;
            if !c.hidden && picture.shows(&v.camera, c.picture_matrix().pos, slot.radius) {
                c.visible |= bit;
            }
        }
    }
}

/// The planes at the sides of a view, two pixels larger than the picture (0x43f300): cosine and sine of half the angles.
struct Picture {
    side: [f32; 2],
    top: [f32; 2],
}

impl Picture {
    /// 0x5167a0 with the plugin's rule for the shape of the window: the vertical angle is that of a 4:3 picture.
    fn new(view: &View, window: [u32; 2]) -> Self {
        let [left, top, right, bottom] = view.rect;
        let pixels = |size: u32, from: f32, to: f32| (Real::int(size as i32) * (r(to) - from) + 0.5).to_i32().max(1);
        let (width, height) = (pixels(window[0], left, right), pixels(window[1], top, bottom));
        let shape = if r(bottom) - top > 0.5 { 0.75 } else { 0.375 };
        let (up, across) = match view.free {
            None => {
                let up = (r(view.fov) * HALF_DEGREE).tan() * shape;
                (up, up * Real::int(width) / Real::int(height))
            }
            // the free camera has an angle from side to side
            Some(angle) => {
                let across = (r(angle) * HALF_DEGREE).tan();
                (across * Real::int(height) / Real::int(width), across)
            }
        };
        let plane = |tan: Real, pixels: i32| {
            let angle = tan.atan() * (2.0 / Real::int(pixels) + 1.0);
            [angle.cos().s(), angle.sin().s()]
        };
        Self {
            side: plane(across, width),
            top: plane(up, height),
        }
    }

    /// 0x43f470: a sphere touches the picture.
    fn shows(&self, camera: &Mat, centre: fr3_base::Vec3, radius: f32) -> bool {
        let p = camera.unrotate(centre.minus(camera.pos));
        let inside = |x: f32, [cos, sin]: [f32; 2]| r(x).abs() * cos - r(p.z) * sin <= radius;
        -radius <= p.z && inside(p.x, self.side) && inside(p.y, self.top)
    }
}

/// The rest of 0x514ac0, before each picture ([`effects::after_tick`] has the lights): the markers over the cars bounce, once in a second.
pub(crate) fn bounce_markers(w: &mut World) {
    let dt = (Real::int(session::passes(w.clock.time_scale)) * w.clock.tick_dt).s();
    for c in &mut w.cars {
        c.marker_phase = (r(c.marker_phase) - dt).s();
        while c.marker_phase < 0.0 {
            c.marker_phase = (r(c.marker_phase) + 1.0).s();
        }
    }
}
