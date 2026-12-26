//! Moving parts of the drawn cars: hubs, wheels, lamps, exhaust flames, spoiler (`render-cars.md` 3), and their opacity (9).

use crate::world::{CarId, World};
use fr3_api::draw::WheelDraw;
use fr3_base::{Real, r};

/// Turn of a wheel in radians for one rpm in one second.
const RPM: f32 = 0.104_719_76;
/// From this turn on the blurred wheel is shown, rpm (0x55d1d4).
const BLURRED: f32 = 200.0;
/// The brake flare is gone after 1 / this, s.
const FLARE: f32 = 6.5;
/// The spoiler goes up above this speed, m/s (0x55d1d8), to this angle, rad.
const FAST: f32 = 25.0;
const RAISED: f32 = 0.5;
/// Ends of the four pictures of the exhaust flame after its start, s (0x55d25c ..), and its whole time.
const FLAMES: [Real; 4] = [
    Real::new(1.0 / 30.0),
    Real::new(2.0 / 30.0),
    Real::new(0.1),
    Real::new(0.133_333_333_333_333_3),
];
const FLAME_TIME: f32 = 0.166_666_67;

/// Reverse gear.
const REVERSE: i8 = -1;

/// The lamps of a car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lamps {
    /// `BRAKE_LIGHTS_ON` instead of `BRAKE_LIGHTS_OFF`.
    pub brake: bool,
    /// `REVERSE_LIGHTS_ON` instead of `REVERSE_LIGHTS_OFF`.
    pub reverse: bool,
}

/// 0x4dc890: which lamps of a car are lit.
pub fn lamps(w: &World, car: CarId) -> Lamps {
    let m = &w.models[car.i()];
    let reverse = m.gear == REVERSE;
    let only_handbrake = m.handbrake > 0.0 && m.brake == 0.0;
    Lamps {
        brake: w.cars[car.i()].brake_lights != 0 && !reverse && !only_handbrake,
        reverse,
    }
}

/// 0x4dcd10: number of the exhaust flame mesh that is shown, 1..=4, or 0.
pub fn exhaust_flame(w: &World, car: CarId) -> u8 {
    let left = w.slots[car.i()].flame_timer;
    if left <= 0.0 || !w.cars[car.i()].has_flames {
        return 0;
    }
    let gone = FLAME_TIME - r(left);
    FLAMES.iter().position(|&end| gone < end).map_or(0, |i| i as u8 + 1)
}

/// Pose of a wheel and its hub for the renderer (0x4dc760). Behind the pause menu every wheel is the sharp one, however fast the car was (0x4dc84d); the pause of a
/// network race (0x49f1c0), which stops nothing, leaves them alone.
pub fn wheel(w: &World, car: CarId, i: usize) -> WheelDraw {
    let (c, s) = (&w.cars[car.i()], &w.slots[car.i()]);
    let own = w.body(car).points[i].wheel.as_ref();
    let stopped = w.session.paused != 0 && !w.network.paused;
    WheelDraw {
        travel: s.wheel_travel[i],
        steer: s.wheel_steer[i],
        camber: s.wheel_camber[i],
        spin: c.wheel_spin[i],
        moving: !stopped && own.is_some_and(|w| w.rpm.abs() > BLURRED),
    }
}

/// 0x4df0d0, 0x4dc1e0: puts the drawn car where the car is and poses its parts after a tick; `dt` = length of the tick, 0 when the car is made.
pub fn pose(w: &mut World, car: CarId, dt: f32) {
    let i = car.i();
    if let Some(l) = w.effects.car_lights.get_mut(i) {
        l.place = w.cars[i].picture_matrix().pos;
    }
    let record = w.cars[i].record.map(|c| &w.db.cars[c.i()]);
    let setup = record.and_then(|c| c.setup).map(|s| &w.db.setups[s.i()]);
    let s = &w.slots[i];
    let c = &mut w.cars[i];
    let step = r((r(dt) * RPM).s());
    for wheel in 0..4 {
        let axle = wheel / 2;
        let tyre = record.and_then(|c| c.tyres[axle]);
        let radius = tyre.map_or(0.0, |t| w.db.tyres[t.i()].radius);
        // 0x4dc6e0; z stays where the model has it
        let spacing = setup.map_or(0.0, |s| s.wheel_spacing[axle]);
        let hub = &mut c.hubs[wheel];
        hub.y = (r(s.wheel_travel[wheel]) + radius).s();
        if spacing != 0.0 {
            hub.x = if wheel % 2 == 0 { -spacing } else { spacing };
        }
        c.wheel_spin[wheel] = turn(c.wheel_spin[wheel], (r(s.wheel_rpm[wheel]) * step).s());
    }
    if lamps(w, car).brake {
        w.cars[i].brake_flare = 1.0;
    } else if w.cars[i].brake_flare > 0.0 {
        let flare = (r(w.cars[i].brake_flare) - r(dt) * FLARE).s();
        w.cars[i].brake_flare = flare.clamp(0.0, 1.0);
    }
    super::exhaust::smoke(w, car);
    if w.cars[i].has_spoiler {
        spoiler(w, car, dt);
    }
}

/// 0x4dc7ba: turns a wheel, -pi..=pi.
fn turn(spin: f32, by: f32) -> f32 {
    // the exe's own constants, with twelve digits
    #[allow(clippy::approx_constant)]
    const ROUND: Real = Real::new(6.283_185_307_18);
    #[allow(clippy::approx_constant)]
    const HALF: Real = Real::new(-3.141_592_653_59);
    let mut spin = (r(spin) + by).s();
    while spin > std::f32::consts::PI {
        spin = (r(spin) - ROUND).s();
    }
    while r(spin) < HALF {
        spin = (r(spin) + ROUND).s();
    }
    spin
}

/// 0x4dc480: raises the spoiler at speed, 1 rad/s.
fn spoiler(w: &mut World, car: CarId, dt: f32) {
    let forwards = w.models[car.i()].gear > 0;
    let c = &mut w.cars[car.i()];
    let target = if c.speed > FAST && forwards { RAISED } else { 0.0 };
    let way = (r(target) - c.spoiler).s();
    let most = way.abs();
    let step = if dt < most { dt } else { most };
    let step = if way < 0.0 { -step } else { step };
    c.spoiler = (r(c.spoiler) + step).s();
}

/// 0x5152f0: the opacity byte that the render object got when it was drawn last. The original sets it for both views one after the other, also when there
/// is only one player: it is always that of the second view, which no camera of a single player fades.
///
/// A tick that draws comes here before its cameras have published the opacity anew, so what is published belongs to the picture before.
pub fn opacity_byte(w: &World, car: CarId) -> u8 {
    let c = &w.cars[car.i()];
    let o = if w.draws { c.view_opacity[1] } else { c.opacity_drawn };
    if o < 1.0 { (r(o) * 255.0f32).to_i32() as u8 } else { 255 }
}
