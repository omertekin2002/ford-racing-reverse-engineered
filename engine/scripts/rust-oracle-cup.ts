// Writes what the TypeScript engine's cup rules (engine/src/game/cupSession.ts) compute, for the Rust fr3-play cup
// test (rust/crates/fr3-play/tests/cup_oracle.rs) to repeat, one JSON line each.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-cup.ts [game-dir] > oracle-cup.jsonl
//
// Lines:
// - {kind: "cup", definition, unsupported, playable}: each COMP.DAT cup as cupDefinitions reads it, the modes it needs
//   that the engine does not play, and whether the menus offer it (buildMenuCups, over DemoAssets' installed cars and
//   tracks).
// - {kind: "season", seed, definition, steps}: a seeded, fuzzed season of one cup (COMP.DAT's, or a made-up one with
//   duplicate rivals, a rival in the player's car, ids in another case, few rivals or no rounds). Each step is
//   {op: "new"} or {op: "restore", rounds} (which start the season) or {op: "record", finishers}, with what it gave:
//   {error} (the RangeError's message) or {result, state}, the round result and the session's whole state after it
//   (rounds, pointsOf, placeIn, standings, playerPosition). Finishing orders are shuffled; some lock the player in
//   ELIMINATION's knock-out places, flag the player (or a wrong row too), leave the player or rivals out, add unknown
//   or duplicate cars, change the ids' case or run past six rows; restore inputs include every invalid kind. A record
//   after the last round checks the finished error.
//
// The game directory defaults to the repo's game/.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { buildMenuCups } from "../src/app.js";
import { DemoAssets } from "../src/demoAssets.js";
import {
  CUP_PLAYER_ID, CupSession, cupDefinitions, unsupportedCupModes,
  type CupDefinition, type CupFinisher, type CupRoundResult,
} from "../src/game/cupSession.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const assets = await DemoAssets.load(await NodeVfs.open(root));

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

/** mulberry32: a small seeded generator, so the seasons are the same on every run. */
function generator(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function definitionJson(d: CupDefinition): object {
  return {
    id: d.id, number: d.number, titleKey: d.titleKey, icon: d.icon ?? null, cup: d.cup ?? null,
    difficulty: d.difficulty, playerCarId: d.playerCarId, opponentCarIds: d.opponentCarIds,
    rounds: d.rounds.map(r => ({ trackId: r.trackId, laps: r.laps, gameplayId: r.gameplayId })),
  };
}

function resultJson(result: CupRoundResult): object {
  return { order: result.order, places: [...result.places], points: [...result.points] };
}

function stateJson(session: CupSession): object {
  const round = session.currentRound;
  const ids = [...session.entrants.map(e => e.id), "nobody"];
  return {
    roundIndex: session.roundIndex,
    roundCount: session.roundCount,
    finished: session.finished,
    currentRound: round ? { trackId: round.trackId, laps: round.laps, gameplayId: round.gameplayId, mode: round.mode } : null,
    entrants: session.entrants.map(e => [e.id, e.carId, e.isPlayer]),
    rounds: session.rounds.map(resultJson),
    pointsOf: ids.map(id => [id, session.pointsOf(id)]),
    placeIn: ids.map(id => [id, Array.from({ length: session.roundCount + 1 }, (_, r) => session.placeIn(r, id) ?? null)]),
    standings: session.standings().map(s => [s.entrant.id, s.points, s.position]),
    playerPosition: session.playerPosition(),
  };
}

const definitions = cupDefinitions(assets.competitions);
if (!definitions.length) throw new Error(`no COMP.DAT cups under ${root}`);
const menuCups = buildMenuCups(definitions, {
  carIds: assets.installedCars.map(cfg => cfg.car.id), trackIds: assets.installedTracks.map(t => t.id),
});
for (const [index, definition] of definitions.entries()) {
  await write({
    kind: "cup", definition: definitionJson(definition), unsupported: unsupportedCupModes(definition),
    playable: menuCups[index]!.playable,
  });
}

/** Made-up cups for the corners COMP.DAT does not have. */
function madeUp(base: CupDefinition): CupDefinition[] {
  const [a, b, c, d] = base.opponentCarIds;
  return [
    { ...base, id: "DUPLICATE_RIVALS", number: 0, opponentCarIds: [a!, a!, b!, c!, a!] },
    { ...base, id: "COMPETITION_PLAYER_CAR", opponentCarIds: [a!, base.playerCarId, b!, base.playerCarId, c!] },
    {
      ...base, id: "CASES9", playerCarId: base.playerCarId.toLowerCase(),
      opponentCarIds: [a!.toLowerCase(), b!, c!.toLowerCase(), d!],
    },
    { ...base, id: "COMPETITION_FEW7", opponentCarIds: [b!, c!], rounds: base.rounds.slice(0, 1) },
    { ...base, id: "COMPETITION_EMPTY", opponentCarIds: [] },
    { ...base, id: "COMPETITION_NO_ROUNDS", rounds: [] },
    {
      ...base, id: "COMPETITION_MIXED", rounds: [
        ...base.rounds, { trackId: "ENGAF", laps: 2, gameplayId: "DUEL" }, { trackId: "ICEAF", laps: 1, gameplayId: "DRAFTING" },
        { trackId: "ENGAF", laps: 2, gameplayId: "DUEL" },
      ],
    },
  ];
}

const cups = [...definitions, ...madeUp(definitions.find(d => d.opponentCarIds.length >= 4)!)];
const SEASONS_PER_CUP = 40;

function seasonSteps(definition: CupDefinition, random: () => number): object[] {
  const pick = <T>(list: readonly T[]): T => list[Math.floor(random() * list.length)]!;
  const chance = (p: number) => random() < p;
  const shuffle = <T>(list: readonly T[]): T[] => {
    const out = [...list];
    for (let i = out.length - 1; i > 0; i--) {
      const j = Math.floor(random() * (i + 1));
      [out[i], out[j]] = [out[j]!, out[i]!];
    }
    return out;
  };
  const insert = <T>(list: T[], item: T) => list.splice(Math.floor(random() * (list.length + 1)), 0, item);
  const steps: object[] = [];
  const attempt = (step: Record<string, unknown>, run: () => CupRoundResult | undefined, session: () => CupSession | undefined) => {
    try {
      const result = run();
      steps.push({ ...step, result: result ? resultJson(result) : null, state: stateJson(session()!) });
      return true;
    } catch (error) {
      if (!(error instanceof RangeError)) throw error;
      steps.push({ ...step, error: error.message });
      return false;
    }
  };

  let session: CupSession | undefined;
  const ids = [CUP_PLAYER_ID, ...definition.opponentCarIds];
  if (chance(0.3)) {
    // A saved season: some rounds of entrant ids (null for a row that matched nobody), now and then an invalid one.
    const count = Math.floor(random() * (definition.rounds.length + 1)) + (chance(0.05) ? 1 : 0);
    const rounds: (string | null)[][] = [];
    for (let r = 0; r < count; r++) {
      let saved: (string | null)[] = shuffle(ids).map(id => (chance(0.12) ? null : id));
      if (chance(0.25)) saved = saved.slice(0, Math.floor(random() * (saved.length + 1)));
      const broken = random();
      if (broken < 0.03) saved.push(...Array.from({ length: Math.max(0, 7 - saved.length) }, () => null));
      else if (broken < 0.06) saved[Math.floor(random() * Math.max(1, saved.length))] = pick(["NOPE", "PLAYER", ""]);
      else if (broken < 0.09 && saved.length > 1) saved[saved.length - 1] = saved[0] ?? CUP_PLAYER_ID;
      rounds.push(saved);
    }
    if (!attempt({ op: "restore", rounds }, () => {
      session = CupSession.restore(definition, rounds);
      return undefined;
    }, () => session)) return steps;
  } else if (!attempt({ op: "new" }, () => {
    session = new CupSession(definition);
    return undefined;
  }, () => session)) return steps;

  const live = session!;
  const roundsLeft = live.roundCount - live.roundIndex;
  for (let r = 0; r <= roundsLeft; r++) {
    const round = live.currentRound;
    const entrants = live.entrants;
    let rows: { carId: string; isPlayer?: boolean; player: boolean }[] = shuffle(entrants)
      .map(e => ({ carId: e.carId, player: e.isPlayer }));
    if (round?.mode === "ELIMINATION" && chance(0.4)) {
      // The player knocked out on the first lap: locked in 5th or 6th, the other knock-out beside it.
      const player = rows.findIndex(row => row.player);
      const [row] = rows.splice(player, 1);
      rows.splice(Math.min(rows.length, pick([4, 5])), 0, row!);
    }
    if (chance(0.1)) rows = rows.filter(row => !row.player);
    if (chance(0.2)) {
      for (let k = 1 + Math.floor(random() * 3); k > 0 && rows.length; k--) rows.splice(Math.floor(random() * rows.length), 1);
    }
    if (chance(0.2)) for (let k = 1 + Math.floor(random() * 2); k > 0; k--) insert(rows, { carId: `UNKNOWN_${k}`, player: false });
    if (chance(0.15) && definition.opponentCarIds.length) insert(rows, { carId: pick(definition.opponentCarIds), player: false });
    if (chance(0.1)) insert(rows, { carId: definition.playerCarId, player: false });
    if (chance(0.2)) rows = rows.map(row => ({ ...row, carId: chance(0.5) ? row.carId.toLowerCase() : row.carId.toUpperCase() }));
    const flag = random();
    for (const row of rows) {
      if (flag < 0.5 && row.player) row.isPlayer = true;
      else if (flag < 0.6) row.isPlayer = false;
    }
    if (chance(0.08) && rows.length) rows[Math.floor(random() * rows.length)]!.isPlayer = true;
    const finishers: CupFinisher[] = rows.map(({ carId, isPlayer }) => (isPlayer === undefined ? { carId } : { carId, isPlayer }));
    attempt({ op: "record", finishers }, () => live.recordRound(finishers), () => live);
  }
  return steps;
}

let seasons = 0, rounds = 0;
for (const [cupIndex, definition] of cups.entries()) {
  for (let s = 0; s < SEASONS_PER_CUP; s++) {
    const seed = cupIndex * 1000 + s + 1;
    const steps = seasonSteps(definition, generator(seed));
    for (const step of steps as { op: string; error?: string; rounds?: unknown[] }[]) {
      if (step.error) continue;
      if (step.op === "record") rounds++;
      if (step.op === "restore") rounds += step.rounds!.length;
    }
    await write({ kind: "season", seed, definition: definitionJson(definition), steps });
    seasons++;
  }
}
process.stderr.write(`${definitions.length} cups, ${menuCups.filter(c => c.playable).length} playable; `
  + `${seasons} seasons of ${cups.length} cups, ${rounds} rounds replayed\n`);
