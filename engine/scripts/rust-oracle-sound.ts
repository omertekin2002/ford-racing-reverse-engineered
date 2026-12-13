// Writes what the TypeScript engine's sound and track-extras database parsers (engine/src/formats/databases.ts) return
// for ENGSND.DAT, VOLUMES.DAT, SOUND/SND_TRKS.DAT, every STATIC.DAT, ANIMATED.DAT (and ANIM.DAT) and REVERB.DAT,
// SPEECH.DAT, TRK_PART.TPE, every BONUS/, CONES/, TIME/, TUNING/ and VIBRATE/ file and generated variants of them, one
// JSON line at a time, for the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare
// against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-sound.ts [game-dir] > oracle-sound.jsonl
//
// As in rust-oracle-race.ts, everything is written as nested arrays, never objects; JavaScript numbers are written as
// the hex bits of their little-endian IEEE 754 encoding, so -0 is compared exactly; absent optional values are null. A
// parse that succeeds is written as [result] and one that throws as [message]. The results:
//   engineSound   [entries], each [key, [id, bank, pitchModifier, [[type, startRpm, rpmToHz, maxVolume, editPoints]],
//                 [[type, values]]]]
//   volumes       [entries], each [key, [id, [[type, level]]]], levels in Map order
//   soundTracks   [tracks]
//   static        [[sampleId, sampleIndex, position, parameters, flag, value, extra]]
//   animated      [[animationType, sampleId, parameters]]
//   reverb        [values]
//   speech        [entries], each [key, [id, [samples]]]
//   particles     [fields]
//   bonuses       [fields]
//   cones         [["cone", interpolant, position] or ["trigger", type, position]]
//   groupValues   [entries], each [key, [id, [[group, values]]]], groups in Map order
//   draftingValues the same, parsed as loadDraftingTables parses DRTIME.DAT and DRMOD.DAT (identicalDuplicateTracks)
//   vibration     [entries], each [key, [id, [[index, parameters]]]]
// where fields lists the schema's tags in schema order (TAGS below), each value or null.
//
// The lines:
// - {kind, path, parsed} for each corpus file and the parser it is read with: ENGSND.DAT (engineSound), VOLUMES.DAT
//   (volumes), SOUND/SND_TRKS.DAT (soundTracks), every SOUND/**/STATIC.DAT (static), ANIMATED.DAT and ANIM.DAT
//   (animated) and REVERB.DAT (reverb), SPEECH.DAT (speech), TRK_PART.TPE (particles), every BONUS/ file (bonuses),
//   CONES/ file (cones), TIME/ and TUNING/ file (groupValues), VIBRATE/ file (vibration), and the DRAFTING tables
//   again (draftingValues).
// - {fuzz, kind, path, segments, digest} for each generated case (a fixed seed): the file's text split on "\n", with
//   lines dropped, duplicated, swapped, retagged, renumbered, cut or edited, then joined with "\n". segments rebuilds
//   it: [start, end] is the file's lines start..end, a string is a line of its own. digest is the first 16 hex digits
//   of the SHA-256 of the JSON of what the parser returns (or [message]). After those, DRAFTING_FUZZ_CASES
//   draftingValues cases repeat one of the file's track blocks before its end, as it is, with its rows swapped or its
//   name's case changed (accepted), or with a row edited or dropped (rejected), and some get the usual mutations too.
//
// The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  parseAnimatedSounds,
  parseEngineSoundDatabase,
  parseReverbSounds,
  parseSoundTracks,
  parseSpeechDatabase,
  parseStaticSounds,
  parseTrackBonuses,
  parseTrackCones,
  parseTrackGroupValues,
  parseTrackParticles,
  parseVibrationPatterns,
  parseVolumeDatabase,
  readDatabaseText,
  DRAFTING_TABLE_FILES,
  type Database,
  type TrackGroupValues,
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
  particle: ["EFFECT_NAME", "MAYA_NAME", "VELOCITY_MAGNITUDE"],
  bonus: ["TYPE", "INTERPOLANT", "OFFSET"],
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

function describeGroupValues(t: TrackGroupValues): unknown[] {
  known(t, ["id", "carGroups"]);
  return [t.id, [...t.carGroups].map(([group, values]) => [group, enc(values)])];
}

/** Each kind's parser and description. */
const KINDS: Record<string, (text: string) => unknown> = {
  engineSound: text => attempt(() => describeDatabase(parseEngineSoundDatabase(text), r => {
    known(r, ["id", "bank", "pitchModifier", "samples", "crossfades"]);
    return [
      r.id, r.bank, enc(r.pitchModifier),
      r.samples.map(s => {
        known(s, ["type", "startRpm", "rpmToHz", "maxVolume", "editPoints"]);
        return [s.type, enc(s.startRpm), enc(s.rpmToHz), enc(s.maxVolume), enc(s.editPoints)];
      }),
      r.crossfades.map(c => {
        known(c, ["type", "values"]);
        return [c.type, enc(c.values)];
      }),
    ];
  })),
  volumes: text => attempt(() => describeDatabase(parseVolumeDatabase(text), m => {
    known(m, ["id", "levels"]);
    return [m.id, [...m.levels].map(([type, level]) => [type, enc(level)])];
  })),
  soundTracks: text => attempt(() => [...parseSoundTracks(text)]),
  static: text => attempt(() => parseStaticSounds(text).map(s => {
    known(s, ["sampleId", "sampleIndex", "position", "parameters", "flag", "value", "extra"]);
    return [s.sampleId, enc(s.sampleIndex), enc(s.position), enc(s.parameters), enc(s.flag), enc(s.value), enc(s.extra)];
  })),
  animated: text => attempt(() => parseAnimatedSounds(text).map(s => {
    known(s, ["animationType", "sampleId", "parameters"]);
    return [s.animationType, s.sampleId, enc(s.parameters)];
  })),
  reverb: text => attempt(() => parseReverbSounds(text).map(values => enc(values))),
  speech: text => attempt(() => describeDatabase(parseSpeechDatabase(text), g => {
    known(g, ["id", "samples"]);
    return [g.id, [...g.samples]];
  })),
  particles: text => attempt(() => parseTrackParticles(text).map(p => fields(TAGS.particle, p))),
  bonuses: text => attempt(() => parseTrackBonuses(text).map(b => fields(TAGS.bonus, b))),
  cones: text => attempt(() => parseTrackCones(text).map(c => {
    if (c.kind === "cone") {
      known(c, ["kind", "interpolant", "position"]);
      return ["cone", enc(c.interpolant), enc(c.position)];
    }
    known(c, ["kind", "type", "position"]);
    return ["trigger", c.type, enc(c.position)];
  })),
  groupValues: text => attempt(() => describeDatabase(parseTrackGroupValues(text), describeGroupValues)),
  draftingValues: text => attempt(() =>
    describeDatabase(parseTrackGroupValues(text, { identicalDuplicateTracks: true }), describeGroupValues)),
  vibration: text => attempt(() => describeDatabase(parseVibrationPatterns(text), p => {
    known(p, ["id", "steps"]);
    return [
      p.id,
      p.steps.map(step => {
        known(step, ["index", "parameters"]);
        return [enc(step.index), enc(step.parameters)];
      }),
    ];
  })),
};

const ascii = vfs.list("data/ascii/");
const soundFiles = (name: string) => ascii.filter(file => file.startsWith("data/ascii/sound/") && file.endsWith(`/${name}`)).sort();
const staticFiles = soundFiles("static.dat");
const animatedFiles = [...soundFiles("animated.dat"), ...soundFiles("anim.dat")].sort();
const reverbFiles = soundFiles("reverb.dat");
const bonusFiles = vfs.list("data/ascii/bonus/");
const coneFiles = vfs.list("data/ascii/cones/");
const groupFiles = [...vfs.list("data/ascii/time/"), ...vfs.list("data/ascii/tuning/")];
const vibrationFiles = vfs.list("data/ascii/vibrate/");
const draftingNames = Object.values(DRAFTING_TABLE_FILES).map(file => `data/ascii/tuning/${file.toLowerCase()}`);
const draftingFiles = groupFiles.filter(file => draftingNames.includes(file));
const corpus: [kind: string, path: string][] = [
  ["engineSound", "data/ascii/engsnd.dat"],
  ["volumes", "data/ascii/volumes.dat"],
  ["soundTracks", "data/ascii/sound/snd_trks.dat"],
  ...staticFiles.map(file => ["static", file] as [string, string]),
  ...animatedFiles.map(file => ["animated", file] as [string, string]),
  ...reverbFiles.map(file => ["reverb", file] as [string, string]),
  ["speech", "data/ascii/speech.dat"],
  ["particles", "data/ascii/trk_part.tpe"],
  ...bonusFiles.map(file => ["bonuses", file] as [string, string]),
  ...coneFiles.map(file => ["cones", file] as [string, string]),
  ...groupFiles.map(file => ["groupValues", file] as [string, string]),
  ...vibrationFiles.map(file => ["vibration", file] as [string, string]),
  ...draftingFiles.map(file => ["draftingValues", file] as [string, string]),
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

const next = random(0x50_2027);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const FUZZ_TAGS = [
  ...Object.values(TAGS).flat(), "NAME", "BANK", "ENGINE_PITCH_MODIFIER", "SOUND_INFO", "CROSSFADE_INFO", "START_RPM",
  "RPM_TO_HZ", "SOUND_SAMPLE_MAX_VOLUME", "SOUND_SAMPLE_EDIT_POINTS", "SOUND_EFFECT", "SOUND_SAMPLE", "BEGIN_EFFECT",
  "END_EFFECT", "BONUS", "END_SUB_SCRIPT", "CONE", "TRIGGER", "POSITION", "TRACK", "CAR_GROUP_TYPE", "BEGIN_VIBRATION",
  "STEP", "END_VIBRATION", "END", "BOGUS",
];
const NUMBERS = [
  "0", "-0", "+0", "1", "-1", "2", "3", "4", "5", "11", "12", "46", "99", "1.5", ".5", "5.", "1e3", "1E-3", "1e400",
  "-1e400", "0.1", "1.5.5", "12abc", "0x10", "9007199254740991", "9007199254740993", "-9007199254740993", "256", "-3",
  "NaN", "Infinity", "1e", "+", ".", "00012", "1,5", "1.0f", "2F", "1ff", "f", "-0f", ".5f", "1e3f", "0.0f",
];
const SPACES = [" ", "﻿", " ", " ", "　", "\u000b", "\u000c", "\t", "\u0085", "​", "\r", "\n", " ", " "];
const INSERTS = ['"', '"x"', '""', '"a b"', '"open', "//", " // c", "//x", ",", " , ", "é", "日本", "f", "F"];
const LINES = [
  ":END", ":END 1", ":NAME FUZZ", ":NAME FOCUS_WRC", ":BANK AI_4T", ":ENGINE_PITCH_MODIFIER 1.0", ":SOUND_INFO",
  ":CROSSFADE_INFO", ":CROSSFADE_INFO 1", ":TYPE ENGINE_SAMPLE_TYPE_HIGH_LOADED", ":TYPE HIGH_LOAD_IN", ":TYPE",
  ":TYPE A B", ":START_RPM 5603.00", ":RPM_TO_HZ 1.00", ":SOUND_SAMPLE_MAX_VOLUME 0.7", ":SOUND_SAMPLE_EDIT_POINTS",
  ":SOUND_SAMPLE_EDIT_POINTS 0.5 0.8 1 1", "0.5", "0.5 0.8", "1 2 3 4", "1 2 3", "x y", "VOLUME_TYPE_ENGINE 0.5",
  "VOLUME_TYPE_ENGINE", "VOLUME_TYPE_ENGINE 0.5 1", ":TYPE VOLUME_BALANCE_MODE_TYPE_ATTRACT", "46", "-1", "ALASAF",
  "ALASAF 1", "// comment", "", "\t", '"unterminated',
  ':SOUND_EFFECT "ENV_SND_RIVER" 1, -167.3, 78.4, -185.9, 0.42, 0.89, 60.0, 160.0, 1 1',
  ':SOUND_EFFECT "ENV_SND_RIVER" 1, -167.3, 78.4, -185.9, 0.42, 0.89, 60.0, 160.0, 1 1 2',
  ':SOUND_EFFECT "ENV_SND_RIVER" 1, -167.3, 78.4, -185.9, 0.42, 0.89, 60.0, 160.0, 1',
  ":SOUND_EFFECT ENV_SND_RIVER 1, -167.3, 78.4, -185.9, 0.42, 0.89, 60.0, 160.0, 1 1",
  ':SOUND_EFFECT TRACK_ANIMATING_OBJECT_TYPE_TRAIN, "ENV_SND_TRAIN", 1.0, 40.0, 200.0',
  ':SOUND_EFFECT "TRAIN", "ENV_SND_TRAIN", 1.0, 40.0, 200.0', ":SOUND_EFFECT 197.0, 0.0, -44.3, 20.0",
  ":SOUND_EFFECT 197.0, 0.0, -44.3", ":SOUND_EFFECT", ":TYPE CHEAT", ":SOUND_SAMPLE SPEECH_DATA_CHEAT01",
  ":SOUND_SAMPLE", "BEGIN:EFFECT", "END:EFFECT", "BEGIN:EFFECT // c", 'EFFECT_NAME:"FIRE"', 'MAYA_NAME:"FIRE"',
  "EFFECT_NAME:FIRE", "VELOCITY_MAGNITUDE:5", ":BONUS", ":TYPE ENTITY_SUB_TYPE_BONUS_SECONDS_OUT_1",
  ":INTERPOLANT 0.785881", ":OFFSET 0.0", ":END_SUB_SCRIPT", ":CONE", ":TRIGGER", ":TYPE CONE", ":INTERPOLANT 0.0",
  ":POSITION 0.0, 0.0, 0.0", ":POSITION 0.0f, 0.0f, 0.0f", ":POSITION 1F 2f 3", ":POSITION 1 2", ":TRACK ALASAF",
  ":TRACK alasaf", ":TRACK ENGAR", ":CAR_GROUP_TYPE CLASSIC 85.0f, 0.0f, 0.0f", ":CAR_GROUP_TYPE CLASSIC 0.1 0.55 0.85",
  ":CAR_GROUP_TYPE classic 1f 2f 3f", ":CAR_GROUP_TYPE MODERN 1ff 2 3", ":BEGIN_VIBRATION SKID",
  ":BEGIN_VIBRATION skid", ":STEP 1 0.00 0.10 0.05", ":STEP 1.5 0 0 0", ":STEP 1 0 0", ":END_VIBRATION",
];

function numberToken(): string {
  if (chance(0.6)) return choose(NUMBERS);
  return `${choose(["", "-", "+"])}${pick(0, 20000)}${chance(0.6) ? `.${pick(0, 99999999)}` : ""}${chance(0.1) ? `e${pick(-50, 50)}` : ""}${chance(0.15) ? choose(["f", "F"]) : ""}`;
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
  ["engineSound", ["data/ascii/engsnd.dat"], "NAME", ":END"],
  ["volumes", ["data/ascii/volumes.dat"], "TYPE", ":END"],
  ["soundTracks", ["data/ascii/sound/snd_trks.dat"], null, null],
  ["static", staticFiles, "SOUND_EFFECT", null],
  ["animated", animatedFiles, "SOUND_EFFECT", null],
  ["reverb", reverbFiles, "SOUND_EFFECT", null],
  ["speech", ["data/ascii/speech.dat"], "TYPE", ":END"],
  ["particles", ["data/ascii/trk_part.tpe"], "BEGIN_EFFECT", null],
  ["bonuses", bonusFiles, "BONUS", ":END_SUB_SCRIPT"],
  ["cones", coneFiles, null, null],
  ["groupValues", groupFiles, "TRACK", ":END"],
  ["vibration", vibrationFiles, "BEGIN_VIBRATION", ":END"],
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
      const numbers = [...text.matchAll(/[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?f?/gi)];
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
      edit(chance(0.6) ? `${text} ${choose(["1", "x", "0", "-1", '"q"', "a b", "1.0f", "2F"])}` : text.replace(/\s*\S+\s*$/, ""));
      break;
    case 12:
      edit(chance(0.5) ? text.toLowerCase() : text.replace(/^(\s*):/, "$1"));
      break;
    case 13: {
      const name = choose([...base.names.slice(0, 20), "NOPE", "a.b-c", "bad name", "", "ünï", '"İ"', "12", "fuzz"]);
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

const FUZZ_CASES = 3600;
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

// DRAFTING's lenient parse, after the cases above (which it leaves as they were): a track block repeated just before
// the file's end, as it is, with two rows swapped or its name's case changed (all accepted), or with a row's number
// edited or a row dropped (rejected), then sometimes the usual mutations.
const DRAFTING_FUZZ_CASES = 400;
if (draftingFiles.length === 0) throw new Error("no DRAFTING table to fuzz");
const draftingBases = draftingFiles.map((file): Base & { starts: number[]; end: number } => {
  const text = texts.get(file)!;
  const { directives } = readDatabaseText(text);
  const tracks = directives.filter(d => d.tag === "TRACK");
  const end = directives.find(d => d.tag === "END");
  return {
    kind: "draftingValues", path: file, lines: text.split("\n"), openers: tracks.slice(1).map(d => d.line - 1),
    terminator: ":END", names: tracks.map(d => d.tokens[0] ?? "").filter(Boolean), starts: tracks.map(d => d.line - 1),
    end: end ? end.line - 1 : text.split("\n").length,
  };
});
const isRow = (text: string) => /CAR_GROUP_TYPE/i.test(text);
for (let index = 0; index < DRAFTING_FUZZ_CASES; index++) {
  const base = choose(draftingBases);
  const entries: Entry[] = base.lines.map((_, line) => line);
  if (base.starts.length > 0 && chance(0.85)) {
    const k = pick(0, base.starts.length - 1);
    const copy: Entry[] = [];
    for (let line = base.starts[k]!; line < (base.starts[k + 1] ?? base.end); line++) copy.push(line);
    const rows = copy.flatMap((entry, at) => (isRow(base.lines[entry as number]!) ? [at] : []));
    const variant = pick(0, 4);
    if (variant === 1 && rows.length >= 2) {
      const [a, b] = [choose(rows), choose(rows)];
      [copy[a], copy[b]] = [copy[b]!, copy[a]!];
    } else if (variant === 2) {
      copy[0] = base.lines[copy[0] as number]!.replace(/\S+\s*$/, name => (chance(0.5) ? name.toLowerCase() : name.toUpperCase()));
    } else if (variant === 3 && rows.length > 0) {
      const at = choose(rows);
      const text = base.lines[copy[at] as number]!;
      const numbers = [...text.matchAll(/[+-]?(?:\d+\.?\d*|\.\d+)f?/gi)];
      const match = numbers.length > 0 ? choose(numbers) : undefined;
      if (match) copy[at] = text.slice(0, match.index) + numberToken() + text.slice(match.index! + match[0].length);
    } else if (variant === 4 && rows.length > 0) {
      copy.splice(choose(rows), 1);
    }
    entries.splice(base.end, 0, ...copy);
  }
  const mutations = choose([0, 0, 0, 1, 2]);
  for (let m = 0; m < mutations; m++) mutate(entries, base);
  const text = entries.map(entry => (typeof entry === "number" ? base.lines[entry]! : entry)).join("\n");
  await write({
    fuzz: FUZZ_CASES + index, kind: base.kind, path: base.path, segments: segments(entries), digest: digest(KINDS[base.kind]!(text)),
  });
}
