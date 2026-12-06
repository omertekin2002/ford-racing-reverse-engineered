//! Drives a car around a real track with `fr3_physics::sim::Vehicle` on `fr3_physics::track_spatial::TrackSpatial`:
//! the track's mesh for ground and surfaces, its scene barriers and its racing line for progress. The car starts where
//! the TypeScript engine puts a car with no position (the racing line's start), and a pure-pursuit driver steers at a
//! point ahead on the racing line and lifts for corners. It prints the lap: time, speeds, barrier impacts and the
//! stepping cost; with `--svg <file>` it plots the barriers, the racing line and the car's path coloured by speed.
//!
//! ```sh
//! cargo run --release -p fr3-physics --example track_lap -- ../game [TRACK] [CAR] [--laps N] [--svg lap.svg]
//! ```

#[allow(dead_code)]
#[path = "../tests/common/drive.rs"]
mod drive;
#[path = "../tests/common/track.rs"]
mod track;

use std::fmt::Write as _;
use std::path::Path;

use fr3_formats::databases::{
    RacingLine, decode_database_text, load_vehicle_databases, parse_racing_line, resolve_car_config,
};
use fr3_physics::VehicleOptions;
use fr3_physics::jsmath::{atan2, hypot};
use fr3_physics::sim::{DrivingInput, Vehicle};
use fr3_physics::track_spatial::track_progress_delta;
use fr3_vfs::{DirVfs, Vfs};

const DT: f64 = 1.0 / 60.0;

/// The racing-line point index `distance` metres of chord ahead of `index`, and the heading change on the way.
fn ahead(line: &RacingLine, index: usize, distance: f64) -> (usize, f64) {
    let points = &line.points;
    let (mut i, mut travelled, mut turn) = (index, 0.0, 0.0);
    while travelled < distance && travelled < line.length {
        let a = &points[i % points.len()];
        let b = &points[(i + 1) % points.len()];
        travelled += hypot([b.position[0] - a.position[0], b.position[2] - a.position[2]]);
        let norm = hypot([a.forward[0], a.forward[2]]) * hypot([b.forward[0], b.forward[2]]);
        let dot = (a.forward[0] * b.forward[0] + a.forward[2] * b.forward[2]) / if norm == 0.0 { 1.0 } else { norm };
        turn += dot.clamp(-1.0, 1.0).acos();
        i += 1;
    }
    (i % points.len(), turn)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|arg| arg == name).map(|i| args[i + 1].clone());
    let svg = flag("--svg");
    let laps_wanted: f64 = flag("--laps").map_or(1.0, |laps| laps.parse().expect("--laps N"));
    let positional: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, arg)| !arg.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--")))
        .map(|(_, arg)| arg)
        .collect();
    let game = positional.first().map_or("../game", |game| game.as_str());
    let track_id = positional.get(1).map_or("ICEAF", |id| id.as_str()).to_uppercase();
    let car_id = positional.get(2).map_or("FORD_GT", |car| car.as_str());

    let vfs = DirVfs::open(Path::new(game)).expect("open the game directory");
    let vehicles =
        load_vehicle_databases(|path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes)))
            .expect("read the vehicle databases");
    let config = resolve_car_config(&vehicles, car_id).expect("find the car");
    let tables = track::load_tables(&vfs);
    let built = std::time::Instant::now();
    let (spatial, surface) = track::load_track(&vfs, &tables, &track_id);
    let build_time = built.elapsed();
    let line = parse_racing_line(&track::read_text(&vfs, &format!("DATA/ASCII/TRACKS/{track_id}.DAT"))).unwrap();
    println!(
        "{track_id}: {:.0} m lap, {} line points, {} ground triangles, {} barrier segments, surface {surface:?} (built in {:.0} ms)",
        spatial.length(),
        line.points.len(),
        spatial.triangle_count(),
        spatial.barrier_count(),
        build_time.as_secs_f64() * 1000.0,
    );

    let start = spatial.start_progress();
    let mut car = Vehicle::new(&config, VehicleOptions::default(), &spatial, start.point, 0.0).expect("build the car");
    car.reset_to(&spatial, start.point, start.forward);
    let mut progress = spatial.query_progress(car.state.position[0], car.state.position[2], None);
    let (mut laps, mut previous_u) = (0.0, progress.interpolant);
    let mut path: Vec<([f64; 3], f64)> = vec![(car.state.position, 0.0)];
    let (mut top, mut impacts, mut stuck, mut resets, mut off_road) = (0.0f64, 0, 0.0, 0, 0usize);
    let mut lap_times = Vec::new();
    let mut stepping = std::time::Duration::ZERO;
    let mut frame = 0usize;
    let max_frames = (laps_wanted * 600.0 / DT) as usize;
    println!(
        "{:>7} {:>8} {:>8} {:>7} {:>6} {:>5} {:>6}",
        "t (s)", "x (m)", "z (m)", "y (m)", "km/h", "gear", "lap"
    );
    while laps < laps_wanted && frame < max_frames {
        let s = &car.state;
        let speed = s.speed_mps;
        let (target, _) = ahead(&line, progress.segment_index as usize, 12.0 + speed * 0.7);
        let (_, turn) = ahead(&line, progress.segment_index as usize, 30.0 + speed * 1.6);
        let point = &line.points[target];
        let (tx, tz) = (point.position[0] - s.position[0], point.position[2] - s.position[2]);
        let mut error = atan2(tx, tz) - atan2(s.forward[0], s.forward[2]);
        error -= (error / std::f64::consts::TAU).round() * std::f64::consts::TAU;
        let target_speed = (75.0 - 55.0 * turn).max(14.0);
        stuck = if speed < 1.5 { stuck + DT } else { 0.0 };
        let reset = stuck > 3.0;
        if reset {
            stuck = 0.0;
            resets += 1;
        }
        let input = DrivingInput {
            throttle: if speed < target_speed { 1.0 } else { 0.2 },
            brake: if speed > target_speed + 6.0 { 1.0 } else { 0.0 },
            steer: (1.8 * error).clamp(-1.0, 1.0),
            is_analog_steer: true,
            handbrake: turn > 1.4 && speed > 30.0,
            reset_pressed: reset,
            ..DrivingInput::default()
        };
        let stepped = std::time::Instant::now();
        car.step(&spatial, DT, &input);
        stepping += stepped.elapsed();
        frame += 1;
        progress = spatial.query_progress(car.state.position[0], car.state.position[2], None);
        let delta = track_progress_delta(previous_u, progress.interpolant);
        if (laps + delta).floor() > laps.floor() && laps + delta >= 1.0 {
            lap_times.push(frame as f64 * DT);
        }
        laps += delta;
        previous_u = progress.interpolant;
        let s = &car.state;
        top = top.max(s.speed_kph);
        impacts += usize::from(s.last_impact_impulse > 0.0);
        off_road += usize::from(s.wheels.iter().all(|w| w.surface_name == 0));
        path.push((s.position, s.speed_kph));
        if frame.is_multiple_of(600) {
            println!(
                "{:>7.1} {:>8.1} {:>8.1} {:>7.2} {:>6.0} {:>5} {:>6.3}",
                frame as f64 * DT,
                s.position[0],
                s.position[2],
                s.position[1],
                s.speed_kph,
                s.gear,
                laps
            );
        }
    }
    let time = frame as f64 * DT;
    println!(
        "{car_id} on {track_id}: {laps:.3} laps in {time:.1} s, lap times {lap_times:.1?} s, average {:.0} km/h, top {top:.0} km/h, \
         {impacts} impact frames, {resets} resets, {off_road} frames with no wheel on a surface",
        spatial.length() * laps / time * 3.6
    );
    println!(
        "stepping: {:.1} µs per 1/60 s frame ({} frames, {:.0}x real time)",
        stepping.as_secs_f64() * 1e6 / frame as f64,
        frame,
        time / stepping.as_secs_f64()
    );

    if let Some(svg) = svg {
        let line_points = spatial.line_positions();
        let barriers: Vec<[f64; 4]> = spatial.barrier_segments().collect();
        let xs = line_points.iter().map(|p| p[0]).chain(path.iter().map(|(p, _)| p[0]));
        let zs = line_points.iter().map(|p| p[2]).chain(path.iter().map(|(p, _)| p[2]));
        let (min_x, max_x) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)));
        let (min_z, max_z) = zs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
        let (pad, size) = (40.0, 900.0);
        let scale = size / (max_x - min_x).max(max_z - min_z);
        let (width, height) = (size + 2.0 * pad, (max_z - min_z) * scale + 2.0 * pad + 50.0);
        // North up: z grows upwards, x to the right.
        let map = |x: f64, z: f64| (pad + (x - min_x) * scale, pad + 30.0 + (max_z - z) * scale);
        let mut out = String::new();
        writeln!(
            out,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" font-family=\"sans-serif\" font-size=\"13\">\n\
             <rect width=\"100%\" height=\"100%\" fill=\"#fbfaf7\"/>\n\
             <text x=\"{pad}\" y=\"24\" fill=\"#222\">{car_id} lapping {track_id} in Rust (fr3-physics TrackSpatial + Vehicle): {laps:.2} laps, {time:.1} s, top {top:.0} km/h. Grey: barriers. Dashed: racing line.</text>"
        )
        .unwrap();
        for [x0, z0, x1, z1] in &barriers {
            let ((a, b), (c, d)) = (map(*x0, *z0), map(*x1, *z1));
            writeln!(
                out,
                "<line x1=\"{a:.1}\" y1=\"{b:.1}\" x2=\"{c:.1}\" y2=\"{d:.1}\" stroke=\"#9a9a9a\" stroke-width=\"1\"/>"
            )
            .unwrap();
        }
        let mut d = String::new();
        for (i, p) in line_points.iter().chain(line_points.first()).enumerate() {
            let (a, b) = map(p[0], p[2]);
            write!(d, "{}{a:.1},{b:.1} ", if i == 0 { "M" } else { "L" }).unwrap();
        }
        writeln!(
            out,
            "<path d=\"{d}\" fill=\"none\" stroke=\"#3a6ea5\" stroke-width=\"1\" stroke-dasharray=\"4 3\"/>"
        )
        .unwrap();
        for pair in path.windows(2).step_by(2) {
            let ((a, b), (c, e)) = (map(pair[0].0[0], pair[0].0[2]), map(pair[1].0[0], pair[1].0[2]));
            let t = (pair[1].1 / top.max(1.0)).clamp(0.0, 1.0);
            let hue = 240.0 * (1.0 - t);
            writeln!(out, "<line x1=\"{a:.1}\" y1=\"{b:.1}\" x2=\"{c:.1}\" y2=\"{e:.1}\" stroke=\"hsl({hue:.0},80%,45%)\" stroke-width=\"2.5\" stroke-linecap=\"round\"/>").unwrap();
        }
        let (sx, sz) = map(path[0].0[0], path[0].0[2]);
        writeln!(out, "<circle cx=\"{sx:.1}\" cy=\"{sz:.1}\" r=\"5\" fill=\"#111\"/><text x=\"{:.1}\" y=\"{:.1}\" fill=\"#111\">start</text>", sx + 8.0, sz - 6.0).unwrap();
        writeln!(
            out,
            "<text x=\"{pad}\" y=\"{:.0}\" fill=\"#555\">Path colour: speed, blue 0 to red {top:.0} km/h. x {min_x:.0} to {max_x:.0} m, z {min_z:.0} to {max_z:.0} m, north up.</text>\n</svg>",
            height - 12.0
        )
        .unwrap();
        std::fs::write(&svg, out).expect("write the SVG");
        println!("wrote {svg}");
    }
}
