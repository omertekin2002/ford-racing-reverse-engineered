// Headless AI race sweep (docs/race-sweep.md): races six AI cars from the grid on every installed track through the
// app's race step, and writes a JSON report of how often they spin out, face the wrong way, reverse, flip or stall.
//
//   npm --prefix engine run race-sweep -- [--tracks ICECR,TMONZA] [--out artifacts/race-sweep/race-sweep.json]
//                                         [--seconds 45] [--game game]
//
// Relative paths resolve against the directory npm was started from. The report holds no timestamps or timings, so
// two runs on the same Node version write identical files.

import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import {
  installedSweepTracks, loadSweepTables, loadSweepTrack, runSweepTrack, summarizeSweep, SWEEP_DT, SWEEP_LINEUP,
  SWEEP_SECONDS, type SweepTrackResult,
} from "../src/game/raceSweep.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const cwd = process.env.INIT_CWD ?? process.cwd();
const { values } = parseArgs({
  options: {
    tracks: { type: "string" },
    out: { type: "string", default: "artifacts/race-sweep/race-sweep.json" },
    seconds: { type: "string", default: String(SWEEP_SECONDS) },
    game: { type: "string", default: path.join(repo, "game") },
  },
});

const seconds = Number(values.seconds);
if (!(seconds > 0)) throw new Error(`--seconds must be positive, got ${values.seconds}`);
const vfs = await NodeVfs.open(path.resolve(cwd, values.game!));
const tables = await loadSweepTables(vfs);
const installed = installedSweepTracks(vfs, tables);
const tracks = values.tracks
  ? values.tracks.split(",").map(id => id.trim().toUpperCase()).filter(Boolean)
  : installed;
const unknown = tracks.filter(id => !installed.includes(id));
if (unknown.length) throw new Error(`Not installed: ${unknown.join(", ")}`);

const results: (SweepTrackResult | { track: string; error: string })[] = [];
for (const id of tracks) {
  const started = performance.now();
  try {
    const result = runSweepTrack(await loadSweepTrack(vfs, tables, id), tables, { seconds });
    results.push(result);
    const spins = result.cars.reduce((sum, car) => sum + car.spinOuts.length, 0);
    const wrongWay = result.cars.reduce((sum, car) => sum + car.wrongWaySeconds, 0);
    const distance = result.cars.reduce((sum, car) => sum + car.distance, 0);
    process.stderr.write(`${id.padEnd(8)} spins ${String(spins).padStart(2)}  wrong-way ${wrongWay.toFixed(1).padStart(5)} s`
      + `  distance ${distance.toFixed(0).padStart(5)} m  (${((performance.now() - started) / 1000).toFixed(1)} s)\n`);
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
  lineup: SWEEP_LINEUP,
  difficulty: "MEDIUM",
  mode: "RACING",
  seconds,
  dt: SWEEP_DT,
  totals,
  tracks: results,
};
const out = path.resolve(cwd, values.out!);
await mkdir(path.dirname(out), { recursive: true });
await writeFile(out, `${JSON.stringify(report, null, 1)}\n`);
process.stderr.write(`${JSON.stringify(totals)}\nwrote ${out}\n`);
if (totals.errors) process.exitCode = 1;
