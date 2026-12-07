//! Replays `engine/scripts/rust-oracle-drive.ts` output against `fr3_physics::sim::Vehicle`, like the
//! `tests/drive_oracle.rs` test, as a program that also builds for `wasm32-wasip1`, to check that the WebAssembly build
//! steps every car to the same bits as TypeScript (and so as the native build):
//!
//! ```sh
//! cargo run --release -p fr3-physics --example drive_parity -- ../game oracle-drive.jsonl
//! cargo build --release -p fr3-physics --example drive_parity --target wasm32-wasip1
//! node ../scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/drive_parity.wasm ../game oracle-drive.jsonl
//! ```
//!
//! Exits with status 1 if any run diverges.

#[path = "../tests/common/drive.rs"]
mod drive;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, game, oracle] = args.as_slice() else {
        eprintln!("usage: drive_parity <game-dir> <oracle.jsonl>");
        std::process::exit(2);
    };
    let started = std::time::Instant::now();
    let report = drive::replay(Path::new(game), Path::new(oracle));
    println!(
        "{} on {}: {} runs of {} cars, {} frames, {} values compared, {} runs diverged ({:.1} s)",
        if report.mismatches.is_empty() {
            "MATCH"
        } else {
            "MISMATCH"
        },
        std::env::consts::ARCH,
        report.runs,
        report.cars.len(),
        report.frames,
        report.values,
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
