//! Steps `fr3_physics::sim::Vehicle` side by side with the TypeScript engine's `VehiclePhysics`, as driven by
//! `engine/scripts/rust-oracle-drive.ts` into the file named by `FR3_TS_DRIVE_ORACLE`: every installed car through
//! each of its scenarios (flat tarmac launches, stops, slaloms and handbrake turns; an off-road surface with digital
//! steering, boosts, manual shifts, reverse and a reset; a 12% grade with the manual box into a wall; a dropped rolling
//! start with no aids and full-lock swerves), at step lengths of 1 to 6 substeps. After every frame the whole car state,
//! the wheels and the step's carried-over internals must have the same bits as TypeScript's.
//!
//! The test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

mod common;

use std::path::Path;

#[test]
fn driving_matches_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_DRIVE_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_DRIVE_ORACLE pointing at engine/scripts/rust-oracle-drive.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "drive oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the drive oracle test: it {reason}");
        return;
    };
    let report = common::drive::replay(&game, Path::new(&oracle));
    eprintln!(
        "drive oracle: {} runs of {} cars, {} frames, {} values compared, {} constructors threw, {} runs diverged",
        report.runs,
        report.cars.len(),
        report.frames,
        report.values,
        report.threw,
        report.mismatches.len()
    );
    for (situation, frames) in &report.coverage {
        eprintln!("  {situation}: {frames} frames");
    }
    for mismatch in report.mismatches.iter().take(20) {
        eprintln!("  {mismatch}");
    }
    assert!(
        report.mismatches.is_empty(),
        "{} of {} runs diverged",
        report.mismatches.len(),
        report.runs
    );
    assert!(report.runs > 0);
}
