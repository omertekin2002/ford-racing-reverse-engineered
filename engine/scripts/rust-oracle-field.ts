// Writes the AI field the TypeScript engine races (pickRaceField, engine/src/app.ts, which FordRacing3App.pickOpponents
// calls) for the Rust fr3-play field test (rust/crates/fr3-play/tests/field_oracle.rs) to repeat, one JSON line each.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-field.ts [game-dir] > oracle-field.jsonl
//
// Lines:
// - {kind: "installed", cars: [[id, CAR_GROUP_TYPE or null]]}: DemoAssets.installedCars, in its order (the order
//   the field is spread over).
// - {kind: "field", player, mode, fieldType, opponents, opponentIds, picked}: for every installed player car, MIX and
//   MATCH, RACING with 0 to 5 opponents, RACING_BOOST with 2 and 5, and ELIMINATION, RACELINE, OVERTAKE and DRAFTING
//   (which race six cars whatever the OPPONENTS count says, written as 5); opponentIds is [] there.
// - {kind: "quick", index, player, mode, opponents, opponentIds, picked}: QUICK RACE's presets as
//   buildQuickRaceSetups makes them (in the menus' rotation order), with the field they race.
//
// The game directory defaults to the repo's game/.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { buildQuickRaceSetups, pickRaceField } from "../src/app.js";
import { DemoAssets } from "../src/demoAssets.js";
import type { RaceMode } from "../src/game/raceManager.js";
import type { RaceFieldType } from "../src/ui/menuController.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const assets = await DemoAssets.load(await NodeVfs.open(root));

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

const cars = assets.installedCars;
if (!cars.length) throw new Error(`no installed cars under ${root}`);
const ids = cars.map(c => c.car.id);
const groups = new Map(cars.map(c => [c.car.id, c.car.fields.CAR_GROUP_TYPE]));
const groupOf = (id: string) => groups.get(id);
await write({ kind: "installed", cars: cars.map(c => [c.car.id, c.car.fields.CAR_GROUP_TYPE ?? null]) });

const cases: { mode: RaceMode; opponents: number }[] = [
  ...[0, 1, 2, 3, 4, 5].map(opponents => ({ mode: "RACING" as RaceMode, opponents })),
  ...[2, 5].map(opponents => ({ mode: "RACING_BOOST" as RaceMode, opponents })),
  ...(["ELIMINATION", "RACELINE", "OVERTAKE", "DRAFTING"] as const).map(mode => ({ mode, opponents: 5 })),
];
let lines = 0;
for (const player of ids) {
  for (const fieldType of ["MIX", "MATCH"] as RaceFieldType[]) {
    for (const { mode, opponents } of cases) {
      const picked = pickRaceField(ids, groupOf, player, { mode, opponents, fieldType });
      await write({ kind: "field", player, mode, fieldType, opponents, opponentIds: [], picked });
      lines++;
    }
  }
}

const quick = buildQuickRaceSetups(assets.quickRaces, {
  hasCar: id => groups.has(id),
  installedTrackIds: new Set(assets.installedTracks.map(t => t.id.toLowerCase())),
  defaultTrackId: assets.defaultTrackId,
  fallbackCarId: ids[0]!,
});
for (const [index, setup] of quick.entries()) {
  const picked = pickRaceField(ids, groupOf, setup.carId, setup);
  await write({
    kind: "quick", index, player: setup.carId, mode: setup.mode, opponents: setup.opponents ?? 5,
    opponentIds: setup.opponentIds ?? [], picked,
  });
  lines++;
}
process.stderr.write(`${cars.length} installed cars, ${lines} fields\n`);
