//! Loads real tracks into `fr3_physics::track_spatial::TrackSpatial` and replays `engine/scripts/rust-oracle-track.ts`'s
//! queries and drives against them. Shared by `tests/track_oracle.rs`, `examples/track_parity.rs` (which also runs on
//! wasm32-wasip1) and `examples/track_lap.rs`.

#![allow(dead_code)]

use std::io::BufRead;
use std::path::Path;

use fr3_formats::databases::{
    Database, SurfaceRecord, TrackRecord, decode_database_text, load_vehicle_databases, parse_racing_line,
    parse_surface_database, parse_track_database, resolve_car_config,
};
use fr3_formats::scene::{parse_3dobjdb, parse_bininfo};
use fr3_formats::xbx::{XbxVertexOptions, parse_xbx};
use fr3_physics::VehicleOptions;
use fr3_physics::sim::{DrivingInput, Vehicle};
use fr3_physics::track::{BarrierContact, GroundHit, WorldSphere};
use fr3_physics::track_spatial::{TrackProgress, TrackSpatial, TrackSpatialOptions, track_progress_delta};
use fr3_vfs::{DirVfs, Vfs};
use serde_json::Value;

use super::drive::{digest, state_names, state_vector};

/// The databases a track needs: `TRACKS.DAT` and `SURFACE.DAT`.
pub struct TrackTables {
    pub tracks: Database<TrackRecord>,
    pub surfaces: Database<SurfaceRecord>,
}

pub fn read_text(vfs: &DirVfs, path: &str) -> String {
    decode_database_text(
        &vfs.read_unpacked(path)
            .unwrap_or_else(|error| panic!("{path}: {error}")),
    )
}

pub fn load_tables(vfs: &DirVfs) -> TrackTables {
    TrackTables {
        tracks: parse_track_database(&read_text(vfs, "DATA/ASCII/TRACKS.DAT")).unwrap(),
        surfaces: parse_surface_database(&read_text(vfs, "DATA/ASCII/SURFACE.DAT")).unwrap(),
    }
}

/// A track's collision world, built as `loadSweepTrack` (and so `FordRacing3App.loadRace`) builds it, with its
/// default surface name.
pub fn load_track(vfs: &DirVfs, tables: &TrackTables, id: &str) -> (TrackSpatial, String) {
    let dir = format!("3DDATA/TRACKS/{id}");
    let read = |name: &str| {
        let path = format!("{dir}/{name}");
        vfs.read_unpacked(&path)
            .unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let (objects, vertices, info, scene) = (
        read("3dobjs.xbx"),
        read("3dobjsp.xbx"),
        read("bininfo.bin"),
        read("3dobjdb.bin"),
    );
    let line = parse_racing_line(&read_text(vfs, &format!("DATA/ASCII/TRACKS/{id}.DAT"))).unwrap();
    let model = parse_xbx(&objects, &vertices, XbxVertexOptions::default()).unwrap();
    let info = parse_bininfo(&info).unwrap();
    let scene = parse_3dobjdb(&scene, Some(&info)).unwrap();
    let default_surface = tables
        .tracks
        .get(&id.to_lowercase())
        .and_then(|record| record.fields.default_track_surface.clone())
        .unwrap_or_default();
    let options = TrackSpatialOptions {
        surfaces: Some(&tables.surfaces),
        default_surface_name: &default_surface,
        ..TrackSpatialOptions::default()
    };
    (TrackSpatial::new(&model, Some(&scene), &line, options), default_surface)
}

/// The script's number encoding: the hex of the little-endian IEEE 754 bits.
fn number(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value.as_str().unwrap(), 16).unwrap())
}

fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

fn ground_values(hit: &GroundHit, track: &TrackSpatial) -> Vec<f64> {
    let surface_name = fr3_physics::track::Track::surface_name(track, hit.surface_name);
    vec![
        f64::from(u8::from(hit.hit)),
        hit.height,
        hit.normal[0],
        hit.normal[1],
        hit.normal[2],
        if surface_name.is_empty() { 0.0 } else { 1.0 },
        hit.surface.and_then(|s| s.friction).unwrap_or(-1.0),
    ]
}

pub fn progress_values(p: &TrackProgress) -> Vec<f64> {
    let mut values = vec![
        p.interpolant,
        p.segment_index,
        p.distance_along_track,
        p.lateral_offset,
        p.half_width,
    ];
    values.extend(p.point);
    values.extend(p.forward);
    values.extend(p.right);
    values.push(p.curvature_radius);
    values
}

fn contact_values(contacts: &[BarrierContact]) -> Vec<f64> {
    contacts
        .iter()
        .flat_map(|c| {
            let mut v = vec![c.sphere_index as f64];
            v.extend(c.point);
            v.extend(c.normal);
            v.push(c.penetration);
            v
        })
        .collect()
}

const QUERY_NAMES: [&str; 2] = ["groundBelow", "ground"];

fn query_value_name(i: usize) -> String {
    const GROUND: [&str; 7] = [
        "hit",
        "height",
        "normal.x",
        "normal.y",
        "normal.z",
        "surfaceName",
        "friction",
    ];
    const PROGRESS: [&str; 15] = [
        "interpolant",
        "segmentIndex",
        "distanceAlongTrack",
        "lateralOffset",
        "halfWidth",
        "point.x",
        "point.y",
        "point.z",
        "forward.x",
        "forward.y",
        "forward.z",
        "right.x",
        "right.y",
        "right.z",
        "curvatureRadius",
    ];
    match i {
        0..14 => format!("{}.{}", QUERY_NAMES[i / 7], GROUND[i % 7]),
        14..29 => format!("progress.{}", PROGRESS[i - 14]),
        _ => format!("progress(hint).{}", PROGRESS[(i - 29) % 15]),
    }
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

fn first_difference(got: &[f64], wanted: &[f64], name: impl Fn(usize) -> String) -> Option<String> {
    if let Some((i, (g, w))) = got.iter().zip(wanted).enumerate().find(|(_, (g, w))| !same(**g, **w)) {
        return Some(format!("{} {g:e} (ts {w:e})", name(i)));
    }
    (got.len() != wanted.len()).then(|| format!("{} values (ts {})", got.len(), wanted.len()))
}

/// The totals of a replay.
#[derive(Debug, Default)]
pub struct Report {
    pub tracks: usize,
    pub queries: usize,
    pub contacts: usize,
    pub ground_hits: usize,
    pub corridor_hits: usize,
    pub drives: usize,
    pub frames: usize,
    pub values: usize,
    pub laps_completed: usize,
    pub barrier_frames: usize,
    pub resets: usize,
    pub mismatches: Vec<String>,
    /// Per drive: track, car, frames and laps.
    pub drive_summaries: Vec<String>,
}

/// Replays every line of the oracle at `oracle` with the tracks and cars of `game`.
pub fn replay(game: &Path, oracle: &Path) -> Report {
    let vfs = DirVfs::open(game).unwrap();
    let tables = load_tables(&vfs);
    let vehicles =
        load_vehicle_databases(|path: &str| vfs.read_unpacked(path).map(|bytes| decode_database_text(&bytes))).unwrap();
    let names = state_names();
    let mut report = Report::default();
    let mut current: Option<(String, TrackSpatial)> = None;
    for line in std::io::BufReader::new(std::fs::File::open(oracle).unwrap()).lines() {
        let line: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let id = line["track"].as_str().unwrap().to_owned();
        if current.as_ref().is_none_or(|(loaded, _)| *loaded != id) {
            let (track, surface) = load_track(&vfs, &tables, &id);
            if line["kind"] == "track" && line["defaultSurface"].as_str() != Some(&surface) {
                report.mismatches.push(format!(
                    "{id}: default surface {surface:?} (ts {})",
                    line["defaultSurface"]
                ));
            }
            current = Some((id.clone(), track));
        }
        let track = &current.as_ref().unwrap().1;
        if line["kind"] == "track" {
            report.tracks += 1;
            let header = [
                ("length", track.length(), number(&line["length"])),
                ("cellSize", track.cell_size(), number(&line["cellSize"])),
                (
                    "triangles",
                    track.triangle_count() as f64,
                    line["triangles"].as_f64().unwrap(),
                ),
                (
                    "barriers",
                    track.barrier_count() as f64,
                    line["barriers"].as_f64().unwrap(),
                ),
            ];
            for (name, got, wanted) in header {
                if !same(got, wanted) {
                    report.mismatches.push(format!("{id}: {name} {got} (ts {wanted})"));
                }
            }
            if let Some(diff) = first_difference(&track.line_heights(), &numbers(&line["lineHeights"]), |i| {
                format!("lineHeights[{i}]")
            }) {
                report.mismatches.push(format!("{id}: {diff}"));
            }
            let mut contacts = Vec::new();
            for (q, query) in line["queries"].as_array().unwrap().iter().enumerate() {
                report.queries += 1;
                let [x, y, z, hint, radius] = numbers(&query[0]).try_into().unwrap();
                let mut values = ground_values(&track.query_ground_below(x, y, z), track);
                let ground = track.query_ground(x, y, z);
                report.ground_hits += usize::from(ground.hit);
                values.extend(ground_values(&ground, track));
                values.extend(progress_values(&track.query_progress(x, z, None)));
                values.extend(progress_values(&track.query_progress(
                    x,
                    z,
                    (!hint.is_nan()).then_some(hint),
                )));
                if let Some(diff) = first_difference(&values, &numbers(&query[1]), query_value_name) {
                    report
                        .mismatches
                        .push(format!("{id} query {q} at ({x}, {y}, {z}) hint {hint}: {diff}"));
                    continue;
                }
                let spheres = [
                    WorldSphere {
                        center: [x, y, z],
                        radius,
                    },
                    WorldSphere {
                        center: [x + 1.1, y, z - 0.7],
                        radius: radius * 0.5,
                    },
                    WorldSphere {
                        center: [x - 2.3, y + 0.4, z + 1.9],
                        radius: radius * 1.4,
                    },
                ];
                contacts.clear();
                track.query_barrier_contacts(&spheres, &mut contacts);
                report.contacts += contacts.len();
                if let Some(diff) = first_difference(&contact_values(&contacts), &numbers(&query[2]), |i| {
                    let field = [
                        "sphereIndex",
                        "point.x",
                        "point.y",
                        "point.z",
                        "normal.x",
                        "normal.y",
                        "normal.z",
                        "penetration",
                    ];
                    format!("contact[{}].{}", i / 8, field[i % 8])
                }) {
                    report
                        .mismatches
                        .push(format!("{id} query {q} barrier contacts: {diff}"));
                }
            }
            continue;
        }

        // A drive: the car starts where `new VehiclePhysics` puts it without a position.
        report.drives += 1;
        let car_id = line["car"].as_str().unwrap();
        let config = resolve_car_config(&vehicles, car_id).unwrap();
        let start = track.start_progress();
        let mut car = Vehicle::new(&config, VehicleOptions::default(), track, start.point, 0.0).unwrap();
        car.reset_to(track, start.point, start.forward);
        let progress_of = |car: &Vehicle| track.query_progress(car.state.position[0], car.state.position[2], None);
        let extra = |progress: &TrackProgress, laps: f64| {
            let mut v = vec![progress.interpolant, progress.segment_index, progress.lateral_offset];
            v.extend(progress.point);
            v.push(laps);
            v
        };
        let mut progress = progress_of(&car);
        let mut laps = 0.0;
        let mut previous_u = progress.interpolant;
        let dumps: std::collections::HashMap<i64, Vec<f64>> = line["dumps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|dump| (dump[0].as_i64().unwrap(), numbers(&dump[1])))
            .collect();
        let name = |i: usize| {
            names.get(i).cloned().unwrap_or_else(|| {
                [
                    "progress.interpolant",
                    "progress.segmentIndex",
                    "progress.lateralOffset",
                    "progress.point.x",
                    "progress.point.y",
                    "progress.point.z",
                    "laps",
                ][i - names.len()]
                .to_owned()
            })
        };
        let mut values = state_vector(&car);
        values.extend(extra(&progress, laps));
        if let Some(diff) = first_difference(&values, &dumps[&-1], name) {
            report
                .mismatches
                .push(format!("{id} {car_id}: differs before the first frame: {diff}"));
            continue;
        }
        let digests = line["digests"].as_array().unwrap();
        let frames = line["frames"].as_array().unwrap();
        let mut diverged = false;
        for (frame, input) in frames.iter().enumerate() {
            let flags = input[4].as_u64().unwrap();
            let driving = DrivingInput {
                throttle: number(&input[1]),
                brake: number(&input[2]),
                steer: number(&input[3]),
                handbrake: flags & 1 != 0,
                boost: flags & 2 != 0,
                gear_up_pressed: flags & 4 != 0,
                gear_down_pressed: flags & 8 != 0,
                reset_pressed: flags & 16 != 0,
                is_analog_steer: flags & 32 != 0,
            };
            report.resets += usize::from(driving.reset_pressed);
            car.step(track, number(&input[0]), &driving);
            progress = progress_of(&car);
            laps += track_progress_delta(previous_u, progress.interpolant);
            previous_u = progress.interpolant;
            let mut values = state_vector(&car);
            values.extend(extra(&progress, laps));
            report.frames += 1;
            report.values += values.len();
            report.barrier_frames += usize::from(car.state.last_impact_impulse > 0.0);
            let wanted = u32::from_str_radix(digests[frame].as_str().unwrap(), 16).unwrap();
            if digest(&values) != wanted {
                let detail = dumps
                    .get(&(frame as i64))
                    .and_then(|dump| first_difference(&values, dump, name))
                    .unwrap_or_else(|| "(no dump at this frame)".to_owned());
                report
                    .mismatches
                    .push(format!("{id} {car_id}: first differs at frame {frame}: {detail}"));
                diverged = true;
                break;
            }
        }
        if !diverged && !same(laps, number(&line["laps"])) {
            report
                .mismatches
                .push(format!("{id} {car_id}: laps {laps} (ts {})", number(&line["laps"])));
        }
        report.laps_completed += usize::from(laps >= 1.0);
        report
            .drive_summaries
            .push(format!("{id} {car_id}: {} frames, {laps:.3} laps", frames.len()));
    }
    report
}
