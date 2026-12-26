//! A race of the port that goes on from an image of the original, and the comparison of all its numbers.

use fr3_base::mem::{Field, differences};
use fr3_sim::World;
use fr3_sim::effects;
use fr3_sim::world::Fader;

/// Differences of two worlds, without what is not state.
pub fn compare(w: &World, want: &World) -> Vec<String> {
    let mut w = w.clone();
    // an image does not tell what is left in a free fader
    w.faders
        .iter_mut()
        .filter(|f| f.active == 0)
        .for_each(|f| *f = Fader::zero());
    // nor what a prop has left in its slot (`race::renumber` clears it in the image)
    for s in w.slots.iter_mut().filter(|s| s.in_use == 0) {
        (s.radius, s.flag_1f8, s.control_type, s.gear) = (0.0, 0, 0, 0);
        (s.rpm, s.value_230, s.value_238, s.value_23c) = (0.0, 0.0, 0.0, 0.0);
    }
    let mut d = differences(&w, want);
    // length of a frame of the machine; clocks of the HUD's stunt lines, which are not of the simulation
    const OTHERS: [&str; 4] = ["clock.frame_dt", ".drift[", ".wheelspin[", ".air_time["];
    // nor what the last race with props has left in a body and a slot that nothing uses
    let unused = |w: &World, line: &str| {
        let slot = ["bodies[", "slots["].iter().find_map(|p| line.strip_prefix(p));
        let slot = slot.and_then(|l| l.split_once(']'));
        let body = slot.and_then(|(n, _)| w.bodies[n.parse::<usize>().unwrap()].as_ref());
        body.is_some_and(|b| b.active == 0 && b.prop.is_none())
    };
    d.retain(|d| !(unused(&w, d) && unused(want, d)));
    d.retain(|d| {
        !d.contains("area_light: present absent") && !OTHERS.iter().any(|b| d.contains(b)) && !is_tiny_sine(d)
    });
    d
}

/// Sine and cosine of a tiny angle are the next numbers below the angle and 1 on a real x87 that rounds toward zero (checked on the hardware); the emulator gives the
/// angle itself, and 1.
fn is_tiny_sine(line: &str) -> bool {
    let Some((path, values)) = line.split_once(": ") else {
        return false;
    };
    let mut values = values.split(' ').filter_map(|v| v.parse::<f32>().ok());
    let (Some(got), Some(want)) = (values.next(), values.next()) else {
        return false;
    };
    let one_less = got.to_bits() + 1 == want.to_bits();
    let tiny = path.ends_with("wheel.direction[0]") && want.abs() < 1e-4;
    one_less && (tiny || path.ends_with("wheel.direction[2]") && want == 1.0)
}

/// What goes on from race to race in the original, or was never set there: clock, generators, pools of the effects. The image was taken before a picture, the port has
/// the state of the picture at the end of its ticks.
pub fn adopt(w: &mut World, want: &World) {
    (w.clock.game_time, w.rng) = (want.clock.game_time, want.rng.clone());
    let own = std::mem::replace(&mut w.effects, want.effects.clone());
    w.effects.sun = own.sun;
    w.effects.light_areas = own.light_areas;
    w.effects.texture_colours = own.texture_colours;
    for (light, own) in [
        (&mut w.effects.car_lights, own.car_lights),
        (&mut w.effects.ghost_lights, own.ghost_lights),
    ] {
        assert_eq!(light.len(), own.len(), "lights of the image and of the port");
        let image = std::mem::replace(light, own);
        for (own, image) in light.iter_mut().zip(image) {
            // a car that starts outside of the areas keeps numbers of the race before that nobody reads; in the picture that the image does not know yet it may
            // have come into one
            if own.area.is_none() || image.area_light.is_some() {
                own.from = image.from;
            }
            if own.area.is_none() {
                (own.to, own.mix) = (image.to, image.mix);
            }
        }
    }
    let seen: Vec<_> = w.cars.iter().map(|c| c.visible).collect();
    for (own, want) in w.cars.iter_mut().zip(&want.cars) {
        (own.hubs, own.wheel_spin) = (want.hubs, want.wheel_spin);
        (own.spoiler, own.brake_flare, own.visible) = (want.spoiler, want.brake_flare, want.visible);
        for (own, want) in own.wheel_effects.iter_mut().zip(&want.wheel_effects) {
            for (own, want) in own.iter_mut().zip(want.iter()) {
                let ground = own.ground;
                *own = want.clone();
                own.ground = ground;
            }
        }
    }
    if !w.draws {
        return;
    }
    effects::after_tick(w);
    if w.ticks == 0 {
        // the image is older than the first picture, which looks for the cars after that
        let cars = w.cars.iter_mut().zip(seen);
        cars.for_each(|(car, seen)| car.visible = seen);
    }
}
