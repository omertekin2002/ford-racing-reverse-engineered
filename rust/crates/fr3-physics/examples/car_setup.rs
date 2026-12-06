//! Prints what `VehicleSetup` derives for installed cars: mass, drive, gears with their automatic upshift points, the
//! calibrated drag coefficient, and the flat-road speed at which the best gear's full-throttle force meets the road
//! resistance (ignoring tyre traction, which the calibration also counts), next to the authored top speed.
//!
//!   cargo run --release -p fr3-physics --example car_setup -- [game-dir] [car-id ...]
//!
//! With no car ids it prints a one-line summary of every car.

use fr3_formats::databases::{decode_database_text, load_vehicle_databases, resolve_car_config};
use fr3_physics::{MPH_TO_MPS, VehicleOptions, VehicleSetup};
use fr3_vfs::{DirVfs, Vfs};

/// The speed, in m/s, where the best gear's steady force falls to the road resistance (by bisection up to 150 m/s).
fn terminal_speed(setup: &VehicleSetup) -> f64 {
    let rpm_limit = 0.97 * setup.max_rpm;
    let surplus = |speed: f64| {
        let mut force: f64 = 0.0;
        let mut gear = 1.0;
        while gear <= setup.gear_count {
            force = force.max(setup.steady_wheel_force(gear, speed, rpm_limit));
            gear += 1.0;
        }
        force - setup.road_resistance(speed)
    };
    let (mut low, mut high) = (1.0, 150.0);
    if surplus(high) > 0.0 {
        return high;
    }
    for _ in 0..60 {
        let mid = 0.5 * (low + high);
        if surplus(mid) > 0.0 { low = mid } else { high = mid }
    }
    low
}

fn main() {
    let mut args = std::env::args().skip(1);
    let game = args.next().unwrap_or_else(|| "../game".to_owned());
    let ids: Vec<String> = args.collect();
    let vfs = DirVfs::open(&game).unwrap_or_else(|error| panic!("cannot open {game}: {error}"));
    let read_text = |path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes));
    let db = load_vehicle_databases(read_text).expect("the vehicle databases");
    let ids: Vec<String> = if ids.is_empty() {
        db.cars.values().map(|car| car.id.clone()).collect()
    } else {
        ids
    };
    println!(
        "{:<22} {:>7} {:>5} {:>5} {:>6} {:>7} {:>9} {:>9}",
        "car", "kg", "drive", "gears", "Cd", "idle", "rated mph", "calc mph"
    );
    for id in &ids {
        let config = match resolve_car_config(&db, id) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("{id}: {error}");
                std::process::exit(2);
            }
        };
        let setup = VehicleSetup::new(&config, VehicleOptions::default());
        let drive = match setup.driven_axles {
            [true, true] => "AWD",
            [true, false] => "FWD",
            _ => "RWD",
        };
        let rated = config.car.fields.car_approximate_top_speed.unwrap_or(0.0);
        println!(
            "{:<22} {:>7.1} {:>5} {:>5} {:>6.3} {:>7.0} {:>9.1} {:>9.1}",
            config.car.id,
            setup.mass_properties.mass,
            drive,
            setup.gear_count,
            setup.drag_coefficient,
            setup.idle_rpm,
            rated,
            terminal_speed(&setup) / MPH_TO_MPS,
        );
        if ids.len() <= 4 {
            for (gear, rpm) in setup.upshift_rpm.iter().enumerate() {
                println!(
                    "    gear {} ratio {:>7.3}  upshift at {:>6.0} rpm",
                    gear + 1,
                    setup.raw_ratio(gear as f64 + 1.0),
                    rpm
                );
            }
        }
    }
}
