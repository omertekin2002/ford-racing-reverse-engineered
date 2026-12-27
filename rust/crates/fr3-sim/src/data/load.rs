//! The vehicle databases as the simulation keeps them: made from the records of `fr3-formats`, and SURFACE.DAT.

use crate::world::records::*;
use fr3_formats::data::cars::{self, Databases};
use fr3_formats::data::scanner::Result;
use fr3_formats::data::{Files, tracks::surfaces};

/// Moves the named fields of a record into another struct.
macro_rules! pick {
    ($from:expr => $to:ident { $($field:ident),* $(,)? }) => {{
        let from = $from;
        $to { $($field: from.$field,)* }
    }};
}

/// All records, linked. They stand in the order of the files; the original links all but the cars in reverse, which matters where a search takes the
/// first of several (body of a prop): walk [`Records::bodies`] backwards there.
pub(super) fn records(text: Files) -> Result<Records> {
    let db = Databases::load(text)?;
    Ok(Records {
        cars: db.cars.into_iter().map(car).collect(),
        setups: db.setups.into_iter().map(setup).collect(),
        controls: db.controls.into_iter().map(control).collect(),
        brakes: db.brakes,
        bodies: db.bodies.into_iter().map(body).collect(),
        engines: db.engines.into_iter().map(engine).collect(),
        gearboxes: db.gearboxes,
        materials: db.materials.into_iter().map(material).collect(),
        tyres: db.tyres.into_iter().map(tyre).collect(),
        surfaces: surfaces(text)?,
    })
}

fn car(from: cars::Car) -> CarRecord {
    pick!(from => CarRecord {
        index, name, class, time_class, top_speed, ai_lateral_grip, camera_sphere, body, brakes, setup, control, engine, gearbox, tyres,
    })
}

fn setup(from: cars::Setup) -> Setup {
    pick!(from => Setup {
        name, gear_rows, relaxation_length, ratios, brake_distribution, aerofoil_angles, ground_clearance, anti_roll, anti_dive, spring_moe, damping,
        natural_length, inverse_natural_length, min_extension, max_extension, upper_tie, lower_tie, inner_tie_spacing, outer_tie_spacing,
        wheel_spacing, toe_in, ballast_position, ballast_mass,
    })
}

fn control(from: cars::Control) -> Control {
    pick!(from => Control {
        name, angle_factor, rate_factor, dpad_input, joypad_input, wheel_input, wheel_angle, steering_angle, steering_angle_max_speed,
        steering_speed, steering_speed_max_speed, steering_return_speed,
    })
}

fn body(from: cars::BodyRecord) -> BodyRecord {
    pick!(from => BodyRecord {
        generic, name, parent, masses, aerofoils, spheres, drag_factor, downforce_factor, mass_factor, dimensions,
    })
}

fn engine(from: cars::Engine) -> Engine {
    pick!(from => Engine {
        name, fuel_cutoff, engine_braking, torque_modifier, roughness, peak_rpm, max_rpm, capacity, tickover_rpm, torque, max_turbo_pressure,
        flywheel_mass, flywheel_radius, accelerator_speed, turbos, cylinders, aspiration, turbo_mass, inverse_turbo_mass, max_delta_fuelflow,
    })
}

fn material(from: cars::Material) -> Material {
    pick!(from => Material { name, sparkable, moveable, mass_scaling_factor })
}

fn tyre(from: cars::Tyre) -> Tyre {
    pick!(from => Tyre {
        name, parent, road_grip, offroad_grip, wet_grip_percentage, grip_depth, radius, patch_length, width, mass, inverse_mass, inverse_radius,
        rolling_resistance, longitudinal, lateral, vertical_load, camber_thrust,
    })
}
