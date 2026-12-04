// Writes what the TypeScript engine's race and career database parsers (engine/src/formats/databases.ts) return for
// GAMEDATA.DAT, the DIFFMULT tables, RULES.DAT, every race definition, COMP.DAT, WORLD.DAT, the reward objectives,
// UNLOCK.DAT and generated variants of them, one JSON line at a time, for the Rust fr3-formats corpus test
// (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-race.ts [game-dir] > oracle-race.jsonl
//
// As in rust-oracle-tracks.ts, everything is written as nested arrays, never objects; JavaScript numbers are written as
// the hex bits of their little-endian IEEE 754 encoding, so -0 is compared exactly; absent optional values are null. A
// parse that succeeds is written as [result] and one that throws as [message]. The results:
//   gameData      [global fields, [easy fields, medium fields, hard fields]]
//   seconds, skills, timeAttack
//                 [easy, medium, hard], each a row of numbers (parseDifficultyMultipliers with that kind)
//   rules         [entries], each [key, [id, fields]]
//   race, quickRace
//                 [trackId, gameplayId, laps, [[carId, control, playerIndex, team]]]
//   competitions  [entries], each [key, [id, fields, [cars], [[trackId, laps, gameplayId]]]]
//   world         [[[rating, score]], [[level, points]]], in Map order
//   rewards       [entries], each [key, [id, [[type, values, goal fields, [[[type, target]]]]]]], where an integer
//                 value is written as [bits] and an identifier as itself
//   unlocks       [[collectionTotal, driverRating, choice, [challenges]]]
// where fields lists the schema's tags in schema order (TAGS below), each value or null.
//
// The lines:
// - {kind, path, parsed} for each corpus file and the parser it is read with: GAMEDATA.DAT (gameData), each
//   DIFFMULT/ file with all three multiplier kinds, GAMEPLAY/RULES.DAT (rules), every other GAMEPLAY/ file with both
//   race and quickRace, COMP.DAT (competitions), WORLD.DAT (world), every REWARD/ file (rewards) and every UNLOCK/
//   file (unlocks).
// - {fuzz, kind, path, segments, digest} for each generated case (a fixed seed): the file's text split on "\n", with
//   lines dropped, duplicated, swapped, retagged, renumbered, cut or edited, then joined with "\n". segments rebuilds
//   it: [start, end] is the file's lines start..end, a string is a line of its own. digest is the first 16 hex digits
//   of the SHA-256 of the JSON of what the parser returns (or [message]).
//
// The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  parseCollectionUnlocks,
  parseCompetitions,
  parseDifficultyMultipliers,
  parseGameData,
  parseQuickRace,
  parseRaceDefinition,
  parseRewardObjectives,
  parseRulesDatabase,
  parseWorldRatings,
  readDatabaseText,
  type Database,
  type RaceDefinition,
} from "../src/formats/databases.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};

/** Numbers as their bits, recursively; undefined as null. */
function enc(value: unknown): unknown {
  if (typeof value === "number") return f64Bits(value);
  if (Array.isArray(value)) return value.map(enc);
  if (value === undefined) return null;
  if (typeof value === "string" || typeof value === "boolean" || value === null) return value;
  throw new Error(`cannot describe ${typeof value}`);
}

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

const digest = (value: unknown): string => createHash("sha256").update(JSON.stringify(value)).digest("hex").slice(0, 16);

function attempt(describe: () => unknown): unknown {
  try {
    return [describe()];
  } catch (error) {
    return [error instanceof Error ? error.message : String(error)];
  }
}

/** The schemas' keys, in their order in databases.ts. */
const TAGS = {
  game: [
    "MULTIPLAYER_CATCHUP_LEADER_POWER_ADJUSTMENT", "MULTIPLAYER_CATCHUP_LOSER_POWER_ADJUSTMENT",
    "MULTIPLAYER_CATCHUP_MIN_RANGE", "MULTIPLAYER_CATCHUP_MAX_RANGE",
  ],
  ai: [
    "DIFFICULTY_LINE_VARIATION", "DIFFICULTY_OVERTAKE_CLEARANCE", "CATCHUP_ADDITIONAL_START_POWER",
    "CATCHUP_SUBTRACTIVE_START_POWER", "CATCHUP_ADDITIONAL_POWER", "CATCHUP_SUBTRACTIVE_POWER",
    "AI_OVERTAKE_POWER_MODIFIER", "AI_DRAFTING_POWER_MODIFIER", "AI_RACELINE_POWER_BOOST", "CATCHUP_RANGE_AHEAD",
    "CATCHUP_RANGE_BEHIND", "CATCHUP_START_FADEOUT", "CATCHUP_STOP_FADEOUT", "CATCHUP_PACK_SPREAD", "CATCHUP_PACK_SHIFT",
    "CATCHUP_PACK_RATE_OF_CHANGE_PER_LAP", "CAR_BASE_DIFFICULTY_LEVEL", "CAR_DIFFICULTY_LEVEL_SPREAD",
  ],
  rules: [
    "ICON_FILENAME", "INGAME_TEXT_ENUM", "CUP_TEXT", "HELP", "HOWTO", "DESCRIPTION_TEXT", "SPEECH_TYPE", "MIN_CARS",
    "MAX_CARS", "MAX_LAPS", "MULTIPLAYER", "UNLOCKED",
  ],
  race: ["TRACK", "GAMEPLAY", "NUMBER_OF_LAPS"],
  participant: ["CAR", "CONTROL", "PLAYER_INDEX", "TEAM"],
  competition: ["ICON_FILENAME", "CUP_FILENAME", "TYPE", "SPEECH_TYPE", "DIFFICULTY_LEVEL", "CAR_TYPE"],
  goal: ["NAME", "DIFFICULTY_LEVEL"],
} as const;

/** Throws if `value` has a key with a value outside `keys`: a field this script does not know. */
function known(value: object, keys: readonly string[]): void {
  for (const [key, field] of Object.entries(value)) {
    if (field !== undefined && !keys.includes(key)) throw new Error(`unknown field ${key}`);
  }
}

/** The listed tags' values in order. */
function fields(tags: readonly string[], values: object, extra: readonly string[] = []): unknown[] {
  known(values, [...tags, ...extra]);
  return tags.map(tag => enc((values as Record<string, unknown>)[tag]));
}

const describeDatabase = <T>(db: Database<T>, describe: (record: T) => unknown[]): unknown[] =>
  [...db].map(([key, record]) => [key, describe(record)]);

function describeRace(r: RaceDefinition): unknown {
  known(r, ["trackId", "gameplayId", "laps", "participants"]);
  return [
    r.trackId, r.gameplayId, enc(r.laps),
    r.participants.map(p => {
      known(p, ["carId", "control", "playerIndex", "team"]);
      return [p.carId, p.control, enc(p.playerIndex), enc(p.team)];
    }),
  ];
}

/** The difficulty levels in the order Rust's DifficultyLevel::ALL lists them. */
const LEVELS = ["EASY", "MEDIUM", "HARD"] as const;

/** Each kind's parser and description. */
const KINDS: Record<string, (text: string) => unknown> = {
  gameData: text => attempt(() => {
    const g = parseGameData(text);
    known(g, ["global", "difficulty"]);
    known(g.difficulty, LEVELS);
    return [fields(TAGS.game, g.global), LEVELS.map(level => fields(TAGS.ai, g.difficulty[level]))];
  }),
  ...Object.fromEntries(([["seconds", "SECONDS"], ["skills", "SKILLS"], ["timeAttack", "TIMEATTA"]] as const).map(
    ([kind, name]) => [kind, (text: string) => attempt(() => {
      const m = parseDifficultyMultipliers(text, name);
      known(m, LEVELS);
      return LEVELS.map(level => enc(m[level]));
    })],
  )),
  rules: text => attempt(() => describeDatabase(parseRulesDatabase(text), r => [r.id, fields(TAGS.rules, r, ["id"])])),
  race: text => attempt(() => describeRace(parseRaceDefinition(text))),
  quickRace: text => attempt(() => describeRace(parseQuickRace(text))),
  competitions: text => attempt(() => describeDatabase(parseCompetitions(text), c => [
    c.id, fields(TAGS.competition, c, ["id", "cars", "rounds"]), [...c.cars],
    c.rounds.map(round => {
      known(round, ["trackId", "laps", "gameplayId"]);
      return [round.trackId, enc(round.laps), round.gameplayId];
    }),
  ])),
  world: text => attempt(() => {
    const w = parseWorldRatings(text);
    known(w, ["ratingScores", "difficultyPoints"]);
    return [
      [...w.ratingScores].map(([name, score]) => [name, enc(score)]),
      [...w.difficultyPoints].map(([level, points]) => [level, enc(points)]),
    ];
  }),
  rewards: text => attempt(() => describeDatabase(parseRewardObjectives(text), o => {
    known(o, ["id", "goals"]);
    return [
      o.id,
      o.goals.map(g => [
        g.type, g.values.map(value => (typeof value === "number" ? [enc(value)] : value)),
        fields(TAGS.goal, g, ["type", "values", "rewardGroups"]),
        g.rewardGroups.map(group => group.map(reward => {
          known(reward, ["type", "target"]);
          return [reward.type, reward.target];
        })),
      ]),
    ];
  })),
  unlocks: text => attempt(() => parseCollectionUnlocks(text).map(u => {
    known(u, ["collectionTotal", "driverRating", "choice", "challenges"]);
    return [enc(u.collectionTotal), enc(u.driverRating), u.choice, [...u.challenges]];
  })),
};

const multiplierFiles = vfs.list("data/ascii/diffmult/");
const rulesFile = "data/ascii/gameplay/rules.dat";
const raceFiles = vfs.list("data/ascii/gameplay/").filter(file => file !== rulesFile);
const rewardFiles = vfs.list("data/ascii/reward/");
const unlockFiles = vfs.list("data/ascii/unlock/");
const corpus: [kind: string, path: string][] = [
  ["gameData", "data/ascii/gamedata.dat"],
  ...["seconds", "skills", "timeAttack"].flatMap(kind => multiplierFiles.map(file => [kind, file] as [string, string])),
  ["rules", rulesFile],
  ...["race", "quickRace"].flatMap(kind => raceFiles.map(file => [kind, file] as [string, string])),
  ["competitions", "data/ascii/comp.dat"],
  ["world", "data/ascii/world.dat"],
  ...rewardFiles.map(file => ["rewards", file] as [string, string]),
  ...unlockFiles.map(file => ["unlocks", file] as [string, string]),
];
const texts = new Map<string, string>();
for (const [kind, file] of corpus) {
  if (!texts.has(file)) texts.set(file, await vfs.readText(file));
  await write({ kind, path: file, parsed: KINDS[kind]!(texts.get(file)!) });
}

// The differential fuzz.

/** mulberry32, so the cases are the same on every run. */
function random(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const next = random(0x7a_2027);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const FUZZ_TAGS = [
  ...Object.values(TAGS).flat(), "DIFFICULTY_LEVEL", "TYPE", "PARTICIPANT", "NAME", "CAR", "TRACK", "GAMEPLAY_TYPE",
  "DRIVER_RATING_SCORES", "DRIVER_RATING", "DRIVER_RATING_DIFFICULTY_LEVEL_POINTS", "OBJECTIVE", "GOAL", "VALUE",
  "REWARD", "REWARD_END", "COLLECTION_TOTAL", "CHOICE", "CHALLENGE_TYPE", "END_OF_RECORD", "END", "BOGUS",
];
const NUMBERS = [
  "0", "-0", "+0", "1", "-1", "2", "3", "4", "5", "12", "99", "1.5", ".5", "5.", "1e3", "1E-3", "1e400", "-1e400",
  "0.1", "1.5.5", "12abc", "0x10", "9007199254740991", "9007199254740993", "-9007199254740993", "256", "-3", "NaN",
  "Infinity", "1e", "+", ".", "00012", "1,5", "1.0f",
];
const SPACES = [" ", "﻿", " ", " ", "　", "\u000b", "\u000c", "\t", "\u0085", "​", "\r", "\n", " ", " "];
const INSERTS = ['"', '"x"', '""', '"a b"', '"open', "//", " // c", "//x", ",", " , ", "é", "日本", "f"];
const LINES = [
  ":END", ":TYPE FUZZ", ":TYPE RACING", ":DIFFICULTY_LEVEL EASY", ":DIFFICULTY_LEVEL MEDIUM", ":DIFFICULTY_LEVEL HARD",
  ":DIFFICULTY_LEVEL NOPE", ":DIFFICULTY_LEVEL EASY 1", ":DIFFICULTY_LEVEL", "1 2 3", "1.0 2.0", "0.5", "1 2", "x y z",
  "// comment", "", "\t", '"unterminated', ":PARTICIPANT", ":CAR COBRA", ":CONTROL AI_ACTIVE",
  ":PLAYER_INDEX PLAYER_ONE", ":TEAM 1", ":TEAM -0", ":NUMBER_OF_LAPS 3", ":TRACK JAPBF", ":GAMEPLAY RACING",
  ":GAMEPLAY_TYPE RACING", ":NAME FUZZ", ":NAME COMPETITION1", ":DRIVER_RATING ROOKIE 0", ":DRIVER_RATING PRO",
  ":DRIVER_RATING_SCORES", ":DRIVER_RATING_DIFFICULTY_LEVEL_POINTS", ":OBJECTIVE FUZZ", ":GOAL", ":TYPE CHALLENGE",
  ":VALUE 1", ":VALUE -0", ":VALUE ESCORT", ":VALUE 99999999999999999", ":VALUE a b", ":REWARD", ":REWARD_END",
  ":TYPE CAR MACH1_SIXTY", "TYPE CHALLENGE MACH1_SIXTY", "\t\tTYPE CHALLENGE MACH1_SIXTY", "TYPE\tCHALLENGE\t MACH1_SIXTY",
  "TYPE CHALLENGE MACH1_SIXTYX", "TYPE CHALLENGE MACH1_SIXTY_2", "TYPE CHALLENGE MACH1_SIXTY.2", "XTYPE CHALLENGE MACH1_SIXTY",
  "TYPE  CHALLENGE MACH1_SIXTY // c", "type CHALLENGE MACH1_SIXTY", "TYPE CHALLENGEMACH1_SIXTY", " TYPE CHALLENGE MACH1_SIXTY",
  "   TYPE CHALLENGE MACH1_SIXTY", "a TYPE CHALLENGE MACH1_SIXTY", "TYPE CHALLENGE ESCORT", ":COLLECTION_TOTAL 3",
  ":CHOICE", ":CHALLENGE_TYPE COBRA", ":END_OF_RECORD", ":ICON_FILENAME X", ":MIN_CARS 1", ":MULTIPLAYER 2",
  ":UNLOCKED 1", ":CAR_TYPE RANCH_1975", ":CATCHUP_PACK_SHIFT 0.5", ":MULTIPLAYER_CATCHUP_MIN_RANGE 40.0",
];

function numberToken(): string {
  if (chance(0.6)) return choose(NUMBERS);
  return `${choose(["", "-", "+"])}${pick(0, 20000)}${chance(0.6) ? `.${pick(0, 99999999)}` : ""}${chance(0.1) ? `e${pick(-50, 50)}` : ""}`;
}

/** An insertion point, at either end of the line a good part of the time. */
function position(text: string): number {
  const roll = next();
  if (roll < 0.25) return 0;
  if (roll < 0.45) return text.length;
  return pick(0, text.length);
}

const insert = (text: string, value: string, at = position(text)): string => text.slice(0, at) + value + text.slice(at);

interface Base {
  kind: string;
  path: string;
  lines: string[];
  /** The line indices of the record openers, after the first. */
  openers: number[];
  /** What a file cut at an opener ends with, if anything. */
  terminator: string | null;
  names: string[];
}

/** Each kind's fuzzed files, record opener and terminator. */
const FUZZ_FILES: [kind: string, paths: readonly string[], opener: string | null, terminator: string | null][] = [
  ["gameData", ["data/ascii/gamedata.dat"], "DIFFICULTY_LEVEL", ":END"],
  ["seconds", multiplierFiles, null, null],
  ["skills", multiplierFiles, null, null],
  ["timeAttack", multiplierFiles, null, null],
  ["rules", [rulesFile], "TYPE", ":END"],
  ["race", raceFiles, "PARTICIPANT", ":END"],
  ["quickRace", raceFiles, "PARTICIPANT", ":END"],
  ["competitions", ["data/ascii/comp.dat"], "NAME", ":END"],
  ["world", ["data/ascii/world.dat"], "DRIVER_RATING", ":END"],
  ["rewards", rewardFiles, "OBJECTIVE", ":END"],
  ["unlocks", unlockFiles, "COLLECTION_TOTAL", ":END"],
];
const bases = FUZZ_FILES.map(([kind, paths, opener, terminator]) => paths.map((file): Base => {
  const text = texts.get(file)!;
  const { directives } = readDatabaseText(text);
  const starts = opener ? directives.filter(d => d.tag === opener) : [];
  return {
    kind, path: file, lines: text.split("\n"), openers: starts.slice(1).map(d => d.line - 1), terminator,
    names: starts.map(d => d.tokens[0] ?? "").filter(Boolean),
  };
}));
for (const [index, files] of bases.entries()) if (files.length === 0) throw new Error(`no ${FUZZ_FILES[index]![0]} file to fuzz`);

type Entry = number | string;

const isDirective = (text: string): boolean => /^\s*(?::[A-Za-z_]|[A-Za-z_]\w*:)/.test(text);

function mutate(entries: Entry[], base: Base): void {
  const lineText = (entry: Entry): string => (typeof entry === "number" ? base.lines[entry]! : entry);
  if (entries.length === 0) {
    entries.push(choose(LINES));
    return;
  }
  // Half the time a directive line, so comments and blank lines do not swallow every edit.
  const directives = entries.flatMap((entry, index) => (isDirective(lineText(entry)) ? [index] : []));
  const at = directives.length > 0 && chance(0.5) ? choose(directives) : pick(0, entries.length - 1);
  const text = lineText(entries[at]!);
  const edit = (value: string) => { entries[at] = value; };
  switch (pick(0, 14)) {
    case 0:
      entries.splice(at, 1);
      break;
    case 1:
      entries.splice(at, 0, entries[at]!);
      break;
    case 2: {
      const other = Math.min(entries.length - 1, Math.max(0, at + pick(-8, 8)));
      [entries[at], entries[other]] = [entries[other]!, entries[at]!];
      break;
    }
    case 3: {
      const tag = choose(FUZZ_TAGS);
      const form = choose([`:${tag}`, `:${tag}`, tag, `${tag}:`]);
      edit(/^\s*:?[A-Za-z_]\w*:?/.test(text) ? text.replace(/^(\s*):?[A-Za-z_]\w*:?/, `$1${form}`) : `${form} ${text}`);
      break;
    }
    case 4: {
      const numbers = [...text.matchAll(/[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/gi)];
      if (numbers.length === 0) {
        edit(`${text} ${numberToken()}`);
      } else {
        const match = choose(numbers);
        edit(text.slice(0, match.index) + numberToken() + text.slice(match.index! + match[0].length));
      }
      break;
    }
    case 5:
    case 6:
      edit(insert(text, choose(INSERTS)));
      break;
    case 7:
    case 8:
      edit(insert(text, choose(SPACES)));
      break;
    case 9:
      entries[0] = `﻿${lineText(entries[0]!)}`;
      break;
    case 10:
      entries.length = at;
      if (chance(0.5)) entries.push(text.slice(0, pick(0, text.length)));
      break;
    case 11:
      edit(chance(0.6) ? `${text} ${choose(["1", "x", "0", "-1", '"q"', "a b", "1.0f", "EASY"])}` : text.replace(/\s*\S+\s*$/, ""));
      break;
    case 12:
      edit(chance(0.5) ? text.toLowerCase() : text.replace(/^(\s*):/, "$1"));
      break;
    case 13: {
      const name = choose([
        ...base.names.slice(0, 20), "NOPE", "EASY", "MEDIUM", "HARD", "easy", "a.b-c", "bad name", "", "ünï", '"İ"', "12",
      ]);
      edit(text.replace(/\S+\s*$/, name));
      break;
    }
    default:
      entries.splice(at, 0, choose(LINES));
  }
}

/** Runs of consecutive base lines as [start, end], other lines as strings. */
function segments(entries: readonly Entry[]): unknown[] {
  const result: unknown[] = [];
  for (const entry of entries) {
    const last = result.at(-1);
    if (typeof entry === "number" && Array.isArray(last) && last[1] === entry) (last as number[])[1] = entry + 1;
    else result.push(typeof entry === "number" ? [entry, entry + 1] : entry);
  }
  return result;
}

const FUZZ_CASES = 3300;
for (let index = 0; index < FUZZ_CASES; index++) {
  const base = choose(bases[index % bases.length]!);
  let entries: Entry[] = base.lines.map((_, line) => line);
  if (base.openers.length > 0 && chance(0.5)) {
    entries = entries.slice(0, choose(base.openers));
    if (base.terminator) entries.push(base.terminator);
  }
  const mutations = choose([0, 1, 1, 1, 2, 2, 3]);
  for (let m = 0; m < mutations; m++) mutate(entries, base);
  const text = entries.map(entry => (typeof entry === "number" ? base.lines[entry]! : entry)).join("\n");
  await write({ fuzz: index, kind: base.kind, path: base.path, segments: segments(entries), digest: digest(KINDS[base.kind]!(text)) });
}
