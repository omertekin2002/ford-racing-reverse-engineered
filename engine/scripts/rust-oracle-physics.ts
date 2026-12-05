// Writes what the TypeScript engine's pure vehicle-model functions (engine/src/physics/vehiclePhysics.ts) return for
// every installed car and for fuzzed records, one JSON line at a time, for the Rust fr3-physics oracle test
// (rust/crates/fr3-physics/tests/oracle.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-physics.ts [game-dir] > oracle-physics.jsonl
//
// Run it with Node 24 or later: `**` in V8 12.4 (Node 22) rounds differently from V8 13.6 and glibc's pow, which the
// Rust port reproduces (see rust/crates/fr3-physics/src/js.rs).
//
// As in rust-oracle-race.ts, JavaScript numbers are written as the hex bits of their little-endian IEEE 754 encoding,
// so -0 is compared exactly; an absent value is null. A result is its number (or, for tyreCapacity, [patch, capacity,
// longCapacity]); a call that throws is written as [message] instead.
//
// The lines:
// - {grid}, first: the input grids the car lines use, each a list of numbers:
//   steeringSpeeds, steeringInputs, slipPercents, slipAngles (radians), loads, frictions, cambers, rollingLoads,
//   angularSpeeds, surfaceDrags.
// - {car, wheelMasses, mass, torque, steering, slip, capacity, rolling} for every car in loadVehicleDatabases' order,
//   from resolveCarConfig:
//     wheelMasses  [front, rear], Math.max(1, MASS ?? 30) of each tyre, as VehiclePhysics builds its wheels
//     mass         computeMassProperties(body, setup): [mass, centre of mass x, y, z, the 9 tensor values]
//     torque       [[rpm, engineTorqueAtRpm(engine, rpm)]], over 0 to MAX_RPM + 3000 in 250 rpm steps and boundary
//                  values around MAX_RPM and the thousands
//     steering     steeringTarget(control, speed, input, analog) for each steering speed, then input, then analog
//                  (false, true)
//     slip         combinedSlip(table, percent, angle, lateral) for each tyre (front, rear), then lateral (false:
//                  longitudinalSlip, true: lateralSlip), then slip percent, then slip angle
//     capacity     tyreCapacity({ tyre, mass: wheel mass }, load, friction, road, camber) for each tyre, then load,
//                  then friction, then road (false, true), then camber
//     rolling      wheelRollingResistance({ tyre }, load, angularSpeed, surfaceDrag) for each tyre, then rolling load,
//                  then angular speed, then surface drag
// - {fuzz, record, cases} for each generated record (a fixed seed), where fuzz names the function:
//     mass       record [[[component, mass, [x, y, z]]], DIMENSIONS, ballast], cases [result]
//     torque     record [MAX_RPM, TORQUE_MODIFIER, torque samples (any length)], cases [[rpm, result]]
//     steering   record [STEERING_ANGLE_MAX_SPEED, STEERING_ANGLE_ARRAY, DPAD_INPUT_ARRAY], cases
//                [[speed, input, analog, result]]
//     slip       record: the table (rows of any length) or null, cases [[lateral, percent, angle, result]]
//     capacity   record: a tyre, cases [[wheel mass, load, friction, road, camber, result]]
//     rolling    record: a tyre, cases [[load, angularSpeed, surfaceDrag, result]]
//   where a tyre is [TYRE_PATCH_LENGTH, WIDTH, ROAD_MAGIC_GRIP_NUMBER, OFFROAD_MAGIC_GRIP_NUMBER, ROLLING_RESISTANCE,
//   verticalLoad], a ballast is [component, mass, [x, y, z]] and a table of pairs is [[x, y]].
//
// The game directory defaults to the repo's game/.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  loadVehicleDatabases,
  resolveCarConfig,
  type BodyRecord,
  type ControlRecord,
  type EngineRecord,
  type Pair,
  type SetupRecord,
  type TyreRecord,
} from "../src/formats/databases.js";
import {
  combinedSlip,
  computeMassProperties,
  engineTorqueAtRpm,
  steeringTarget,
  tyreCapacity,
  wheelRollingResistance,
  type MassProperties,
  type TyreCapacity,
} from "../src/physics/vehiclePhysics.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const nodeMajor = Number(process.versions.node.split(".")[0]);
if (nodeMajor < 24) throw new Error(`rust-oracle-physics.ts needs Node 24 or later, not ${process.versions.node}`);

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

/** The encoded result, or [message] if it throws. */
function attempt(describe: () => unknown): unknown {
  try {
    return enc(describe());
  } catch (error) {
    return [error instanceof Error ? error.message : String(error)];
  }
}

const describeMass = (m: MassProperties): number[] => [m.mass, ...m.centerOfMass, ...m.inertiaTensor];
const describeCapacity = (c: TyreCapacity): number[] => [c.patch, c.capacity, c.longCapacity];
const degree = Math.PI / 180;

// The car grids.
const grid = {
  steeringSpeeds: [-50, -1, -0, 0, 0.5, 1, 5, 10, 25, 37.3, 50, 75, 99.9, 100, 150, 300, 1e6],
  steeringInputs: [-2, -1, -0.75, -0.5, -0.1, -0, 0, 0.1, 0.33, 0.5, 0.9, 1, 1.5],
  slipPercents: [-10, -0, 0, 1, 2.5, 5, 7.5, 10, 15, 22, 37, 50, 63, 80, 100, 150, 1000],
  slipAngles: [-10, -0, 0, 0.5, 1, 2, 3.7, 5, 8, 10, 12.5, 15, 20, 30, 45, 90, 200].map(d => d * degree),
  loads: [-1000, -0, 0, 100, 1000, 2500, 4000, 6000, 10000, 50000],
  frictions: [0, 0.5, 0.95, 1, 1.3],
  cambers: [-1.2, -0.3, -0.05, -0, 0, 0.01, 0.1, 0.5, 1],
  rollingLoads: [-100, 0, 500, 3000, 8000, 1e6],
  angularSpeeds: [-300, -50, -0, 0, 1, 10, 60, 150, 400],
  surfaceDrags: [-1, 0, 0.001, 0.5, 2, 5],
};
await write({ grid: Object.fromEntries(Object.entries(grid).map(([key, values]) => [key, enc(values)])) });

/** 0 to MAX_RPM + 3000 in 250 rpm steps, then values just around MAX_RPM, every thousand and a few others. */
function rpmGrid(engine: EngineRecord): number[] {
  const max = engine.fields.MAX_RPM ?? 7000;
  const rpms: number[] = [];
  for (let rpm = 0; rpm <= max + 3000; rpm += 250) rpms.push(rpm);
  rpms.push(max, max - 1e-9, max + 1e-9, max * (1 - 2 ** -52), max * (1 + 2 ** -52), max + 0.5, max + 1000.25);
  for (let k = 1; k * 1000 <= max + 2000; k++) rpms.push(k * 1000 - 1e-9, k * 1000 + 1e-9, k * 1000 - 0.5);
  rpms.push(-0, -1, -1000, 1234.5678, 999.999, 3333.3333, 0.001);
  return rpms;
}

const bools = [false, true] as const;
const db = await loadVehicleDatabases(vfs);
for (const { id } of db.cars.values()) {
  const config = resolveCarConfig(db, id);
  const tyres = [config.frontTyre, config.rearTyre];
  const wheelMasses = tyres.map(tyre => Math.max(1, tyre.fields.MASS ?? 30));
  const steering: unknown[] = [];
  for (const speed of grid.steeringSpeeds) {
    for (const input of grid.steeringInputs) {
      for (const analog of bools) steering.push(attempt(() => steeringTarget(config.control, speed, input, analog)));
    }
  }
  const slip: unknown[] = [];
  const capacity: unknown[] = [];
  const rolling: unknown[] = [];
  tyres.forEach((tyre, t) => {
    for (const lateral of bools) {
      const table = lateral ? tyre.lateralSlip : tyre.longitudinalSlip;
      for (const percent of grid.slipPercents) {
        for (const angle of grid.slipAngles) slip.push(attempt(() => combinedSlip(table, percent, angle, lateral)));
      }
    }
    const wheel = { tyre, mass: wheelMasses[t]! };
    for (const load of grid.loads) {
      for (const friction of grid.frictions) {
        for (const road of bools) {
          for (const camber of grid.cambers) {
            capacity.push(attempt(() => describeCapacity(tyreCapacity(wheel, load, friction, road, camber))));
          }
        }
      }
    }
    for (const load of grid.rollingLoads) {
      for (const angular of grid.angularSpeeds) {
        for (const drag of grid.surfaceDrags) {
          rolling.push(attempt(() => wheelRollingResistance(wheel, load, angular, drag)));
        }
      }
    }
  });
  await write({
    car: id,
    wheelMasses: enc(wheelMasses),
    mass: attempt(() => describeMass(computeMassProperties(config.body, config.setup))),
    torque: rpmGrid(config.engine).map(rpm => [enc(rpm), attempt(() => engineTorqueAtRpm(config.engine, rpm))]),
    steering,
    slip,
    capacity,
    rolling,
  });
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

const next = random(0x0f3_2026);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const EDGES = [
  0, -0, 1, -1, 0.5, -0.5, 2, 10, 100, NaN, Infinity, -Infinity, Number.MIN_VALUE, -Number.MIN_VALUE,
  2.2250738585072014e-308, 1e-300, 1e300, Number.MAX_VALUE, -Number.MAX_VALUE, 2 ** 53, 0.1, 1 / 3, 1 - 2 ** -53,
  1 + 2 ** -52,
];

/** A number: an edge value, a small integer (near a table cell), a value of any magnitude or one in [lo, hi]. */
function num(lo = -10, hi = 10): number {
  const kind = next();
  if (kind < 0.2) return choose(EDGES);
  if (kind < 0.35) return pick(-3, 25) + choose([0, 0, -1e-9, 1e-9, 0.5]);
  if (kind < 0.5) return (chance(0.5) ? -1 : 1) * next() * 10 ** pick(-8, 8);
  return lo + next() * (hi - lo);
}

const optional = <T>(make: () => T, p = 0.75): T | undefined => (chance(p) ? make() : undefined);
const pairs = (lo: number, hi: number): Pair[] =>
  Array.from({ length: pick(0, 12) }, () => [num(-1, 12), num(lo, hi)] as const);

function slipTable(): number[][] | undefined {
  if (chance(0.1)) return undefined;
  const rows = pick(0, 12);
  const width = pick(0, 23);
  let degrees = num(-5, 5);
  return Array.from({ length: rows }, () => {
    // Mostly ascending keys, as authored; sometimes ragged rows.
    degrees = chance(0.85) ? degrees + next() * 10 : num(-20, 60);
    const length = chance(0.85) ? width : pick(0, 23);
    return Array.from({ length }, (_, i) => (i === 0 ? degrees : chance(0.9) ? next() * 1.5 : num()));
  });
}

const COMPONENTS = ["FRONT", "REAR", "BALLAST", "ballast", "Ballast", "ballaſt", "BALLAST ", "FRAME", "BALLASTS", ""];
const pointMass = (): { component: string; mass: number; position: readonly [number, number, number] } => ({
  component: choose(COMPONENTS),
  mass: chance(0.8) ? next() * 400 : num(-50, 50),
  position: [num(-3, 3), num(-1, 2), num(-3, 3)],
});
const describePoint = (p: ReturnType<typeof pointMass>): unknown[] => [p.component, enc(p.mass), enc(p.position)];

function tyre(): { record: TyreRecord; described: unknown[] } {
  const fields = {
    TYRE_PATCH_LENGTH: optional(() => num(0, 0.2)),
    WIDTH: optional(() => num(0, 0.4)),
    ROAD_MAGIC_GRIP_NUMBER: optional(() => num(-5, 80)),
    OFFROAD_MAGIC_GRIP_NUMBER: optional(() => (chance(0.3) ? 0 : num(-5, 80))),
    ROLLING_RESISTANCE: optional(() => num(-0.01, 0.1)),
  };
  const verticalLoad = optional(() => pairs(0, 3), 0.7);
  const record = { id: "fuzz", fields, verticalLoad, sounds: [] } as unknown as TyreRecord;
  return {
    record,
    described: [
      fields.TYRE_PATCH_LENGTH, fields.WIDTH, fields.ROAD_MAGIC_GRIP_NUMBER, fields.OFFROAD_MAGIC_GRIP_NUMBER,
      fields.ROLLING_RESISTANCE, verticalLoad,
    ].map(enc),
  };
}

const CASES = 24;

for (let i = 0; i < 400; i++) {
  const masses = Array.from({ length: pick(0, 6) }, pointMass);
  const dimensions = optional(() => [num(0, 3), num(0, 2), num(0, 6)] as const, 0.5);
  const ballast = optional(pointMass, 0.5);
  const body = {
    id: "fuzz", fields: { DIMENSIONS: dimensions }, masses, collisionSpheres: [], aerofoils: [],
  } as unknown as BodyRecord;
  const setup = { id: "fuzz", fields: {}, gearRatios: [], ballast } as unknown as SetupRecord;
  await write({
    fuzz: "mass",
    record: [masses.map(describePoint), enc(dimensions), ballast ? describePoint(ballast) : null],
    cases: [attempt(() => describeMass(computeMassProperties(body, setup)))],
  });
}

for (let i = 0; i < 300; i++) {
  const maxRpm = optional(() => (chance(0.6) ? pick(3, 17) * 500 : num(-1000, 20000)));
  const modifier = optional(() => num(-1, 3));
  const torque = Array.from({ length: chance(0.6) ? 18 : pick(0, 20) }, () => (chance(0.9) ? next() * 500 : num()));
  const engine = {
    id: "fuzz", fields: { MAX_RPM: maxRpm, TORQUE_MODIFIER: modifier }, torqueCurve: [], torque, peakPowerRpm: 0,
    inverseTurboMass: 0,
  } as unknown as EngineRecord;
  const rpms = Array.from({ length: CASES }, () => (chance(0.3) ? (maxRpm ?? 7000) + num(-2, 2) : num(-500, 22000)));
  await write({
    fuzz: "torque",
    record: [enc(maxRpm), enc(modifier), enc(torque)],
    cases: rpms.map(rpm => [enc(rpm), attempt(() => engineTorqueAtRpm(engine, rpm))]),
  });
}

for (let i = 0; i < 300; i++) {
  const maxSpeed = optional(() => num(-10, 120));
  const angles = optional(() => pairs(0, 40));
  const dpad = optional(() => pairs(0, 1));
  const control = {
    id: "fuzz", STEERING_ANGLE_MAX_SPEED: maxSpeed, STEERING_ANGLE_ARRAY: angles, DPAD_INPUT_ARRAY: dpad,
  } as unknown as ControlRecord;
  const cases = Array.from({ length: CASES }, () => [num(-200, 200), num(-1.5, 1.5), chance(0.5)] as const);
  await write({
    fuzz: "steering",
    record: [enc(maxSpeed), enc(angles), enc(dpad)],
    cases: cases.map(([speed, input, analog]) => [
      enc(speed), enc(input), analog, attempt(() => steeringTarget(control, speed, input, analog)),
    ]),
  });
}

for (let i = 0; i < 400; i++) {
  const table = slipTable();
  const cases = Array.from({ length: CASES }, () => [chance(0.5), num(-20, 150), num(-0.5, 1.6)] as const);
  await write({
    fuzz: "slip",
    record: enc(table),
    cases: cases.map(([lateral, percent, angle]) => [
      lateral, enc(percent), enc(angle), attempt(() => combinedSlip(table, percent, angle, lateral)),
    ]),
  });
}

for (let i = 0; i < 300; i++) {
  const { record, described } = tyre();
  const cases = Array.from({ length: CASES }, () => [
    chance(0.7) ? next() * 60 : num(-20, 60), num(-2000, 20000), num(-0.5, 1.5), chance(0.5), num(-1.5, 1.5),
  ] as const);
  await write({
    fuzz: "capacity",
    record: described,
    cases: cases.map(([mass, load, friction, road, camber]) => [
      enc(mass), enc(load), enc(friction), road, enc(camber),
      attempt(() => describeCapacity(tyreCapacity({ tyre: record, mass }, load, friction, road, camber))),
    ]),
  });
}

for (let i = 0; i < 300; i++) {
  const { record, described } = tyre();
  const cases = Array.from({ length: CASES }, () => [num(-2000, 1e5), num(-500, 500), num(-1, 6)] as const);
  await write({
    fuzz: "rolling",
    record: described,
    cases: cases.map(([load, angular, drag]) => [
      enc(load), enc(angular), enc(drag), attempt(() => wheelRollingResistance({ tyre: record }, load, angular, drag)),
    ]),
  });
}
