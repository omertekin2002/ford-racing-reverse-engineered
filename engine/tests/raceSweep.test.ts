import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { resolveCarConfig } from "../src/formats/databases";
import { EMPTY_DRIVING, type RaceStepRacer } from "../src/game/raceStep";
import {
  installedSweepTracks, loadSweepTables, loadSweepTrack, runSweepTrack, stepMobileSweepRacer, summarizeSweep,
  SWEEP_DT, type SweepTrackResult,
} from "../src/game/raceSweep";
import { TrackSpatial } from "../src/physics/trackSpatial";
import { VehiclePhysics } from "../src/physics/vehiclePhysics";
import { NodeVfs } from "../src/vfs/nodeVfs";
import { v8Version } from "./goldenHash";

const game = fileURLToPath(new URL("../../game", import.meta.url));

/**
 * The default six-car sweep (docs/race-sweep.md) on the three tracks issue #144 singled out, measured on the pre-fix
 * AI/collision code from commit 6c281fc. V8 versions round some `Math` functions differently and the race is chaotic, so each
 * Node version races differently and has its own baseline: Node 22 (CI) and Node 24.
 */
const BASELINES: Readonly<Record<string, {
  spinOuts: number; wrongWayPairs: number; reversingSeconds: number; flipResets: number; distance: number;
}>> = {
  "12.4": { spinOuts: 16, wrongWayPairs: 7, reversingSeconds: 0, flipResets: 0, distance: 16234.1 },
  "13.6": { spinOuts: 13, wrongWayPairs: 6, reversingSeconds: 0, flipResets: 0, distance: 17182.8 },
};
const baseline = BASELINES[v8Version];

// The full sweep's targets (wrong-way pairs −75%, spin-outs −50%) are measured over 750 car-track pairs
// (docs/race-sweep.md). Over 18 pairs a single wrong-way pair is a sixth of the baseline, so this test asks for both
// counts to at least halve, and holds the no-regression limits exactly.
test("AI traffic on ICECR, TMONZA and JUNGC: spin-outs and wrong-way pairs halve, nothing else regresses", {
  skip: !fs.existsSync(game) ? "game/ is absent"
    : !baseline ? `no baseline recorded for V8 ${v8Version} (recorded: ${Object.keys(BASELINES).join(", ")})` : false,
}, async () => {
  const vfs = await NodeVfs.open(game);
  const tables = await loadSweepTables(vfs);
  const tracks = ["ICECR", "TMONZA", "JUNGC"];
  assert.deepEqual(tracks.filter(id => !installedSweepTracks(vfs, tables).includes(id)), []);
  const results: SweepTrackResult[] = [];
  for (const id of tracks) results.push(runSweepTrack(await loadSweepTrack(vfs, tables, id), tables));
  const totals = summarizeSweep(results);
  const detail = JSON.stringify(totals);

  assert.equal(totals.pairs, 18);
  assert.equal(totals.nanPairs, 0, detail);
  assert.ok(totals.flipResets <= baseline!.flipResets, detail);
  assert.ok(totals.reversingSeconds <= baseline!.reversingSeconds, detail);
  assert.ok(totals.distance >= baseline!.distance * 0.95, detail);
  assert.ok(totals.spinOuts <= baseline!.spinOuts * 0.5, detail);
  assert.ok(totals.wrongWayPairs <= baseline!.wrongWayPairs * 0.5, detail);
  const shelby = results.find(r => r.track === "ICECR")!.cars.find(car => car.car === "SHELBY_GR1")!;
  assert.deepEqual(shelby.spinOuts, [], "SHELBY_GR1 spun out in ICECR traffic");
});

test("sweep flipResets counts both physics 1 s rollover auto-rights and AI 2 s resets", {
  skip: !fs.existsSync(game) ? "game/ is absent" : false,
}, async () => {
  const vfs = await NodeVfs.open(game);
  const tables = await loadSweepTables(vfs);
  const flat = new TrackSpatial([], undefined, {
    version: 1, creationDate: "", timestamp: 0, sceneName: "", tolerance: 0, reverse: false,
    length: 100, edgeModifier: 1, flyingLapStartInterpolant: 0, metadata: {},
    points: [
      { position: [0, 0, 0], width: 20, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 0 },
      { position: [0, 0, 100], width: 20, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 0 },
    ],
  });
  const config = resolveCarConfig(tables.vehicles, "FORD_GT");

  // Path 1: VehiclePhysics auto-rights a continuously inverted car after 1 s, before AI's 2 s timer expires.
  const physicsCar = new VehiclePhysics(config, flat, { position: [0, 0.5, 10], yaw: 0 });
  const physicsRacer: RaceStepRacer = { physics: physicsCar, lowSpeedTimer: 0, flippedTimer: 0 };
  physicsCar.state.orientation = [0, 0, 1, 0];
  physicsCar.state.up = [0, -1, 0];
  physicsCar.state.right = [-1, 0, 0];
  let physicsResets = 0;
  for (let i = 0; i < 75; i++) {
    physicsResets += stepMobileSweepRacer(physicsRacer, SWEEP_DT, "RACING", 5 + i * SWEEP_DT, () => EMPTY_DRIVING);
  }
  assert.equal(physicsCar.rolloverResets, 1);
  assert.equal(physicsResets, 1);
  assert.ok(physicsCar.state.up[1] > 0.9);

  // Path 2: AI 2 s upright reset triggers when flippedTimer crosses the threshold.
  const aiCar = new VehiclePhysics(config, flat, { position: [0, 0.5, 10], yaw: 0 });
  const aiRacer: RaceStepRacer = { physics: aiCar, lowSpeedTimer: 0, flippedTimer: 1.99 };
  aiCar.state.orientation = [0, 0, 1, 0];
  aiCar.state.up = [0, -1, 0];
  aiCar.state.right = [-1, 0, 0];
  const aiResets = stepMobileSweepRacer(aiRacer, SWEEP_DT, "RACING", 5, () => EMPTY_DRIVING);
  assert.equal(aiCar.rolloverResets, 0);
  assert.equal(aiResets, 1);
  assert.ok(aiCar.state.up[1] > 0.9);
});
