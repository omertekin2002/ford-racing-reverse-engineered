import assert from "node:assert/strict";
import fs from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  installedSweepTracks, loadSweepTables, loadSweepTrack, runSweepTrack, summarizeSweep, type SweepTrackResult,
} from "../src/game/raceSweep";
import { NodeVfs } from "../src/vfs/nodeVfs";
import { v8Version } from "./goldenHash";

const game = fileURLToPath(new URL("../../game", import.meta.url));

/**
 * The default six-car sweep (docs/race-sweep.md) on the three tracks issue #144 singled out, measured before the AI
 * traffic fix at commit 4d1f8f5. V8 versions round some `Math` functions differently and the race is chaotic, so each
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
