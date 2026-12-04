// Writes what the TypeScript engine's track and camera database parsers (engine/src/formats/databases.ts) return for
// every racing line, TRACKS.DAT, every main gate file, every track config, SURFACE.DAT, the camera files and generated
// variants of them, one JSON line at a time, for the Rust fr3-formats corpus test
// (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-tracks.ts [game-dir] > oracle-tracks.jsonl
//
// As in rust-oracle-db.ts, everything is written as nested arrays, never objects; JavaScript numbers are written as the
// hex bits of their little-endian IEEE 754 encoding, so -0 is compared exactly; absent optional values are null. A
// parse that succeeds is written as [result] and one that throws as [message]. The results:
//   racingLine [version, creationDate, timestamp, sceneName, tolerance, reverse, length, edgeModifier,
//               [[position, lateral, forward, width, offset, curvatureRadius]], pitLane, garageLine,
//               flyingLapStartInterpolant, metadata fields], a path being [length, points] or null
//   tracks     [entries], each [key, [id, fields, [easy, medium, hard]]]
//   gates      [gate fields]
//   config     [[density, colour], CAR_HEADLIGHT_STRENGTH, TRACK_WETNESS, SUN_FLARE_SIZE, HEAT_HAZE_STRENGTH,
//               SNOW_DENSITY]
//   surface    [entries], each [key, [id, fields]]
//   cameras    [[subtype, group, label, level, fields, [offset, typeSpecific, shake], [[subjectId, scale]]]], where
//               typeSpecific is ["parameters", values] or ["subjectBinding", binding, values] and shake
//               [enabled, values]
//   viewports  [[type, [[aspectRatio, single, [splitA, splitB]], ...]]]
//   override   [subtype, fov, sourceToken]
// where fields lists the schema's tags in schema order (TAGS below), each value or null.
//
// The lines:
// - {kind, path, parsed} for each corpus file and the parser it is read with: every DATA/ASCII/TRACKS/ file and
//   DATA/ASCII/AI_DFLT.DAT (racingLine), TRACKS.DAT, every DATA/ASCII/GATE/MAIN/ file, every
//   3DDATA/TRACKS/CONFIGS/*.cfg, SURFACE.DAT, and each DATA/ASCII/CAMERAS/ file with all three camera parsers.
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
  parseCameraDatabase,
  parseCameraOverride,
  parseCameraViewports,
  parseRacingLine,
  parseSurfaceDatabase,
  parseTrackConfig,
  parseTrackDatabase,
  parseTrackGates,
  readDatabaseText,
  type CameraDefinition,
  type Database,
  type RacingLine,
  type TrackConfig,
  type TrackPath,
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
  racing: [
    "TRACK_TOOL_FLYING_LAP_START_INTERPOLANT", "TRACK_TOOL_AI_PIT_START_INTERPOLANT", "TRACK_TOOL_AI_PIT_END_INTERPOLANT",
    "TRACK_TOOL_AI_QUERY_INTERPOLANT", "TRACK_TOOL_PLAYER_PIT_END_INTERPOLANT", "TRACK_TOOL_SPEED_LIMIT_ZONE_INTERPOLANT",
    "TRACK_TOOL_GARAGE_START_INTERPOLANT", "TRACK_TOOL_GARAGE_END_INTERPOLANT", "TRACK_TOOL_GARAGE_STOP_INTERPOLANT",
    "TRACK_TOOL_PIT_SPEED_LIMIT", "TRACK_TOOL_GARAGE_WIDTH", "TRACK_TOOL_PIT_SPHERE_POSITION", "TRACK_TOOL_PIT_SPHERE_RADIUS",
  ],
  track: [
    "TRACK_GROUP_TYPE", "ICON_FILENAME", "INGAME_TEXT_ENUM", "TRACK_TERRAIN_TYPE", "UNLOCKED", "REVERSE",
    "CAR_HEADLIGHTS_REQUIRED_FLAG", "DEFAULT_TRACK_SURFACE",
  ],
  gate: ["TYPE", "INTERPOLANT", "OFFSET", "RADIUS"],
  config: ["FOG", "CAR_HEADLIGHT_STRENGTH", "TRACK_WETNESS", "SUN_FLARE_SIZE", "HEAT_HAZE_STRENGTH", "SNOW_DENSITY"],
  surface: [
    "EFFECT_TYPE", "RUMBLE", "FRICTION", "DRAG", "SURFACE_AI_GRIP_MODIFIER", "SURFACE_SINK_FACTOR", "BUMP_AMPLITUDE",
    "BUMP_FREQUENCY", "SURFACE_SCALE_BUMPS", "VALID_RACING_SURFACE",
  ],
  camera: [
    "CAMERA_SYSTEM_CAMERA_FOV", "CAMERA_SYSTEM_CAMERA_TIME", "CAMERA_SYSTEM_CAMERA_OFFSET",
    "CAMERA_SYSTEM_CAMERA_VIEWPORT_OFFSETS", "CAMERA_SYSTEM_CAMERA_SUBJECT_VISIBLE",
    "CAMERA_SYSTEM_CAMERA_INITIALISE_BASE_ATTRIBS_ON_SUBJECT_CHANGE",
    "CAMERA_SYSTEM_CAMERA_INITIALISE_SPECIFIC_ATTRIBS_ON_SUBJECT_CHANGE", "CAMERA_SYSTEM_CAMERA_SECONDARY",
    "CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC",
  ],
  mounting: ["CAMERA_SYSTEM_MOUNTING_OFFSET", "CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC", "CAMERA_SYSTEM_MOUNTING_SHAKE"],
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

const describePath = (p: TrackPath | undefined): unknown => (p ? (known(p, ["length", "points"]), [enc(p.length), enc(p.points)]) : null);

function describeRacingLine(r: RacingLine): unknown {
  known(r, [
    "version", "creationDate", "timestamp", "sceneName", "tolerance", "reverse", "length", "edgeModifier", "points",
    "pitLane", "garageLine", "flyingLapStartInterpolant", "metadata",
  ]);
  return [
    enc(r.version), r.creationDate, enc(r.timestamp), r.sceneName, enc(r.tolerance), r.reverse, enc(r.length),
    enc(r.edgeModifier),
    r.points.map(p => [enc(p.position), enc(p.lateral), enc(p.forward), enc(p.width), enc(p.offset), enc(p.curvatureRadius)]),
    describePath(r.pitLane), describePath(r.garageLine), enc(r.flyingLapStartInterpolant), fields(TAGS.racing, r.metadata),
  ];
}

function describeConfig(c: TrackConfig): unknown {
  known(c, TAGS.config);
  return [
    [enc(c.FOG.density), enc(c.FOG.colour)], enc(c.CAR_HEADLIGHT_STRENGTH), enc(c.TRACK_WETNESS), enc(c.SUN_FLARE_SIZE),
    enc(c.HEAT_HAZE_STRENGTH), enc(c.SNOW_DENSITY),
  ];
}

function describeCamera(c: CameraDefinition): unknown {
  known(c, ["subtype", "group", "label", "level", "fields", "mounting", "subjectScales"]);
  known(c.mounting, TAGS.mounting);
  const specific = c.mounting.CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC;
  const shake = c.mounting.CAMERA_SYSTEM_MOUNTING_SHAKE;
  return [
    c.subtype, c.group, c.label, c.level, fields(TAGS.camera, c.fields),
    [
      enc(c.mounting.CAMERA_SYSTEM_MOUNTING_OFFSET),
      specific === undefined ? null
        : specific.kind === "parameters" ? ["parameters", enc(specific.values)]
          : ["subjectBinding", specific.binding, enc(specific.values)],
      shake === undefined ? null : [shake.enabled, enc(shake.values)],
    ],
    c.subjectScales.map(s => [s.subjectId, enc(s.scale)]),
  ];
}

/** Each kind's parser and description. */
const KINDS: Record<string, (text: string) => unknown> = {
  racingLine: text => attempt(() => describeRacingLine(parseRacingLine(text))),
  tracks: text => attempt(() => describeDatabase(parseTrackDatabase(text), r => [
    r.id, fields(TAGS.track, r, ["id", "difficulty"]), [enc(r.difficulty.EASY), enc(r.difficulty.MEDIUM), enc(r.difficulty.HARD)],
  ])),
  gates: text => attempt(() => parseTrackGates(text).map(gate => fields(TAGS.gate, gate))),
  config: text => attempt(() => describeConfig(parseTrackConfig(text))),
  surface: text => attempt(() => describeDatabase(parseSurfaceDatabase(text), r => [r.id, fields(TAGS.surface, r, ["id"])])),
  cameras: text => attempt(() => parseCameraDatabase(text).map(describeCamera)),
  viewports: text => attempt(() => parseCameraViewports(text).map(v => [
    v.type, v.aspects.map(a => [a.aspectRatio, enc(a.single), enc(a.split)]),
  ])),
  override: text => attempt(() => {
    const o = parseCameraOverride(text);
    return [o.subtype, enc(o.fov), o.sourceToken];
  }),
};

const cameraFiles = vfs.list("data/ascii/cameras/");
const corpus: [kind: string, path: string][] = [
  ...[...vfs.list("data/ascii/tracks/"), "data/ascii/ai_dflt.dat"].map(file => ["racingLine", file] as [string, string]),
  ["tracks", "data/ascii/tracks.dat"],
  ...vfs.list("data/ascii/gate/main/").map(file => ["gates", file] as [string, string]),
  ...vfs.list("3ddata/tracks/configs/").map(file => ["config", file] as [string, string]),
  ["surface", "data/ascii/surface.dat"],
  ...["cameras", "viewports", "override"].flatMap(kind => cameraFiles.map(file => [kind, file] as [string, string])),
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

const next = random(0x7a_2026);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const FUZZ_TAGS = [
  ...Object.values(TAGS).flat(), "TRACK_TOOL_HEADER", "TRACK_TOOL_VERSION_NUMBER", "TRACK_TOOL_CREATION_DATE",
  "TRACK_TOOL_TIMESTAMP", "TRACK_TOOL_SCENE_NAME", "TRACK_TOOL_TOLERANCE", "TRACK_TOOL_REVERSE_FLAG", "TRACK_TOOL_DATA",
  "TRACK_TOOL_NUM_RACING_LINE_POINTS", "TRACK_TOOL_RACING_LINE_LENGTH", "TRACK_TOOL_TRACK_EDGE_MODIFIER",
  "TRACK_TOOL_RACING_LINE_POINTS_START", "TRACK_TOOL_RACING_LINE_POINTS_END", "TRACK_TOOL_NUM_PITLANE_POINTS",
  "TRACK_TOOL_PITLANE_LENGTH", "TRACK_TOOL_PITLANE_POINTS_START", "TRACK_TOOL_PITLANE_POINTS_END",
  "TRACK_TOOL_NUM_GARAGE_LINE_POINTS", "TRACK_TOOL_GARAGE_LINE_POINTS_START", "TRACK_TOOL_GARAGE_LINE_POINTS_END",
  "TRACK", "DIFFICULTY_DATA", "DIFFICULTY_LEVEL", "TRIGGER", "END_SUB_SCRIPT", "START", "END", "CAMERA_SYSTEM_CAMERA",
  "CAMERA_SYSTEM_CAMERA_CREATE", "CAMERA_SYSTEM_MOUNTING_CREATE", "CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE",
  "CAMERA_SYSTEM_DIRECTOR_VIEWPORT", "BOGUS", "TYPE",
];
const NUMBERS = [
  "0", "-0", "+0", "1", "-1", "2", "3", "4", "5", "12", "1.5", ".5", "5.", "1e3", "1E-3", "1e400", "-1e400", "0.1",
  "1.5.5", "12abc", "0x10", "9007199254740991", "9007199254740993", "256", "255", "-3", "NaN", "Infinity", "1e", "+",
  ".", "00012", "1,5", "65.0f", "1.0F", "1ff", "f",
];
const SPACES = [" ", "﻿", " ", " ", "　", "\u000b", "\u000c", "\t", "\u0085", "​", "\r", "\n"];
const INSERTS = ['"', '"x"', '""', '"a b"', '"open', "//", " // c", "//x", ",", " , ", "é", "日本", "f"];
const LINES = [
  ":END", ":TYPE FUZZ", ':TRACK "FUZZ"', ":TRIGGER", ":TYPE GATE_MAIN", ":TYPE GATE_SUB", ":INTERPOLANT 0.5",
  ":END_SUB_SCRIPT", "1 2 3", "0.0, 0.0, 1.0, 1.0", '"unterminated', "// comment", "", "\t", ":DIFFICULTY_DATA",
  ":DIFFICULTY_LEVEL EASY", ":DIFFICULTY_LEVEL HARD", ":DIFFICULTY_LEVEL NOPE", "0.5", "FOG: 0.1 1 2 3", "FOG: 0.1 1 2 300",
  "SNOW_DENSITY: 0.5", "HEAT_HAZE_STRENGTH: 0.4", ":START", ":RUMBLE RUMBLE_X", ":CAMERA_SYSTEM_CAMERA_CREATE",
  ":CAMERA_SYSTEM_MOUNTING_CREATE", ":CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC MOUNTING_SUBJECT_BINDING_TYPE_X 1 2 3",
  ":CAMERA_SYSTEM_MOUNTING_TYPE_SPECIFIC 1 2 3 4", ":CAMERA_SYSTEM_MOUNTING_SHAKE 1 0.1 0.2 0.3 0.4",
  ":CAMERA_SYSTEM_MOUNTING_SUBJECT_SCALE_VALUE 1", '"SUBJECT" 0.5', ":CAMERA_SYSTEM_CAMERA_TYPE_SPECIFIC 1 2 3",
  ":CAMERA_SYSTEM_CAMERA_VIEWPORT_OFFSETS 0 0 1 1", ":CAMERA_SYSTEM_CAMERA_SECONDARY X", ":CAMERA_SYSTEM_DIRECTOR_VIEWPORT",
  "DIRECTOR_VIEWPORT_ASPECT_RATIO_TYPE_4_3", "ENTITY_SUB_TYPE_CAMERA_X", ":CAMERA_SYSTEM_CAMERA_FOV 1.0f",
  ":TRACK_TOOL_FLYING_LAP_START_INTERPOLANT 0.5", ":TRACK_TOOL_TIMESTAMP 1", ":TRACK_TOOL_SCENE_NAME raw // c",
  ":TRACK_TOOL_NUM_PITLANE_POINTS 1", ":TRACK_TOOL_PITLANE_LENGTH 1", ":TRACK_TOOL_PITLANE_POINTS_START",
  ":TRACK_TOOL_PITLANE_POINTS_END", ":TRACK_TOOL_PIT_SPHERE_POSITION 1 2 3", ":TRACK_TOOL_CREATION_DATE",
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

/** Each kind's fuzzed files, record opener and terminator. The racing lines are the smallest few, to keep it cheap. */
const racingLines = [...vfs.list("data/ascii/tracks/")].sort((a, b) => texts.get(a)!.length - texts.get(b)!.length || (a < b ? -1 : 1));
const FUZZ_FILES: [kind: string, paths: readonly string[], opener: string | null, terminator: string | null][] = [
  ["racingLine", ["data/ascii/ai_dflt.dat", ...racingLines.slice(0, 4)], null, null],
  ["tracks", ["data/ascii/tracks.dat"], "TRACK", ":END"],
  ["gates", vfs.list("data/ascii/gate/main/"), "TRIGGER", ":END"],
  ["config", vfs.list("3ddata/tracks/configs/"), null, null],
  ["surface", ["data/ascii/surface.dat"], "TYPE", ":END"],
  ["cameras", cameraFiles.filter(file => /\/(cameras|ca_debug)\.dat$/.test(file)), "CAMERA_SYSTEM_CAMERA", null],
  ["viewports", cameraFiles.filter(file => file.endsWith("/ca_vport.dat")), "CAMERA_SYSTEM_DIRECTOR_VIEWPORT", null],
  ["override", cameraFiles.filter(file => file.endsWith("/ca_all.dat")), null, null],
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
  // Half the time a directive line, so the long point and gate lists do not swallow every edit.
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
      edit(chance(0.6) ? `${text} ${choose(["1", "x", "0", "-1", '"q"', "a b", "1.0f"])}` : text.replace(/\s*\S+\s*$/, ""));
      break;
    case 12:
      edit(chance(0.5) ? text.toLowerCase() : text.replace(/^(\s*):/, "$1"));
      break;
    case 13: {
      const name = choose([...base.names.slice(0, 20), "NOPE", '"Nope"', '"BAYAF"', '"bayaf"', "a.b-c", "bad name", "", "ünï", '"İ"']);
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

const FUZZ_CASES = 3200;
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
