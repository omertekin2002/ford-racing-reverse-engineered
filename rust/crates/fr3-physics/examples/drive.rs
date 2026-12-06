//! Drives a car around a flat tarmac test plane with `fr3_physics::sim::Vehicle` and prints its trajectory: a
//! standing start at full throttle, a steady left-hand circle, then a full stop. With `--svg <file>` it also plots the
//! path, coloured by speed.
//!
//! ```sh
//! cargo run --release -p fr3-physics --example drive -- ../game [car-id] [--svg path.svg]
//! ```

use std::fmt::Write as _;
use std::path::Path;

use fr3_formats::databases::{decode_database_text, load_vehicle_databases, resolve_car_config};
use fr3_physics::VehicleOptions;
use fr3_physics::sim::{DrivingInput, Vehicle};
use fr3_physics::track::{GroundSurface, PlaneTrack};
use fr3_vfs::{DirVfs, Vfs};

const DT: f64 = 1.0 / 60.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let svg = args.iter().position(|arg| arg == "--svg").map(|i| args[i + 1].clone());
    let positional: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, arg)| !arg.starts_with("--") && (*i == 0 || args[i - 1] != "--svg"))
        .map(|(_, arg)| arg)
        .collect();
    let game = positional.first().map_or("../game", |game| game.as_str());
    let car_id = positional.get(1).map_or("FORD_GT", |car| car.as_str());

    let vfs = DirVfs::open(Path::new(game)).expect("open the game directory");
    let read_text = |path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes));
    let db = load_vehicle_databases(read_text).expect("read the vehicle databases");
    let config = resolve_car_config(&db, car_id).expect("find the car");
    let tarmac = GroundSurface {
        friction: Some(1.0),
        drag: Some(0.001),
        valid_racing_surface: Some(true),
    };
    let track = PlaneTrack::new(0.0, 0.0, 0.0, "TARMAC", Some(tarmac), None);
    let mut car =
        Vehicle::new(&config, VehicleOptions::default(), &track, [0.0, 0.5, 0.0], 0.0).expect("build the car");

    println!(
        "{car_id}: {:.0} kg, drag coefficient {:.3}, {} gears",
        car.setup.mass_properties.mass, car.setup.drag_coefficient, car.setup.gear_count
    );
    println!(
        "{:>6} {:>9} {:>9} {:>9} {:>8} {:>5} {:>6}  phase",
        "t (s)", "x (m)", "z (m)", "y (m)", "km/h", "gear", "rpm"
    );
    let mut path = Vec::new();
    let (mut sixty, mut hundred, mut top) = (None, None, 0.0f64);
    let total = 40.0;
    let mut frame = 0;
    let mut stepping = std::time::Duration::ZERO;
    loop {
        let t = frame as f64 * DT;
        if t > total {
            break;
        }
        let phase = if t < 14.0 {
            "launch"
        } else if t < 34.0 {
            "circle"
        } else {
            "stop"
        };
        let input = match phase {
            "launch" => DrivingInput {
                throttle: 1.0,
                ..DrivingInput::default()
            },
            "circle" => DrivingInput {
                throttle: 0.45,
                steer: -0.35,
                is_analog_steer: true,
                ..DrivingInput::default()
            },
            // Brake to walking pace, then let go: the automatic box takes a brake held at a standstill as reverse.
            _ => DrivingInput {
                brake: if car.state.speed_mps > 1.0 { 1.0 } else { 0.0 },
                ..DrivingInput::default()
            },
        };
        let started = std::time::Instant::now();
        let state = *car.step(&track, DT, &input);
        stepping += started.elapsed();
        let kph = state.speed_kph;
        top = top.max(kph);
        if sixty.is_none() && state.speed_mph >= 60.0 {
            sixty = Some(t + DT);
        }
        if hundred.is_none() && kph >= 100.0 {
            hundred = Some(t + DT);
        }
        path.push((state.position[0], state.position[2], kph));
        if frame % 60 == 59 {
            let [x, y, z] = state.position;
            println!(
                "{:>6.1} {x:>9.2} {z:>9.2} {y:>9.3} {kph:>8.1} {:>5} {:>6.0}  {phase}",
                t + DT,
                state.gear,
                state.rpm
            );
        }
        frame += 1;
    }
    let [x, y, z] = car.state.position;
    println!(
        "final position {x:.17} {y:.17} {z:.17}, speed {} km/h",
        car.state.speed_kph
    );
    println!(
        "stepped {frame} frames ({} substeps of 1/120 s) in {:.1} ms, {:.2} µs per substep",
        frame * 2,
        stepping.as_secs_f64() * 1e3,
        stepping.as_secs_f64() * 1e6 / (frame * 2) as f64
    );
    let fmt = |time: Option<f64>| time.map_or("not reached".to_owned(), |time| format!("{time:.2} s"));
    println!(
        "0-60 mph {}, 0-100 km/h {}, top speed {top:.1} km/h",
        fmt(sixty),
        fmt(hundred)
    );

    if let Some(svg) = svg {
        let (mut min_x, mut max_x, mut min_z, mut max_z) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, z, _) in &path {
            (min_x, max_x, min_z, max_z) = (min_x.min(x), max_x.max(x), min_z.min(z), max_z.max(z));
        }
        let (width, height, pad) = (720.0, 720.0, 40.0);
        let scale =
            ((width - 2.0 * pad) / (max_x - min_x).max(1.0)).min((height - 2.0 * pad) / (max_z - min_z).max(1.0));
        let px = |x: f64| pad + (x - min_x) * scale;
        let py = |z: f64| height - pad - (z - min_z) * scale;
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" font-family=\"sans-serif\" font-size=\"13\">\n<rect width=\"100%\" height=\"100%\" fill=\"#fbfaf7\"/>\n<text x=\"{pad}\" y=\"24\" fill=\"#222\">{car_id} on a flat tarmac plane (fr3-physics, Rust): launch, circle, stop. Colour: speed, 0 to {top:.0} km/h</text>\n"
        );
        for pair in path.windows(2) {
            let ((x0, z0, _), (x1, z1, kph)) = (pair[0], pair[1]);
            let t = (kph / top.max(1.0)).clamp(0.0, 1.0);
            let (r, g, b) = (40.0 + 200.0 * t, 90.0 + 30.0 * (1.0 - t), 200.0 - 170.0 * t);
            let _ = writeln!(
                out,
                "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"rgb({r:.0},{g:.0},{b:.0})\" stroke-width=\"3\" stroke-linecap=\"round\"/>",
                px(x0),
                py(z0),
                px(x1),
                py(z1)
            );
        }
        let (sx, sz, _) = path[0];
        let _ = writeln!(
            out,
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"6\" fill=\"#222\"/><text x=\"{:.1}\" y=\"{:.1}\" fill=\"#222\">start</text>",
            px(sx),
            py(sz),
            px(sx) + 9.0,
            py(sz) + 4.0
        );
        let _ = writeln!(
            out,
            "<text x=\"{pad}\" y=\"{}\" fill=\"#555\">x: {min_x:.0} to {max_x:.0} m, z: {min_z:.0} to {max_z:.0} m</text>\n</svg>",
            height - 12.0
        );
        std::fs::write(&svg, out).expect("write the SVG");
        println!("wrote {svg}");
    }
}
