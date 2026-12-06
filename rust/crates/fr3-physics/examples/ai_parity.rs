//! Replays `engine/scripts/rust-oracle-ai.ts` output against `fr3_physics::ai`, `fr3_physics::collision` and
//! `fr3_physics::sweep`, like the `tests/ai_oracle.rs` test, as a program that also builds for `wasm32-wasip1`, to check
//! that the WebAssembly build drives every AI car and resolves every contact to the same bits as TypeScript:
//!
//! ```sh
//! cargo run --release -p fr3-physics --example ai_parity -- ../game oracle-ai.jsonl
//! cargo build --release -p fr3-physics --example ai_parity --target wasm32-wasip1
//! node ../scripts/run-wasi.mjs target/wasm32-wasip1/release/examples/ai_parity.wasm ../game oracle-ai.jsonl
//! ```
//!
//! Exits with status 1 on any mismatch.

#[path = "../tests/common/ai.rs"]
mod ai;
#[allow(dead_code)]
#[path = "../tests/common/drive.rs"]
mod drive;
#[path = "../tests/common/track.rs"]
mod track;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, game, oracle] = args.as_slice() else {
        eprintln!("usage: ai_parity <game-dir> <oracle.jsonl>");
        std::process::exit(2);
    };
    let started = std::time::Instant::now();
    let report = ai::replay(Path::new(game), Path::new(oracle));
    println!(
        "{} on {}: {} ({:.1} s)",
        if report.mismatches.is_empty() {
            "MATCH"
        } else {
            "MISMATCH"
        },
        std::env::consts::ARCH,
        ai::summary(&report),
        started.elapsed().as_secs_f64(),
    );
    for mismatch in report.mismatches.iter().take(20) {
        println!("  {mismatch}");
    }
    if !report.mismatches.is_empty() {
        std::process::exit(1);
    }
}
