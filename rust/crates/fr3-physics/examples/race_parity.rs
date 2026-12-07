//! Replays `engine/scripts/rust-oracle-race-rules.ts` output against `fr3_physics::race::RaceManager` (and, for its
//! `--races` lines, `sim::Vehicle` cars on `TrackSpatial`), like the `tests/race_oracle.rs` test, as a program that also
//! builds for `wasm32-wasip1`, to check that the WebAssembly build runs every race to the same bits as TypeScript:
//!
//! ```sh
//! cargo run --release -p fr3-physics --example race_parity -- ../game oracle-race-rules.jsonl
//! cargo build --release -p fr3-physics --example race_parity --target wasm32-wasip1
//! node ../scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/race_parity.wasm ../game oracle-race-rules.jsonl
//! ```
//!
//! Exits with status 1 on any mismatch.

#[allow(dead_code)]
#[path = "../tests/common/drive.rs"]
mod drive;
#[path = "../tests/common/race.rs"]
mod race;
#[path = "../tests/common/track.rs"]
mod track;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, game, oracle] = args.as_slice() else {
        eprintln!("usage: race_parity <game-dir> <oracle.jsonl>");
        std::process::exit(2);
    };
    let started = std::time::Instant::now();
    let report = race::replay(Path::new(game), Path::new(oracle));
    println!(
        "{} on {}: {} setups checked, {} scenarios ({} finished), {} frames; {} races, {} frames; {} mismatches \
         ({:.1} s)",
        if report.mismatches.is_empty() {
            "MATCH"
        } else {
            "MISMATCH"
        },
        std::env::consts::ARCH,
        report.errors,
        report.scenarios,
        report.finished,
        report.frames,
        report.races,
        report.race_frames,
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
