//! The vehicle databases as the simulation keeps them: made from the records of `fr3-formats`, and SURFACE.DAT (0x523440).

use crate::world::records::*;
use fr3_base::mem::Field;
use fr3_formats::data::cars::Databases;
use fr3_formats::data::names;
use fr3_formats::data::scanner::{Error, Result, Scanner, Tag, Tags};

/// Content of a file by its path.
type Files<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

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

fn car(from: fr3_formats::data::cars::Car) -> CarRecord {
    pick!(from => CarRecord {
        index, name, class, time_class, top_speed, ai_lateral_grip, camera_sphere, body, brakes, setup, control, engine, gearbox, tyres,
    })
}

fn setup(from: fr3_formats::data::cars::Setup) -> Setup {
    pick!(from => Setup {
        name, gear_rows, relaxation_length, ratios, brake_distribution, aerofoil_angles, ground_clearance, anti_roll, anti_dive, spring_moe, damping,
        natural_length, inverse_natural_length, min_extension, max_extension, upper_tie, lower_tie, inner_tie_spacing, outer_tie_spacing,
        wheel_spacing, toe_in, ballast_position, ballast_mass,
    })
}

fn control(from: fr3_formats::data::cars::Control) -> Control {
    pick!(from => Control {
        name, angle_factor, rate_factor, dpad_input, joypad_input, wheel_input, wheel_angle, steering_angle, steering_angle_max_speed,
        steering_speed, steering_speed_max_speed, steering_return_speed,
    })
}

fn body(from: fr3_formats::data::cars::BodyRecord) -> BodyRecord {
    pick!(from => BodyRecord {
        generic, name, parent, masses, aerofoils, spheres, drag_factor, downforce_factor, mass_factor, dimensions,
    })
}

fn engine(from: fr3_formats::data::cars::Engine) -> Engine {
    pick!(from => Engine {
        name, fuel_cutoff, engine_braking, torque_modifier, roughness, peak_rpm, max_rpm, capacity, tickover_rpm, torque, max_turbo_pressure,
        flywheel_mass, flywheel_radius, accelerator_speed, turbos, cylinders, aspiration, turbo_mass, inverse_turbo_mass, max_delta_fuelflow,
    })
}

fn material(from: fr3_formats::data::cars::Material) -> Material {
    pick!(from => Material { name, sparkable, moveable, mass_scaling_factor })
}

fn tyre(from: fr3_formats::data::cars::Tyre) -> Tyre {
    pick!(from => Tyre {
        name, parent, road_grip, offroad_grip, wet_grip_percentage, grip_depth, radius, patch_length, width, mass, inverse_mass, inverse_radius,
        rolling_resistance, longitudinal, lateral, vertical_load, camber_thrust,
    })
}

/// 0x523440: rows by surface id. The tags after the first two are not looked at, only their order counts.
fn surfaces(text: Files) -> Result<Vec<SurfaceType>> {
    let mut rows = vec![SurfaceType::zero(); names::SURFACES.len()];
    let path = "DATA/ASCII/SURFACE.DAT";
    let bytes = text(path).ok_or_else(|| Error {
        file: path.to_string(),
        line: 0,
        message: "file not found".to_string(),
    })?;
    let mut s = Scanner::new(path, &bytes, Tags::Data);
    loop {
        match s.tag() {
            Tag::End => return Ok(rows),
            Tag::Name("TYPE") => {}
            Tag::Name(_) => continue,
            other => return s.unexpected(other),
        }
        let id = s.choice(&names::SURFACES)?;
        let row = &mut rows[id as usize];
        row.id = id;
        s.skip_tag();
        row.effect = s.choice(&names::SURFACE_EFFECTS)? as u8;
        if s.peek_tag() == Tag::Name("RUMBLE") {
            s.skip_tag();
            row.rumble = s.choice(&names::VIBRATIONS)?;
        }
        let mut number = || {
            s.skip_tag();
            s.float()
        };
        row.friction = number()?;
        row.drag = number()?;
        row.bump_amplitude = number()?;
        row.bump_frequency = number()?;
        row.ai_grip = number()?.clamp(0.0, 1.0);
        row.sink = number()?;
        s.skip_tag();
        row.scale_bumps = s.int()? as u8;
        s.skip_tag();
        row.racing = s.int()? as u8;
    }
}
