//! Runs `fr3_physics::race::RaceManager` against the TypeScript engine's `RaceManager`, as exercised by
//! `engine/scripts/rust-oracle-race-rules.ts` into the file named by `FR3_TS_RACE_RULES_ORACLE`: the setups the
//! constructor rejects (with the same messages), then scenarios on every installed track in all six modes whose cars
//! the same seeded generator drives (forwards, backwards, jumping, with dropped, duplicated and NaN observations and
//! zero, negative and NaN steps), and, with the script's `--races`, real races of `sim::Vehicle` cars on
//! `TrackSpatial` from the grid through the countdown to two seconds after the finish. Every frame's grid, phase,
//! standings, eliminations, OVERTAKE, RACELINE and DRAFTING status, boost answers, recycles and finish controls must have the same
//! bits.
//!
//! The test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

mod common;

use std::path::Path;

#[test]
fn race_rules_match_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_RACE_RULES_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason =
            "needs game/ and FR3_TS_RACE_RULES_ORACLE pointing at engine/scripts/rust-oracle-race-rules.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "race rules oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the race rules oracle test: it {reason}");
        return;
    };
    let report = common::race::replay(&game, Path::new(&oracle));
    eprintln!(
        "race rules oracle: {} setups checked, {} scenarios ({} finished), {} frames; {} races, {} frames; {} mismatches",
        report.errors,
        report.scenarios,
        report.finished,
        report.frames,
        report.races,
        report.race_frames,
        report.mismatches.len()
    );
    for mismatch in report.mismatches.iter().take(20) {
        eprintln!("  {mismatch}");
    }
    assert!(report.mismatches.is_empty(), "{} mismatches", report.mismatches.len());
    assert!(report.scenarios > 0);
}
