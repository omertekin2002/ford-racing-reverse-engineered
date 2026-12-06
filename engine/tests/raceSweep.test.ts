import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { resolveCarConfig } from "../src/formats/databases";
import { aiCarConfigDigest, measureAiCarLimits, runAiCarLimits } from "../src/game/aiCarLimits";
import { PRECOMPUTED_AI_CAR_LIMITS, PRECOMPUTED_AI_CAR_LIMITS_V8 } from "../src/game/aiCarLimitsTable";
import { EMPTY_DRIVING, type RaceStepRacer } from "../src/game/raceStep";
import {
  CONTACT_WINDOW_SECONDS, installedSweepCars, installedSweepTracks, loadSweepTables, loadSweepTrack, runSoloSweepTrack,
  runSweepTrack, spinOutContact, stepMobileSweepRacer, summarizeSweep, summarizeSweepCars, SWEEP_DT, SWEEP_SECONDS,
  type SweepContact, type SweepTrackResult,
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

// Issue #151: these two cars spun on an empty road, MODEL_T on TMONZA at 24.95 s and F1_1948_CLONE on SUN1R at 27.5 s
// (Node 24), because the AI planned their braking and corner speeds as if every car stopped and cornered alike.
test("solo: MODEL_T alone on TMONZA and F1_1948_CLONE alone on SUN1R race 45 s without a spin-out", {
  skip: !fs.existsSync(game) ? "game/ is absent" : false,
}, async () => {
  const vfs = await NodeVfs.open(game);
  const tables = await loadSweepTables(vfs);
  assert.equal(installedSweepCars(vfs, tables).length, 148);
  for (const [trackId, car] of [["TMONZA", "MODEL_T"], ["SUN1R", "F1_1948_CLONE"]] as const) {
    const result = runSoloSweepTrack(await loadSweepTrack(vfs, tables, trackId), tables, [car]);
    assert.equal(result.cars.length, 1);
    const [solo] = result.cars;
    assert.equal(solo!.car, car);
    assert.deepEqual(solo!.spinOuts, [], `${car} spun out alone on ${trackId}: ${JSON.stringify(solo)}`);
    assert.equal(solo!.nan, false);
    // 45 s of racing: well clear of the grid.
    assert.ok(solo!.distance > SWEEP_SECONDS * 10, JSON.stringify(solo));
  }
});

// Issue #163: alone on JUNGA, F150 ran 6 m outside its lane through the fast left-hander at u ≈ 0.20–0.23, went light
// over the crest that ends it, clipped the raised verge at (1110.5, 409.5) with its right wheels at 42 m/s and rolled
// (flip reset at 25.9 s). RS200 flew 1.2 s off the crest at u ≈ 0.2575, landed 11° off its direction of travel and spun
// at 26.9 s. Solo races are identical on Node 22 and Node 24.
test("solo: F150 and RS200 alone on JUNGA race 30 s without a flip reset or a spin-out", {
  skip: !fs.existsSync(game) ? "game/ is absent" : false,
}, async () => {
  const vfs = await NodeVfs.open(game);
  const tables = await loadSweepTables(vfs);
  const result = runSoloSweepTrack(await loadSweepTrack(vfs, tables, "JUNGA"), tables, ["F150", "RS200"], { seconds: 30 });
  for (const solo of result.cars) {
    const detail = JSON.stringify(solo);
    assert.equal(solo.flipResets, 0, `${solo.car} flipped alone on JUNGA: ${detail}`);
    assert.deepEqual(solo.spinOuts, [], `${solo.car} spun out alone on JUNGA: ${detail}`);
    assert.equal(solo.nan, false);
    assert.ok(solo.distance > 30 * 25, detail);
  }
});

test("measureAiCarLimits finds the weak-braking cars the AI used to overdrive, deterministically", {
  skip: !fs.existsSync(game) ? "game/ is absent" : false,
}, async () => {
  const vfs = await NodeVfs.open(game);
  const tables = await loadSweepTables(vfs);
  const limits = (car: string) => measureAiCarLimits(resolveCarConfig(tables.vehicles, car))!;
  // The AI used to plan every car at 8 m/s² braking and 9 m/s² grip.
  for (const car of ["MODEL_T", "F1_1948_CLONE", "BRONCO_66", "F100_1956"]) {
    assert.ok(limits(car).braking < 7.5, `${car} ${JSON.stringify(limits(car))}`);
  }
  for (const car of ["MODEL_T", "F1_1948_CLONE"]) assert.ok(limits(car).cornering < 9, `${car} ${JSON.stringify(limits(car))}`);
  for (const car of ["FORD_GT", "SHELBY_GR1"]) {
    assert.ok(limits(car).braking > 13 && limits(car).cornering > 15, `${car} ${JSON.stringify(limits(car))}`);
  }
  // Measured once per car: every racer of the same car shares one result.
  const config = resolveCarConfig(tables.vehicles, "MODEL_T");
  assert.equal(measureAiCarLimits(config), measureAiCarLimits(config));
});

test("the precomputed AI car limits are a fresh measurement of every car, and edited car data is measured afresh", {
  skip: !fs.existsSync(game) ? "game/ is absent" : false,
}, async () => {
  const vfs = await NodeVfs.open(game);
  const tables = await loadSweepTables(vfs);
  const ids = [...tables.vehicles.cars.values()].map(car => car.id.toUpperCase());
  assert.deepEqual(Object.keys(PRECOMPUTED_AI_CAR_LIMITS).sort(), [...ids].sort());
  for (const id of ids) {
    const config = resolveCarConfig(tables.vehicles, id);
    const fresh = runAiCarLimits(config);
    const entry = PRECOMPUTED_AI_CAR_LIMITS[id]!;
    assert.equal(entry[0], aiCarConfigDigest(config), id);
    const measured = fresh ? [fresh.braking, fresh.cornering] : [];
    if (v8Version === PRECOMPUTED_AI_CAR_LIMITS_V8) {
      // Exact doubles: the table is what this V8 measures (`npm run ai-car-limits` regenerates it).
      assert.deepEqual(entry.slice(1), measured, id);
    } else {
      // Another V8 rounds some Math functions differently: the last digits may differ, nothing more.
      assert.equal(entry.length - 1, measured.length, id);
      (entry.slice(1) as number[]).forEach((value, i) => assert.ok(Math.abs(value - measured[i]!) <= 1e-12 * value, `${id} ${value} ${measured[i]}`));
    }
    assert.deepEqual(measureAiCarLimits(config), entry.length === 3 ? { braking: entry[1], cornering: entry[2] } : undefined, id);
  }
  // Car data that differs from the table's under a listed id has another digest, so it is driven through the runs.
  const base = resolveCarConfig(tables.vehicles, "FORD_GT");
  const edited = { ...base, car: { ...base.car, id: "FORD_GT_EDITED_FOR_TEST" } };
  const renamed = { ...edited, car: { ...edited.car, id: "MODEL_T" } };
  assert.notEqual(aiCarConfigDigest(renamed), PRECOMPUTED_AI_CAR_LIMITS.MODEL_T![0]);
  assert.deepEqual(runAiCarLimits(renamed), runAiCarLimits(base));
});

test("spinOutContact tells a car contact from a wall or ground impact within the 1.5 s window", () => {
  assert.equal(CONTACT_WINDOW_SECONDS, 1.5);
  assert.equal(spinOutContact(10, -Infinity, -Infinity), null);
  assert.equal(spinOutContact(10, 9, -Infinity), "car");
  assert.equal(spinOutContact(10, 8.5, 2), "car");
  assert.equal(spinOutContact(10, 8.4, 9.9), "wall");
  assert.equal(spinOutContact(10, 9.5, 10), "both");
  assert.equal(spinOutContact(10, 8.4, 8.4), null);
});

const spinOut = (contact: SweepContact) => ({ time: 1, afterContact: contact !== null, contact });
const sweepCar = (name: string, spinOuts: readonly SweepContact[], distance: number, wrongWaySeconds = 0) => ({
  car: name, distance, spinOuts: spinOuts.map(spinOut), wrongWaySeconds, reversingSeconds: 0, flipResets: 0, nan: false,
});

test("summarizeSweepCars totals each car over every track that raced, with its spin-outs by contact", () => {
  const totals = summarizeSweepCars([
    { track: "A", cars: [sweepCar("X", ["car"], 100), sweepCar("Y", [], 50, 3)] },
    { track: "B", error: "failed" },
    { track: "C", cars: [sweepCar("Y", ["both", null], 25)] },
  ]);
  assert.deepEqual(totals, [
    {
      car: "X", pairs: 1, spinOuts: 1, spinOutsAfterContact: 1,
      spinOutsByContact: { car: 1, wall: 0, both: 0, none: 0, afterCar: 1, afterWall: 0 },
      flipResets: 0, wrongWayPairs: 0, nanPairs: 0, distance: 100,
    },
    {
      car: "Y", pairs: 2, spinOuts: 2, spinOutsAfterContact: 1,
      spinOutsByContact: { car: 0, wall: 0, both: 1, none: 1, afterCar: 1, afterWall: 1 },
      flipResets: 0, wrongWayPairs: 1, nanPairs: 0, distance: 75,
    },
  ]);
});

test("summarizeSweep counts spin-outs by the contact that preceded them", () => {
  const totals = summarizeSweep([
    { track: "A", cars: [sweepCar("X", ["car", "wall", null], 100), sweepCar("Y", ["both"], 50)] },
    { track: "B", error: "failed" },
    { track: "C", cars: [sweepCar("X", ["car"], 10)] },
  ]);
  assert.equal(totals.spinOuts, 5);
  assert.equal(totals.spinOutsAfterContact, 4);
  assert.deepEqual(totals.spinOutsByContact, { car: 2, wall: 1, both: 1, none: 1, afterCar: 3, afterWall: 2 });
  const { car, wall, both, none } = totals.spinOutsByContact;
  assert.equal(car + wall + both + none, totals.spinOuts);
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
