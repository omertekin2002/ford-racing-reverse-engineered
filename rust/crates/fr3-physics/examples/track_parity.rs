//! Replays `engine/scripts/rust-oracle-track.ts` output against `fr3_physics::track_spatial::TrackSpatial` and
//! `fr3_physics::sim::Vehicle`, like the `tests/track_oracle.rs` test, as a program that also builds for
//! `wasm32-wasip1`, to check that the WebAssembly build answers every track query and drives every lap to the same
//! bits as TypeScript (and so as the native build):
//!
//! ```sh
//! cargo run --release -p fr3-physics --example track_parity -- ../game oracle-track.jsonl
//! cargo build --release -p fr3-physics --example track_parity --target wasm32-wasip1
//! node ../scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/track_parity.wasm ../game oracle-track.jsonl
//! ```
//!
//! Exits with status 1 on any mismatch.

#[allow(dead_code)]
#[path = "../tests/common/drive.rs"]
mod drive;
#[path = "../tests/common/track.rs"]
mod track;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, game, oracle] = args.as_slice() else {
        eprintln!("usage: track_parity <game-dir> <oracle.jsonl>");
        std::process::exit(2);
    };
    let started = std::time::Instant::now();
    let report = track::replay(Path::new(game), Path::new(oracle));
    println!(
        "{} on {}: {} tracks, {} queries, {} barrier contacts; {} drives, {} frames, {} values, {} laps completed; \
         {} mismatches ({:.1} s)",
        if report.mismatches.is_empty() {
            "MATCH"
        } else {
            "MISMATCH"
        },
        std::env::consts::ARCH,
        report.tracks,
        report.queries,
        report.contacts,
        report.drives,
        report.frames,
        report.values,
        report.laps_completed,
        report.mismatches.len(),
        started.elapsed().as_secs_f64(),
    );
    for mismatch in report.mismatches.iter().take(20) {
        println!("  {mismatch}");
    }
    if !report.mismatches.is_empty() {
        std::process::exit(1);
    }
}
