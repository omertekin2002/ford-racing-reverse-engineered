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
//   after the last round checks the finished error. Each state also has `save`, the text saveCupProgress stores for
//   the session (engine/src/game/cupProgress.ts), which the Rust writer must repeat byte for byte.
// - {kind: "save", class, text, locked, restored}: a saved value (`text`, null for a missing key) as parseCupProgress
//   reads it against the COMP.DAT cups above (with the `locked` ones made unplayable): `restored` is null for a save
//   it refuses, else {cupId, rounds, state}. `class` names what the save tests: "season" for every state of the
//   fuzzed seasons of COMP.DAT's cups (valid between rounds; none raced or none left otherwise), and one class for each
//   kind of bad save (JSON that does not parse, not an object, an unknown version, an unknown, locked or misspelt cup,
//   no rounds or none left, a round that is not a list of ids, an id outside the field, an entrant placed twice, more
//   places than the field) beside valid saves written in other ways.
// - {kind: "write", definition, rounds, text}: saveCupProgress's text for a session restored from `rounds`, for ids
//   that JSON.stringify has to escape.
//
// The game directory defaults to the repo's game/.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { buildMenuCups } from "../src/app.js";
import { DemoAssets } from "../src/demoAssets.js";
import { parseCupProgress, saveCupProgress } from "../src/game/cupProgress.js";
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

/** What saveCupProgress stores for the session. */
function savedText(session: CupSession): string {
  let text: string | undefined;
  const storage = { getItem: () => null, setItem: (_key: string, value: string) => { text = value; } };
  if (!saveCupProgress(storage, session) || text === undefined) throw new Error("saveCupProgress refused");
  return text;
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
    save: savedText(session),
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
/** Every state's save of COMP.DAT's own cups, for parseCupProgress to read back. */
const seasonSaves: string[] = [];
for (const [cupIndex, definition] of cups.entries()) {
  for (let s = 0; s < SEASONS_PER_CUP; s++) {
    const seed = cupIndex * 1000 + s + 1;
    const steps = seasonSteps(definition, generator(seed));
    for (const step of steps as { op: string; error?: string; rounds?: unknown[]; state?: { save: string } }[]) {
      if (step.error) continue;
      if (cupIndex < definitions.length && step.state) seasonSaves.push(step.state.save);
      if (step.op === "record") rounds++;
      if (step.op === "restore") rounds += step.rounds!.length;
    }
    await write({ kind: "season", seed, definition: definitionJson(definition), steps });
    seasons++;
  }
}
// Saves, as parseCupProgress reads them against COMP.DAT's cups.
let saves = 0, accepted = 0;
const seen = new Set<string>();
async function save(className: string, text: string | null, locked: readonly string[] = []): Promise<void> {
  const key = JSON.stringify([text, locked]);
  if (seen.has(key)) return;
  seen.add(key);
  const offered = menuCups.map(cup => (locked.includes(cup.definition.id) ? { ...cup, playable: false } : cup));
  const restored = parseCupProgress(text, offered);
  await write({
    kind: "save", class: className, text, locked,
    restored: restored ? { cupId: restored.cupId, rounds: restored.rounds, state: stateJson(restored.session) } : null,
  });
  saves++;
  if (restored) accepted++;
}
for (const text of seasonSaves) await save("season", text);

const first = definitions.find((d, i) => menuCups[i]!.playable && d.rounds.length >= 3 && d.opponentCarIds.length >= 2)!;
const [a, b] = first.opponentCarIds as [string, string];
const valid = (fields: Record<string, unknown>) => JSON.stringify({ version: 1, cupId: first.id, rounds: [["player", a, null, b]], ...fields });
const withRounds = (list: unknown[]) => valid({ rounds: list });
const badSaves: [string, (string | null)[]][] = [
  ["missing", [null, ""]],
  ["unparsable", ["{", "not json", "{\"version\":1,", "undefined", "NaN", "{'version':1}", `${valid({})}x`, `\ufeff${valid({})}`]],
  ["not-an-object", ["null", "1", "\"save\"", "true", "[]", `[${valid({})}]`]],
  ["version", [
    valid({ version: 2 }), valid({ version: 0 }), valid({ version: "1" }), valid({ version: null }), valid({ version: true }),
    valid({ version: 1.5 }), valid({ version: -1 }), valid({ version: [1] }), JSON.stringify({ cupId: first.id, rounds: [["player"]] }),
  ]],
  ["cup", [
    valid({ cupId: "COMPETITION99" }), valid({ cupId: first.id.toLowerCase() }), valid({ cupId: ` ${first.id}` }),
    valid({ cupId: 1 }), valid({ cupId: null }), JSON.stringify({ version: 1, rounds: [["player"]] }), valid({ cupId: "" }),
  ]],
  ["no-rounds-or-none-left", [
    withRounds([]), withRounds(first.rounds.map(() => ["player"])), withRounds([...first.rounds.map(() => ["player"]), ["player"]]),
    valid({ rounds: null }), valid({ rounds: {} }), valid({ rounds: "player" }), JSON.stringify({ version: 1, cupId: first.id }),
  ]],
  ["round-not-a-list", [
    withRounds(["player"]), withRounds([null]), withRounds([{}]), withRounds([["player"], 1]), withRounds([[1]]), withRounds([[true]]), withRounds([[["player"]]]),
    withRounds([[{ id: "player" }]]), withRounds([["player", 0]]),
  ]],
  ["outside-the-field", [
    withRounds([["PLAYER"]]), withRounds([["nobody"]]), withRounds([[""]]), withRounds([[a.toLowerCase() === a ? a.toUpperCase() : a.toLowerCase()]]),
    withRounds([["player"], [first.playerCarId]]),
  ]],
  ["placed-twice", [withRounds([["player", "player"]]), withRounds([[a, null, a]]), withRounds([["player"], [b, a, b]])]],
  ["more-places-than-the-field", [
    withRounds([[null, null, null, null, null, null, "player"]]),
    withRounds([[...Array.from({ length: first.opponentCarIds.length + 1 }, () => null), a]]),
    withRounds([["player", ...first.opponentCarIds, null]]),
  ]],
  ["valid", [
    valid({}), valid({ version: 1.0 }), `{"version":1e0,"cupId":${JSON.stringify(first.id)},"rounds":[["player"]]}`,
    `{"version":1.0000000000000001,"cupId":${JSON.stringify(first.id)},"rounds":[["player"]]}`,
    valid({ extra: { nested: [1, "x", null] } }), JSON.stringify({ rounds: [[]], cupId: first.id, version: 1 }),
    withRounds([[]]), withRounds([[null, null, null, null, null, null]]), withRounds([["player", ...first.opponentCarIds]]),
    withRounds(first.rounds.slice(1).map(() => [a, "player"])),
    `  {\n  "version" : 1 ,\n  "cupId" : ${JSON.stringify(first.id)},\n  "rounds" : [ [ "player" , null ] ]\n}\n  `,
    `{"version":1,"cupId":${JSON.stringify(first.id)},"rounds":[["\\u0070layer"]]}`,
    `{"version":2,"version":1,"cupId":"COMPETITION99","cupId":${JSON.stringify(first.id)},"rounds":[["player"]]}`,
    `{"version":1,"cupId":${JSON.stringify(first.id)},"rounds":[["player"]],"rounds":[["player","player"]]}`,
  ]],
];
for (const [className, texts] of badSaves) for (const text of texts) await save(className, text);
for (const cup of menuCups.filter(c => c.playable)) {
  await save("locked", JSON.stringify({ version: 1, cupId: cup.definition.id, rounds: [["player"]] }), [cup.definition.id]);
}

// The writer, for ids JSON.stringify escapes.
const odd = ["QUOTE\"D", "BACK\\SLASH", "LINE\nFEED", "TAB\tBELL\u0007", "\u0000\u001f\u007f", "ÉTÉ_ÇA", "日本", "😀CAR", "</script>", "\u2028\u2029"];
const writes: { definition: CupDefinition; rounds: (string | null)[][] }[] = [
  { definition: { ...first, opponentCarIds: odd.slice(0, 5) }, rounds: [[...odd.slice(0, 5), "player"], [null, odd[2]!]] },
  { definition: { ...first, playerCarId: odd[7]!, opponentCarIds: odd.slice(5) }, rounds: [[null, ...odd.slice(5)]] },
  { definition: first, rounds: [] },
];
for (const write_ of writes) {
  const session = CupSession.restore(write_.definition, write_.rounds);
  await write({ kind: "write", definition: definitionJson(write_.definition), rounds: write_.rounds, text: savedText(session) });
}

process.stderr.write(`${definitions.length} cups, ${menuCups.filter(c => c.playable).length} playable; `
  + `${seasons} seasons of ${cups.length} cups, ${rounds} rounds replayed; `
  + `${saves} saves (${accepted} accepted), ${writes.length} writes\n`);
