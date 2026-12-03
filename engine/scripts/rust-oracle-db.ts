// Writes what the TypeScript engine's text database readers (engine/src/formats/databases.ts) return for the ten
// vehicle databases, every car, every other text database and generated variants of the vehicle files, one JSON line
// at a time, for the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-db.ts [game-dir] > oracle-db.jsonl
//
// Everything is written as nested arrays, never objects, so the Rust test can hash the same JSON text. Numbers that
// are JavaScript numbers in the records (integers included) are written as the hex bits of their little-endian IEEE
// 754 encoding, so -0 and Math.fround are compared exactly; absent optional values are null. A call that throws is
// written as [message].
//
// - readDatabaseText's result is [preamble, directives]: a row is [line, tokens], a directive [tag, line, tokens, rows].
// - A database is [entries], each entry [key, record] in Map order. Records:
//   engine   [id, parentId, fields, torqueCurve, torque, peakPowerRpm, inverseTurboMass]
//   gearbox  [id, parentId, fields]
//   tyre     [id, parentId, fields, longitudinalSlip, lateralSlip, verticalLoad, camberThrust, [[type, values, startRpm]]]
//   car      [id, fields, [[type, value]], [[type, stem]]]
//   body     [id, parentId, fields, [[component, mass, position]], [[position, radius]], [[type, vertices]]]
//   brake    [id, parentId, BRAKE_SPEED, BRAKE_RADIUS, BRAKE_MAX_FORCE, ADDITIONAL_BRAKING]
//   setup    [id, parentId, fields, [[index, ratio]], [component, mass, position] or null]
//   control  [id, fields]
//   material [id, fields]
//   overlay  [id, [SET, BEZEL, NEEDLE, FLAT_NEEDLE], [[kind, asset, maximum, placement fields]]]
//   where fields lists the schema's tags in schema order (FIELD_TAGS below), each value or null.
//
// The lines:
// - {file, grammar, parsed} for each DATA/ASCII/CARS file, read with readText: readDatabaseText and its parser.
// - {car, resolved} for each car id in CARDATA.DAT, then a few unknown or differently cased ids, resolved against
//   loadVehicleDatabases(vfs): [car id, body id, body parentId, masses, collision spheres, shapeFolder, engine id,
//   gearbox id, front tyre id, rear tyre id, brakes id, setup id, control id, overlay id or null].
// - {path, digest} for every other DATA/**/*.DAT and *.TXT file vfs.list returns: the first 16 hex digits of the
//   SHA-256 of the JSON of readDatabaseText's result.
// - {fuzz, file, segments, digest} for each generated case (a fixed seed): the vehicle file's text split on "\n",
//   with lines dropped, duplicated, swapped, retagged, renumbered, cut or edited (quotes, comments, \r, Unicode
//   whitespace, a byte order mark), then joined with "\n". segments rebuilds it: [start, end] is the file's lines
//   start..end, a string is a line of its own. digest is the first 16 hex digits of the SHA-256 of the JSON of what
//   the file's parser returns (or [message]).
//
// The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  loadVehicleDatabases,
  parseBodyDatabase,
  parseBrakeDatabase,
  parseCarDatabase,
  parseControlDatabase,
  parseEngineDatabase,
  parseGearboxDatabase,
  parseMaterialDatabase,
  parseOverlayDatabase,
  parseSetupDatabase,
  parseTyreDatabase,
  readDatabaseText,
  resolveCarConfig,
  type BodyRecord,
  type BrakeRecord,
  type CarRecord,
  type ControlRecord,
  type Database,
  type EngineRecord,
  type GearboxRecord,
  type MaterialRecord,
  type OverlayRecord,
  type PointMass,
  type ResolvedCarConfig,
  type SetupRecord,
  type TextRow,
  type TyreRecord,
} from "../src/formats/databases.js";
import { normalizeGamePath } from "../src/vfs/types.js";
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
    return describe();
  } catch (error) {
    return [error instanceof Error ? error.message : String(error)];
  }
}

/** The schemas' keys, in their order in databases.ts. */
const FIELD_TAGS = {
  engine: [
    "LOCATION_TYPE", "ASPIRATION_TYPE", "FUEL_CUTOFF", "ENGINE_BRAKING", "TORQUE_MODIFIER", "ROUGHNESS", "MAX_RPM",
    "CAPACITY", "TICKOVER_RPM", "MAX_TURBO_PRESSURE", "FLYWHEEL_MASS", "FLYWHEEL_RADIUS", "ACCELERATOR_SPEED",
    "NUMBER_OF_TURBOS", "NUMBER_OF_CYLINDERS", "MAX_AIRFLOW", "TURBO_MASS", "MAX_FUELFLOW", "MAX_DELTA_FUELFLOW",
  ],
  gearbox: [
    "CLUTCH_SPEED", "CLUTCH_MAX_POWER", "TORQUE_SHIFT", "DRIVE_SPLIT", "TRANSMISSION_TYPE", "DIFF_TYPE", "DRIVE_TYPE",
    "ANTI_WHEELSPIN", "ANTI_WHEELSKID",
  ],
  tyre: [
    "ROAD_MAGIC_GRIP_NUMBER", "OFFROAD_MAGIC_GRIP_NUMBER", "WET_MAGIC_GRIP_PERCENTAGE", "TYRE_GRIP_DEPTH", "RADIUS",
    "TYRE_PATCH_LENGTH", "WIDTH", "MASS", "ROLLING_RESISTANCE",
  ],
  car: [
    "CAR_SETUP_TYPE", "CAR_BODY_TYPE", "CAR_ENGINE_TYPE", "CAR_GEARBOX_TYPE", "CAR_BRAKE_TYPE", "CAR_FRONT_TYRE_TYPE",
    "CAR_BACK_TYRE_TYPE", "CAR_CONTROL_TYPE", "CAR_OVERLAY_TYPE", "CAR_GROUP_TYPE", "TIME_CAR_GROUP_TYPE",
    "CAR_SOUND_TYPE", "ICON_FILENAME", "INGAME_TEXT_ENUM", "INGAME_SHORT_TEXT_ENUM", "CAR_APPROVED", "CAR_MODEL_YEAR",
    "CAR_APPROXIMATE_TOP_SPEED", "CAR_CAMERA_COLLISION_SPHERE_RADIUS", "AI_LATERAL_GRIP_MODIFIER", "SPEECH_TYPE",
    "CHALLENGE_THEME_TYPE", "TOKEN_TEXT_ENUM", "CHALLENGE_FILENAME", "TOKEN_FILENAME",
  ],
  body: [
    "GENERIC_BODY_FLAG", "OPEN_TOP", "DIMENSIONS", "MODEL_CD_FACTOR", "MODEL_DOWNFORCE_FACTOR", "BUMPER_HEIGHT",
    "OBJECT_3D_SHAPE",
  ],
  setup: [
    "RELAXATION_LENGTH", "BRAKE_DISTRIBUTION", "BRAKE_PAD_FRICTION", "AEROFOIL_ANGLES", "WHEEL_TOE_IN",
    "CAR_GROUND_CLEARANCE", "WHEEL_SPACING", "ANTI_ROLLBAR_STIFFNESS", "ANTI_DIVE_STIFFNESS", "SUSPENSION_MOE",
    "SUSPENSION_DAMPING", "SUSPENSION_NATURAL_LENGTH", "SUSPENSION_MIN_EXTENSION", "SUSPENSION_MAX_EXTENSION",
    "SUSPENSION_UPPER_TIE_LENGTH", "SUSPENSION_LOWER_TIE_LENGTH", "SUSPENSION_INNER_TIE_SPACING",
    "SUSPENSION_OUTER_TIE_SPACING",
  ],
  control: [
    "STEERING_ANGLE_MAX_SPEED", "STEERING_SPEED_MAX_SPEED", "STEERING_RETURN_SPEED", "STEERING_ANGLE_ARRAY",
    "STEERING_SPEED_ARRAY", "DPAD_INPUT_ARRAY", "JOYPAD_PC_INPUT_ARRAY", "JOYPAD_PS2_INPUT_ARRAY",
    "JOYPAD_XBOX_INPUT_ARRAY", "WHEEL_ANGLE_ARRAY", "WHEEL_INPUT_ARRAY",
  ],
  material: ["MOVEABLE", "SPARKABLE", "MASS_SCALING_FACTOR", "COLOUR"],
  overlay: ["SET", "BEZEL", "NEEDLE", "FLAT_NEEDLE"],
  placement: ["NEEDLE_CENTRE_X", "NEEDLE_CENTRE_Y", "NEEDLE_START", "NEEDLE_ARC"],
} as const;

/** The listed tags' values in order; any other key with a value is a schema this script does not know. */
function fields(tags: readonly string[], values: object, extra: readonly string[] = []): unknown[] {
  for (const [key, value] of Object.entries(values)) {
    if (value !== undefined && !tags.includes(key) && !extra.includes(key)) throw new Error(`unknown field ${key}`);
  }
  return tags.map(tag => enc((values as Record<string, unknown>)[tag]));
}

const describeMass = (mass: PointMass): unknown[] => [mass.component, enc(mass.mass), enc(mass.position)];

const describeEngine = (r: EngineRecord): unknown[] => [
  r.id, enc(r.parentId), fields(FIELD_TAGS.engine, r.fields), enc(r.torqueCurve), enc(r.torque), enc(r.peakPowerRpm),
  enc(r.inverseTurboMass),
];
const describeGearbox = (r: GearboxRecord): unknown[] => [r.id, enc(r.parentId), fields(FIELD_TAGS.gearbox, r.fields)];
const describeTyre = (r: TyreRecord): unknown[] => [
  r.id, enc(r.parentId), fields(FIELD_TAGS.tyre, r.fields), enc(r.longitudinalSlip), enc(r.lateralSlip),
  enc(r.verticalLoad), enc(r.camberThrust), r.sounds.map(s => [s.type, enc(s.values), enc(s.startRpm)]),
];
const describeCar = (r: CarRecord): unknown[] => [
  r.id, fields(FIELD_TAGS.car, r.fields), r.performance.map(p => [p.type, enc(p.value)]),
  r.liveries.map(l => [l.type, l.stem]),
];
const describeBody = (r: BodyRecord): unknown[] => [
  r.id, enc(r.parentId), fields(FIELD_TAGS.body, r.fields), r.masses.map(describeMass),
  r.collisionSpheres.map(s => [enc(s.position), enc(s.radius)]), r.aerofoils.map(a => [a.type, enc(a.vertices)]),
];
const describeBrake = (r: BrakeRecord): unknown[] => [
  r.id, enc(r.parentId), enc(r.BRAKE_SPEED), enc(r.BRAKE_RADIUS), enc(r.BRAKE_MAX_FORCE), enc(r.ADDITIONAL_BRAKING),
];
const describeSetup = (r: SetupRecord): unknown[] => [
  r.id, enc(r.parentId), fields(FIELD_TAGS.setup, r.fields), r.gearRatios.map(g => [enc(g.index), enc(g.ratio)]),
  r.ballast ? describeMass(r.ballast) : null,
];
const describeControl = (r: ControlRecord): unknown[] => [r.id, fields(FIELD_TAGS.control, r, ["id"])];
const describeMaterial = (r: MaterialRecord): unknown[] => [r.id, fields(FIELD_TAGS.material, r, ["id"])];
const describeOverlay = (r: OverlayRecord): unknown[] => [
  r.id, fields(FIELD_TAGS.overlay, r, ["id", "gauges"]),
  r.gauges.map(g => [g.kind, g.asset, enc(g.maximum), fields(FIELD_TAGS.placement, g.placement)]),
];

const describeDatabase = <T>(db: Database<T>, describe: (record: T) => unknown[]): unknown[] =>
  [[...db].map(([key, record]) => [key, describe(record)])];

const describeRow = (row: TextRow): unknown[] => [row.line, row.tokens];
const describeGrammar = (text: string): unknown => attempt(() => {
  const { preamble, directives } = readDatabaseText(text);
  return [preamble.map(describeRow), directives.map(d => [d.tag, d.line, d.tokens, d.rows.map(describeRow)])];
});

interface VehicleFile {
  file: string;
  /** The tag that opens a record. */
  opener: string;
  describe: (text: string) => unknown;
}

const vehicle = <T>(file: string, opener: string, parse: (text: string) => Database<T>, describe: (record: T) => unknown[]): VehicleFile =>
  ({ file, opener, describe: text => attempt(() => describeDatabase(parse(text), describe)) });

/** In loadVehicleDatabases' order. */
const VEHICLES: VehicleFile[] = [
  vehicle("CARDATA.DAT", "CAR_TYPE", parseCarDatabase, describeCar),
  vehicle("BODYDATA.DAT", "TYPE", parseBodyDatabase, describeBody),
  vehicle("ENGDATA.DAT", "TYPE", parseEngineDatabase, describeEngine),
  vehicle("GEARDATA.DAT", "TYPE", parseGearboxDatabase, describeGearbox),
  vehicle("TYREDATA.DAT", "TYPE", parseTyreDatabase, describeTyre),
  vehicle("BRAKDATA.DAT", "TYPE", parseBrakeDatabase, describeBrake),
  vehicle("CARSETUP.DAT", "CAR_TYPE", parseSetupDatabase, describeSetup),
  vehicle("CTRLDATA.DAT", "TYPE", parseControlDatabase, describeControl),
  vehicle("MATDATA.DAT", "TYPE", parseMaterialDatabase, describeMaterial),
  vehicle("OVERDATA.DAT", "TYPE", parseOverlayDatabase, describeOverlay),
];

const vehiclePath = (file: string): string => `DATA/ASCII/CARS/${file}`;
const texts = new Map<string, string>();
for (const { file, describe } of VEHICLES) {
  const text = await vfs.readText(vehiclePath(file));
  texts.set(file, text);
  await write({ file, grammar: describeGrammar(text), parsed: describe(text) });
}

// Every car, then ids that only match under JavaScript's toLowerCase (the Kelvin sign is k) or not at all.
const db = await loadVehicleDatabases(vfs);
const ids = [...db.cars.values()].map(car => car.id);
const unknown = ["", "NOT_A_CAR", ` ${ids[0]}`, ids[0]!.toLowerCase(), ids[0]!.toUpperCase()];
const withK = ids.find(id => /k/i.test(id));
if (withK) unknown.push(withK.replace(/k/i, "K"));
const withI = ids.find(id => /i/i.test(id));
if (withI) unknown.push(withI.replace(/i/i, "İ"));
const describeResolved = (c: ResolvedCarConfig): unknown[] => [
  c.car.id, c.body.id, enc(c.body.parentId), c.body.masses.map(describeMass),
  c.body.collisionSpheres.map(s => [enc(s.position), enc(s.radius)]), c.shapeFolder, c.engine.id, c.gearbox.id,
  c.frontTyre.id, c.rearTyre.id, c.brakes.id, c.setup.id, c.control.id, c.overlay?.id ?? null,
];
for (const car of [...ids, ...unknown]) await write({ car, resolved: attempt(() => describeResolved(resolveCarConfig(db, car))) });

// The rest of the text corpus, through the shared grammar.
const vehicleKeys = new Set(VEHICLES.map(({ file }) => normalizeGamePath(vehiclePath(file))));
for (const file of vfs.list("data/").filter(file => /\.(dat|txt)$/i.test(file) && !vehicleKeys.has(file))) {
  await write({ path: file, digest: digest(describeGrammar(await vfs.readText(file))) });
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

const next = random(0x0db_2026);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const TAGS = [
  ...Object.values(FIELD_TAGS).flat(), "INHERIT_TYPE", "TYPE", "CAR_TYPE", "END", "TORQUE_ARRAY", "SOUND_INFO", "VALUE",
  "START_RPM", "AEROFOIL", "POSITION", "MASS", "COLLISION_SPHERE", "GEARING_ARRAY", "CAR_PERFORMANCE", "VALID_LIVERY",
  "LONGITUDINAL_COMBINED_VALUES", "LATERAL_COMBINED_VALUES", "VERTICAL_LOAD", "CAMBER_THRUST", "ANALOG_SPEEDO_MPH",
  "ANALOG_SPEEDO_KPH", "REV_COUNTER_OUT_CAR", "REV_COUNTER_IN_CAR", "MAX", "BOGUS", "TRACK_TOOL_SCENE_NAME",
];
const NUMBERS = [
  "0", "-0", "+0", "1", "-1", "2", "10", "1.5", ".5", "5.", "1e3", "1E-3", "1e400", "-1e400", "3.4028235e38", "3.5e38",
  "0.1", "1.5.5", "12abc", "0x10", "9007199254740991", "9007199254740993", "-9007199254740992", "18000", "17749", "256",
  "255", "-3", "NaN", "Infinity", "1e", "+", ".", "00012", "1,5", "١٢",
];
/** JavaScript whitespace, line terminators, and characters Rust or Unicode count as whitespace but JavaScript does not. */
const SPACES = [" ", "﻿", " ", " ", "　", " ", "\u000b", "\u000c", "\t", "\u0085", "᠎", "​", "\r", "\n"];
const INSERTS = [
  '"', '"x"', '""', '"a b"', '"open', "//", " // c", "//x", ",", " , ", "BEGIN:EFFECT", "é", "日本",
];
const LINES = [
  ":END", "BEGIN:EFFECT", "END:EFFECT // x", ":TYPE FUZZ", ":CAR_TYPE FUZZ", ":INHERIT_TYPE NOPE", "1 2", '"unterminated',
  ":MASS hull 1 0 0 0", ":SOUND_INFO", "// comment", "", "\t", ":TORQUE_ARRAY", ":MAX_RPM 18000", ":GEARING_ARRAY 2",
  "max_rpm 5000", "TORQUE_ARRAY // colon-less", "TYPE: X", ":TRACK_TOOL_SCENE_NAME // x", ":COLOUR 1 2 3",
  ":REV_COUNTER_OUT_CAR X", ":MAX 1", "/ F150 1998", ":WHEEL_SPACING 1.5, 2.0s // typo", ":WHEEL_SPACING 1, 2s x",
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
  lines: string[];
  /** The line indices of the record openers, after the first. */
  openers: number[];
  names: string[];
}

const bases = new Map<string, Base>();
for (const { file, opener } of VEHICLES) {
  const text = texts.get(file)!;
  const { directives } = readDatabaseText(text);
  const starts = directives.filter((d, i) => d.tag === opener && !["SOUND_INFO", "AEROFOIL"].includes(directives[i - 1]?.tag ?? ""));
  bases.set(file, {
    lines: text.split("\n"),
    openers: starts.slice(1).map(d => d.line - 1),
    names: starts.map(d => d.tokens[0] ?? "").filter(Boolean),
  });
}

type Entry = number | string;

function mutate(entries: Entry[], base: Base): void {
  const lineText = (entry: Entry): string => (typeof entry === "number" ? base.lines[entry]! : entry);
  if (entries.length === 0) {
    entries.push(choose(LINES));
    return;
  }
  const at = pick(0, entries.length - 1);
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
      const tag = choose(TAGS);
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
      edit(chance(0.6) ? `${text} ${choose(["1", "x", "0", "-1", '"q"', "a b"])}` : text.replace(/\s*\S+\s*$/, ""));
      break;
    case 12:
      edit(chance(0.5) ? text.toLowerCase() : text.replace(/^(\s*):/, "$1"));
      break;
    case 13: {
      const name = choose([...base.names.slice(0, 20), "NOPE", "a.b-c", "bad name", "", "ünï", "ſ"]);
      edit(text.replace(/\S+\s*$/, name));
      break;
    }
    default:
      entries.splice(at, 0, choose([...LINES, ...base.names.slice(0, 5).map(name => `:TYPE ${name}`)]));
  }
}

/** Runs of consecutive base lines as [start, end], other lines as strings. */
function segments(entries: readonly Entry[]): unknown[] {
  const result: unknown[] = [];
  for (const entry of entries) {
    const last = result.at(-1);
    if (typeof entry === "number" && Array.isArray(last) && last[1] === entry) (last as number[])[1]++;
    else result.push(typeof entry === "number" ? [entry, entry + 1] : entry);
  }
  return result;
}

const FUZZ_CASES = 3000;
for (let index = 0; index < FUZZ_CASES; index++) {
  const { file, describe } = VEHICLES[index % VEHICLES.length]!;
  const base = bases.get(file)!;
  let entries: Entry[] = base.lines.map((_, line) => line);
  if (base.openers.length > 0 && chance(0.6)) entries = [...entries.slice(0, choose(base.openers)), ":END"];
  const mutations = choose([0, 1, 1, 1, 2, 2, 3]);
  for (let m = 0; m < mutations; m++) mutate(entries, base);
  const text = entries.map(entry => (typeof entry === "number" ? base.lines[entry]! : entry)).join("\n");
  await write({ fuzz: index, file, segments: segments(entries), digest: digest(describe(text)) });
}
