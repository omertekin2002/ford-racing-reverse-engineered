//! Runs `fr3_physics::ai`, `fr3_physics::collision` and `fr3_physics::sweep` against the TypeScript engine, as
//! exercised by `engine/scripts/rust-oracle-ai.ts` into the file named by `FR3_TS_AI_ORACLE`: every installed car's
//! measured AI limits, thousands of car-to-car contacts, AI driver sequences on every installed track (random options,
//! synthetic cars that stop, slide, reverse and climb, traffic around them, zero, negative and NaN steps, resets), and,
//! with the script's `--races`, the engine's own headless AI race (`runSweepTrack`) on every track, some run to the
//! finish. Every frame's controls, driver state, car bodies, recovery timers and race status must have the same bits.
//!
//! The test is skipped without `game/` or its oracle, except under CI, where either one missing is a failure.

mod common;

use std::path::Path;

#[test]
fn ai_and_collisions_match_the_typescript_engine() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let game = root.join("game");
    let oracle = std::env::var_os("FR3_TS_AI_ORACLE").filter(|path| Path::new(path).is_file());
    let (Some(oracle), true) = (oracle, game.is_dir()) else {
        let reason = "needs game/ and FR3_TS_AI_ORACLE pointing at engine/scripts/rust-oracle-ai.ts output";
        assert!(
            std::env::var_os("CI").is_none(),
            "AI oracle test cannot run in CI: it {reason}"
        );
        eprintln!("skipping the AI oracle test: it {reason}");
        return;
    };
    let report = common::ai::replay(&game, Path::new(&oracle));
    eprintln!("AI oracle: {}", common::ai::summary(&report));
    for mismatch in report.mismatches.iter().take(20) {
        eprintln!("  {mismatch}");
    }
    assert!(report.mismatches.is_empty(), "{} mismatches", report.mismatches.len());
    assert!(report.limits > 0 && report.pairs > 0 && report.sequences > 0);
}
