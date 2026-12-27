//! Border to `fr3-audio`: the continuous state that is heard. One-shots are in [`crate::world::Output`]. Owner: sim-core.

use crate::world::camera::subtype;
use crate::world::{CarId, World};
use fr3_api::sound::{CarSound, Listener, RaceSound, WheelSound};
use fr3_base::{Vec3, vec3};

/// State of all cars and listeners after a tick, for the car sounds 0x4948d0 and the ambience.
///
/// [`RaceSound::animated`] stays empty: the animated objects of the track belong to the renderer, and who has both fills it in. The caller knows whether a
/// tick has just run.
pub fn race_sound(w: &World) -> RaceSound {
    RaceSound {
        ticked: false,
        cars: w.car_ids().map(|c| car(w, c)).collect(),
        listeners: listeners(w),
        mode: w.mode(),
        race_state: w.flow.race_state,
        animated: Vec::new(),
        tick_dt: w.clock.tick_dt,
    }
}

/// Where the players listen from.
pub fn listeners(w: &World) -> Vec<Listener> {
    (0..w.directors.len()).map(|d| listener(w, d)).collect()
}

fn car(w: &World, car: CarId) -> CarSound {
    let (c, m) = (&w.cars[car.i()], &w.models[car.i()]);
    let points = &w.body(car).points;
    CarSound {
        car: car.i() as u8,
        record: c.record.map_or(0, |c| w.db.cars[c.i()].index as u16),
        control: c.control,
        visible: !c.hidden,
        position: c.matrix.pos,
        velocity: c.velocity,
        rpm: c.rpm,
        speed: c.speed,
        top_speed: c.top_speed,
        gear: m.gear,
        load: m.sound_load,
        throttle: m.throttle,
        brake: m.brake,
        handbrake: m.handbrake,
        axle_rpm: m.axle_rpm,
        axle_speed: m.axle_speed,
        turbo: [m.turbo_speed, m.pressure],
        slipstream: m.slipstream,
        wheels: std::array::from_fn(|i| {
            let p = &points[i];
            let (slip, slip_angle) = p.wheel.as_ref().map_or((0.0, 0.0), |w| (w.slip, w.slip_angle));
            WheelSound {
                grounded: p.grounded != 0,
                surface: p.surface,
                slip,
                slip_angle,
                offset: c.matrix.rotate(far_hub(w, car, i)),
            }
        }),
        u: c.u,
    }
}

/// The place that the tyre sounds use, in car axes: the last node of the wheel's hub (0x495381: the list of car +0x288, entry [+0x284] - 1). It is posed like
/// the first one (0x4dc6e0): the height is the same, the width too when the setup gives one, the rest is as the model has it.
fn far_hub(w: &World, car: CarId, wheel: usize) -> Vec3 {
    let c = &w.cars[car.i()];
    let setup = c
        .record
        .and_then(|r| w.db.cars[r.i()].setup)
        .map(|s| &w.db.setups[s.i()]);
    let (posed, own) = (c.hubs[wheel], c.far_hubs[wheel]);
    let set = setup.is_some_and(|s| s.wheel_spacing[wheel / 2] != 0.0);
    vec3(if set { posed.x } else { own.x }, posed.y, own.z)
}

/// The ears of a player (0x4e4ba0, 0x4dad70). At the end of a race for two the views go off when a camera
/// of the track has just been chosen, which never takes its place: the ears stay at the camera before it.
fn listener(w: &World, director: usize) -> Listener {
    let d = &w.directors[director];
    let Some(camera) = d.active else {
        return Listener::default();
    };
    let c = &w.cameras[camera.i()];
    Listener {
        car: d.subject.map_or(u8::MAX, |car| car.i() as u8),
        camera: c.matrix,
        velocity: w.mountings[camera.i()].velocity,
        trackside: matches!(c.subtype, subtype::ARTIST_TRACK | subtype::TRACK),
        off: d.enabled != 1,
    }
}
