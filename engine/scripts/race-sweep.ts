// Headless AI race sweep (docs/race-sweep.md): races six AI cars from the grid on every installed track through the
// app's race step, and writes a JSON report of how often they spin out, face the wrong way, reverse, flip or stall.
// With --solo, it races each car alone instead (by default every installed car).
//
//   npm --prefix engine run race-sweep -- [--solo] [--tracks ICECR,TMONZA] [--cars MODEL_T,F150] [--mode RACELINE]
//                                         [--difficulty HARD] [--out artifacts/race-sweep/race-sweep.json] [--seconds 45] [--game game]
//
// --mode OVERTAKE races each track until its result (the target reached, or the track's time limit), and --mode DRAFTING
// until every rival is caught or its clock runs out, unless --seconds says otherwise.
//
// Relative paths resolve against the directory npm was started from. The report holds no timestamps or timings, so
// two runs on the same Node version write identical files.

import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import {
  installedSweepCars, installedSweepTracks, loadSweepTables, loadSweepTrack, runSoloSweepTrack, runSweepTrack,
  summarizeSweep, summarizeSweepCars, SWEEP_DT, SWEEP_LINEUP, SWEEP_SECONDS, type SweepTrackResult,
} from "../src/game/raceSweep.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const cwd = process.env.INIT_CWD ?? process.cwd();
const { values } = parseArgs({
  options: {
    solo: { type: "boolean", default: false },
    tracks: { type: "string" },
    cars: { type: "string" },
    out: { type: "string", default: "artifacts/race-sweep/race-sweep.json" },
    seconds: { type: "string" },
    mode: { type: "string", default: "RACING" },
    difficulty: { type: "string", default: "MEDIUM" },
    game: { type: "string", default: path.join(repo, "game") },
  },
});

const modes = ["RACING", "RACING_BOOST", "RACELINE", "OVERTAKE", "DRAFTING"] as const;
const mode = modes.find(m => m === values.mode?.toUpperCase());
if (!mode) throw new Error(`--mode must be one of ${modes.join(", ")}, got ${values.mode}`);
// OVERTAKE and DRAFTING run to their result by default; the other modes for SWEEP_SECONDS.
const seconds = values.seconds !== undefined ? Number(values.seconds)
  : mode === "OVERTAKE" || mode === "DRAFTING" ? Infinity : SWEEP_SECONDS;
if (!(seconds > 0)) throw new Error(`--seconds must be positive, got ${values.seconds}`);
const vfs = await NodeVfs.open(path.resolve(cwd, values.game!));
const tables = await loadSweepTables(vfs);
const installed = installedSweepTracks(vfs, tables);
const tracks = values.tracks
  ? values.tracks.split(",").map(id => id.trim().toUpperCase()).filter(Boolean)
  : installed;
const unknown = tracks.filter(id => !installed.includes(id));
if (unknown.length) throw new Error(`Not installed: ${unknown.join(", ")}`);
const solo = values.solo!;
if (solo && mode !== "RACING") throw new Error("--solo races RACING only");
const difficulties = ["EASY", "MEDIUM", "HARD"] as const;
const difficulty = difficulties.find(d => d === values.difficulty?.toUpperCase());
if (!difficulty) throw new Error(`--difficulty must be one of ${difficulties.join(", ")}, got ${values.difficulty}`);
const installedCars = installedSweepCars(vfs, tables);
const cars: readonly string[] = values.cars
  ? values.cars.split(",").map(id => id.trim().toUpperCase()).filter(Boolean)
  : solo ? installedCars : SWEEP_LINEUP;
const unknownCars = cars.filter(id => !installedCars.includes(id));
if (unknownCars.length) throw new Error(`Cars not installed: ${unknownCars.join(", ")}`);
if (!cars.length) throw new Error("--cars lists no cars");

const results: (SweepTrackResult | { track: string; error: string })[] = [];
for (const id of tracks) {
  const started = performance.now();
  try {
    const track = await loadSweepTrack(vfs, tables, id);
    const result = solo ? runSoloSweepTrack(track, tables, cars, { seconds, difficulty })
      : runSweepTrack(track, tables, { lineup: cars, seconds, mode, difficulty });
    results.push(result);
    const spins = result.cars.reduce((sum, car) => sum + car.spinOuts.length, 0);
    const wrongWay = result.cars.reduce((sum, car) => sum + car.wrongWaySeconds, 0);
    const distance = result.cars.reduce((sum, car) => sum + car.distance, 0);
    const overtake = result.overtake
      ? `  overtakes ${String(result.overtake.overtakes).padStart(2)}/${result.overtake.required}${result.overtake.reached ? " reached" : ""}`
      : result.drafting
        ? `  caught ${result.drafting.caught}/${result.drafting.rivals}${result.drafting.won ? " won" : " lost"} at ${result.drafting.raceTime.toFixed(1)} s`
        : "";
    process.stderr.write(`${id.padEnd(8)} spins ${String(spins).padStart(2)}  wrong-way ${wrongWay.toFixed(1).padStart(5)} s`
      + `  distance ${distance.toFixed(0).padStart(5)} m${overtake}  (${((performance.now() - started) / 1000).toFixed(1)} s)\n`);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    results.push({ track: id, error: message });
    process.stderr.write(`${id.padEnd(8)} ERR ${message}\n`);
  }
}

const totals = summarizeSweep(results);
const report = {
  version: 1,
  node: process.version,
  v8: process.versions.v8,
  sweep: solo ? "solo" : "traffic",
  cars,
  lineup: solo ? undefined : cars,
  difficulty,
  mode,
  // null: OVERTAKE or DRAFTING raced each track until its result.
  seconds: Number.isFinite(seconds) ? seconds : null,
  dt: SWEEP_DT,
  totals,
  carTotals: summarizeSweepCars(results),
  tracks: results,
};
const out = path.resolve(cwd, values.out!);
await mkdir(path.dirname(out), { recursive: true });
await writeFile(out, `${JSON.stringify(report, null, 1)}\n`);
process.stderr.write(`${JSON.stringify(totals)}\nwrote ${out}\n`);
if (totals.errors) process.exitCode = 1;
