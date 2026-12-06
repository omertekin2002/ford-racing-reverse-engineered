//! Builds every installed track's collision world with `fr3_physics::track_spatial::TrackSpatial` and compares it with
//! the TypeScript engine's `TrackSpatial`, as queried and driven by `engine/scripts/rust-oracle-track.ts` into the file
//! named by `FR3_TS_TRACK_ORACLE`: the line heights, the triangle and barrier counts, and hundreds of ground, progress
//! and barrier queries per track around its racing line, then (with the script's `--drives`) one car per track driven
//! from the start line for a lap through corners, barrier hits and resets. Every value must have the same bits.
//!
//! The test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

mod common;

use std::path::Path;

#[test]
fn tracks_match_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_TRACK_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_TRACK_ORACLE pointing at engine/scripts/rust-oracle-track.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "track oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the track oracle test: it {reason}");
        return;
    };
    let report = common::track::replay(&game, Path::new(&oracle));
    eprintln!(
        "track oracle: {} tracks, {} queries ({} ground hits, {} barrier contacts); {} drives, {} frames, {} values, \
         {} laps completed, {} impact frames, {} resets; {} mismatches",
        report.tracks,
        report.queries,
        report.ground_hits,
        report.contacts,
        report.drives,
        report.frames,
        report.values,
        report.laps_completed,
        report.barrier_frames,
        report.resets,
        report.mismatches.len()
    );
    for mismatch in report.mismatches.iter().take(20) {
        eprintln!("  {mismatch}");
    }
    assert!(report.mismatches.is_empty(), "{} mismatches", report.mismatches.len());
    assert!(report.tracks > 0);
}
