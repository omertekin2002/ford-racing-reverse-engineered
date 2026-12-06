// Writes what the TypeScript engine's VehiclePhysics constructor (engine/src/physics/vehiclePhysics.ts) derives from
// every installed car, and from fuzzed variants of them, one JSON line at a time, for the Rust fr3-physics setup oracle
// test (rust/crates/fr3-physics/tests/setup_oracle.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-vehicle-setup.ts [game-dir] > oracle-vehicle-setup.jsonl
//
// Run it with Node 24 or later, as rust-oracle-physics.ts: the rolling resistance uses `**`.
//
// The cars are built with a stub track that the wheels never touch (the constructor only places them), and the setup
// is read from VehiclePhysics's private fields. Numbers are written as the hex bits of their little-endian IEEE 754
// encoding, so -0 is compared exactly; an absent value is null.
//
// The lines:
// - {car, options, setup} for every car in loadVehicleDatabases' order, with each of the option sets below.
// - {car, patch, options, setup} for each fuzzed variant (a fixed seed): resolveCarConfig's records with the patch
//   applied (see applyPatch), so the Rust test can apply the same patch.
// where setup is describe()'s object (see there), or {threw: message} when the constructor throws (a NaN tyre load in
// the drag calibration's table lookup).
//
// The game directory defaults to the repo's game/.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { loadVehicleDatabases, resolveCarConfig, type ResolvedCarConfig } from "../src/formats/databases.js";
import type { TrackSpatial } from "../src/physics/trackSpatial.js";
import { VehiclePhysics, type VehiclePhysicsOptions } from "../src/physics/vehiclePhysics.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const nodeMajor = Number(process.versions.node.split(".")[0]);
if (nodeMajor < 24) throw new Error(`rust-oracle-vehicle-setup.ts needs Node 24 or later, not ${process.versions.node}`);

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};

/** Numbers as their bits, recursively (typed arrays too); undefined as null. */
function enc(value: unknown): unknown {
  if (typeof value === "number") return f64Bits(value);
  if (value instanceof Float32Array) return Array.from(value, f64Bits);
  if (Array.isArray(value)) return value.map(enc);
  if (value === undefined || value === null) return null;
  if (typeof value === "string" || typeof value === "boolean") return value;
  if (typeof value === "object") return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, enc(item)]));
  throw new Error(`cannot describe ${typeof value}`);
}

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

/** A track the car never touches: every ground query misses. */
const nowhere = {
  queryGroundBelowInto: (_x: number, _y: number, _z: number, out: { hit: boolean }) => {
    out.hit = false;
    return out;
  },
  queryGroundBelowAt: (_point: readonly number[], out: { hit: boolean }) => {
    out.hit = false;
    return out;
  },
} as unknown as TrackSpatial;

const rpms = [-1000, -0, 0, 1, 500, 999.5, 1000, 1500, 2250, 3000, 4100, 5000, 5999.9, 6000, 7000, 7500, 8000, 9000,
  10000, 13000, 20000];
const speeds = [-30, -0, 0, 1, 5, 10, 22.5, 40, 55.5, 70, 90, 120, 200];
const rpmLimits = [-1, 0, 3000, 6650.65, 7000, 9500, Infinity];

/**
 * The setup, by private field name:
 *   mass [mass, inverseMass], inertia and inverseInertia (16 floats each, inverseInertia null if singular), gears
 *   [[index, ratio]] in Map order, scalars [gearCount, finalDrive, maxRpm, redlineRpm, idleRpm, derivedRpm, flywheel,
 *   shiftDelay, boostTorqueMultiplier, powerMultiplier, drivenRadius, dragCoefficient], flags [automatic,
 *   tractionControl, stabilityControl, frontDriven, rearDriven], driveWeights, collisionSpheres [[x, y, z, radius]],
 *   wheels [[mount x, y, z, natural, radius, spring, mass, minimum, maximum, damper, peakLongitudinal]], groundProbes,
 *   upshiftRpm (gears 1 to gearCount), lowestGear,
 * and the steady-state helpers over fixed grids:
 *   ratio for gears -2 to gearCount + 1, without then with boost; rawRatio for the same gears; steadyTorque and
 *   steadyTransfer at each rpm; steadyWheelForce for gears 1 to gearCount + 1, then each speed, then each rpm limit;
 *   rollingResistance and roadResistance at each speed.
 */
function describe(config: ResolvedCarConfig, options: VehiclePhysicsOptions): object {
  let car: VehiclePhysics;
  try {
    car = new VehiclePhysics(config, nowhere, { ...options, position: [0, 0, 0] });
  } catch (error) {
    return { threw: error instanceof Error ? error.message : String(error) };
  }
  const p = car as unknown as Record<string, any>;
  const gearCount: number = p.gearCount;
  const gears: number[] = [];
  for (let gear = -2; gear <= gearCount + 1; gear++) gears.push(gear);
  const ratio = (gear: number, boost: boolean): number => {
    car.state.boostActive = boost;
    const value = p.ratio(gear) as number;
    car.state.boostActive = false;
    return value;
  };
  const forces: number[] = [];
  for (let gear = 1; gear <= gearCount + 1; gear++) {
    for (const speed of speeds) for (const limit of rpmLimits) forces.push(p.steadyWheelForce(gear, speed, limit));
  }
  return {
    mass: [car.massProperties.mass, car.inverseMass],
    inertia: p.inertia,
    inverseInertia: p.inverseInertia,
    gears: [...(p.gears as Map<number, number>).entries()],
    scalars: [gearCount, p.finalDrive, car.state.maxRpm, car.state.redlineRpm, p.idleRpm, p.derivedRpm, p.flywheel,
      p.shiftDelay, p.boostTorqueMultiplier, p.powerMultiplier, p.drivenRadius, car.dragCoefficient],
    flags: [car.automatic, p.tractionControl, p.stabilityControl, ...p.drivenAxles],
    driveWeights: p.driveWeights,
    collisionSpheres: (p.collisionSpheres as { position: number[]; radius: number }[])
      .map(({ position, radius }) => [...position, radius]),
    wheels: (p.wheelSetup as Record<string, any>[]).map(wheel => [...wheel.mount, wheel.natural, wheel.radius,
      wheel.spring, wheel.mass, wheel.minimum, wheel.maximum, wheel.damper, wheel.peakLongitudinal]),
    groundProbes: p.groundProbes,
    upshiftRpm: (p.upshiftRpm as number[]).slice(1),
    lowestGear: (p.gears as Map<number, number>).has(-1) ? -1 : 0,
    ratio: [...gears.map(gear => ratio(gear, false)), ...gears.map(gear => ratio(gear, true))],
    rawRatio: gears.map(gear => p.rawRatio(gear)),
    steadyTorque: rpms.map(rpm => p.steadyTorque(rpm)),
    steadyTransfer: rpms.map(rpm => p.steadyTransfer(rpm)),
    steadyWheelForce: forces,
    rollingResistance: speeds.map(speed => p.rollingResistance(speed)),
    roadResistance: speeds.map(speed => p.roadResistance(speed)),
  };
}

const optionSets: VehiclePhysicsOptions[] = [
  {},
  { automatic: false, tractionControl: false, stabilityControl: false, boostTorqueMultiplier: -2, powerMultiplier: NaN },
  { boostTorqueMultiplier: 1.35, powerMultiplier: 1.08, tractionControl: true },
  { powerMultiplier: -Infinity },
];

const db = await loadVehicleDatabases(vfs);
const ids = [...db.cars.values()].map(({ id }) => id);
for (const id of ids) {
  const config = resolveCarConfig(db, id);
  for (const options of optionSets) await write({ car: id, options: enc(options), setup: enc(describe(config, options)) });
}

/** mulberry32, so the variants are the same on every run. */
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
const next = random(0x5e7_2026);
const pick = (from: number, to: number): number => from + Math.floor(next() * (to - from + 1));
const choose = <T>(items: readonly T[]): T => items[pick(0, items.length - 1)]!;
const chance = (p: number): boolean => next() < p;

const edge = [-0, 0, -1, -0.05, 1e-9, 0.01, 0.1, 0.3, 0.5, 1, 2.5, NaN, 1e6, -1e6];
/** A value for a field: absent (null), an edge value, or the authored value scaled. */
const value = (authored: number | undefined, typical: number): number | null => {
  if (chance(0.15)) return null;
  if (chance(0.4)) return choose(edge);
  return (authored ?? typical) * choose([0, 0.25, 0.5, 0.9, 1, 1.1, 2, -1]);
};
const pairValue = (authored: readonly number[] | undefined, typical: number): number[] | null =>
  chance(0.15) ? null : [value(authored?.[0], typical) ?? typical, value(authored?.[1], typical) ?? typical];

/**
 * The fuzz patch, every key optional; a null value deletes the field:
 *   gears [[index, ratio]], setup {SUSPENSION_NATURAL_LENGTH, SUSPENSION_MOE, SUSPENSION_DAMPING, WHEEL_SPACING,
 *   CAR_GROUND_CLEARANCE, SUSPENSION_MIN_EXTENSION, SUSPENSION_MAX_EXTENSION: pair}, engine {MAX_RPM, TICKOVER_RPM,
 *   FLYWHEEL_MASS, FLYWHEEL_RADIUS, MAX_TURBO_PRESSURE, NUMBER_OF_TURBOS, TORQUE_MODIFIER: number; ASPIRATION_TYPE:
 *   string}, peakPowerRpm number, gearbox {CLUTCH_SPEED, CLUTCH_MAX_POWER, DRIVE_SPLIT: number; DRIVE_TYPE: string},
 *   body {DIMENSIONS: vec3, BUMPER_HEIGHT: pair, MODEL_CD_FACTOR, MODEL_DOWNFORCE_FACTOR: number}, spheres
 *   [[x, y, z, radius]], noMasses true (no point masses and no ballast), car {CAR_APPROXIMATE_TOP_SPEED: number},
 *   tyres [front, rear] each {RADIUS, MASS, ROAD_MAGIC_GRIP_NUMBER, ROLLING_RESISTANCE: number} or null (unchanged),
 *   longitudinalSlip [front, rear] each a table (rows of numbers), "none" (no table) or null (unchanged).
 */
type Patch = Record<string, any>;

function makePatch(config: ResolvedCarConfig): Patch {
  const patch: Patch = {};
  if (chance(0.6)) {
    const gears: [number, number][] = [];
    const count = pick(0, 9);
    for (let i = 0; i < count; i++) {
      gears.push([choose([-1, -0, 0, 1, 2, 3, 4, 5, 6, 7, i, i]), choose([...edge.filter(x => !Number.isNaN(x)), 3.42, 2.1,
        1.45, 1.1, 0.85, 0.7, -3.2, 4.1])]);
    }
    patch.gears = gears;
  }
  if (chance(0.5)) {
    const setup: Patch = {};
    const fields = config.setup.fields as Record<string, readonly number[] | undefined>;
    for (const [name, typical] of [["SUSPENSION_NATURAL_LENGTH", 0.45], ["SUSPENSION_MOE", 35000],
      ["SUSPENSION_DAMPING", 3800], ["WHEEL_SPACING", 0.8], ["CAR_GROUND_CLEARANCE", 0.1],
      ["SUSPENSION_MIN_EXTENSION", 0.25], ["SUSPENSION_MAX_EXTENSION", 0.6]] as const) {
      if (chance(0.4)) setup[name] = pairValue(fields[name], typical);
    }
    patch.setup = setup;
  }
  if (chance(0.5)) {
    const engine: Patch = {};
    const fields = config.engine.fields as Record<string, number | undefined>;
    // MAX_RPM stays finite and below 40,000: the upshift search steps toward it 25 rpm at a time.
    if (chance(0.4)) engine.MAX_RPM = chance(0.2) ? null : choose([-5, 0, 99, 100, 2500, 6000, 7200, 9000, 12000, 39000, NaN]);
    for (const [name, typical] of [["TICKOVER_RPM", 900], ["FLYWHEEL_MASS", 8], ["FLYWHEEL_RADIUS", 0.16],
      ["MAX_TURBO_PRESSURE", 1.2], ["NUMBER_OF_TURBOS", 1], ["TORQUE_MODIFIER", 1]] as const) {
      if (chance(0.3)) engine[name] = value(fields[name], typical);
    }
    if (chance(0.4)) engine.ASPIRATION_TYPE = choose([null, "TURBO", "turbo", "SUPER_CHARGER", "Super_Charger", "NORMAL", ""]);
    patch.engine = engine;
  }
  if (chance(0.25)) patch.peakPowerRpm = choose([0, -0, NaN, 50, 3000, 5500, 6400, 1e5]);
  if (chance(0.5)) {
    const gearbox: Patch = {};
    const fields = config.gearbox.fields as Record<string, number | undefined>;
    for (const [name, typical] of [["CLUTCH_SPEED", 0.2], ["CLUTCH_MAX_POWER", 600], ["DRIVE_SPLIT", 0.5]] as const) {
      if (chance(0.4)) gearbox[name] = value(fields[name], typical);
    }
    if (chance(0.6)) {
      gearbox.DRIVE_TYPE = choose([null, "RWD", "rear_wheels", "FWD", "fwd", "Front_Wheels", "4WD", "awd", "ALL_WHEELS",
        "all_wheelſ", ""]);
    }
    patch.gearbox = gearbox;
  }
  if (chance(0.5)) {
    const body: Patch = {};
    const fields = config.body.fields;
    if (chance(0.4)) {
      body.DIMENSIONS = chance(0.2) ? null
        : [value(fields.DIMENSIONS?.[0], 2) ?? 2, value(fields.DIMENSIONS?.[1], 1.5) ?? 1.5, value(fields.DIMENSIONS?.[2], 4) ?? 4];
    }
    if (chance(0.3)) body.BUMPER_HEIGHT = pairValue(fields.BUMPER_HEIGHT, 0.08);
    if (chance(0.4)) body.MODEL_CD_FACTOR = value(fields.MODEL_CD_FACTOR, 3);
    if (chance(0.4)) body.MODEL_DOWNFORCE_FACTOR = value(fields.MODEL_DOWNFORCE_FACTOR, 1);
    patch.body = body;
  }
  if (chance(0.2)) {
    patch.spheres = Array.from({ length: pick(0, 3) }, () => [choose(edge), choose(edge), choose(edge), choose([-1, -0, 0, 0.3, 1, NaN])]);
  }
  if (chance(0.1)) patch.noMasses = true;
  if (chance(0.4)) patch.car = { CAR_APPROXIMATE_TOP_SPEED: value(config.car.fields.CAR_APPROXIMATE_TOP_SPEED, 150) };
  if (chance(0.4)) {
    patch.tyres = [config.frontTyre, config.rearTyre].map(tyre => {
      if (chance(0.4)) return null;
      const tyrePatch: Patch = {};
      const fields = tyre.fields as Record<string, number | undefined>;
      for (const [name, typical] of [["RADIUS", 0.32], ["MASS", 30], ["ROAD_MAGIC_GRIP_NUMBER", 45],
        ["ROLLING_RESISTANCE", 0.001]] as const) {
        if (chance(0.4)) tyrePatch[name] = value(fields[name], typical);
      }
      return tyrePatch;
    });
  }
  if (chance(0.3)) {
    patch.longitudinalSlip = [0, 1].map(() => chance(0.3) ? null : chance(0.25) ? "none"
      : Array.from({ length: pick(0, 3) }, () => Array.from({ length: pick(0, 6) }, () => choose([...edge, 0.6, 0.95, 1.3]))));
  }
  return patch;
}

/** Sets or deletes (null) each field of `values` on a copy of `fields`. */
function patched<T extends object>(fields: T, values: Patch | undefined): T {
  const out: Record<string, unknown> = { ...(fields as Record<string, unknown>) };
  for (const [key, item] of Object.entries(values ?? {})) {
    if (item === null) delete out[key];
    else out[key] = item;
  }
  return out as T;
}

function applyPatch(config: ResolvedCarConfig, patch: Patch): ResolvedCarConfig {
  const tyre = (index: number) => {
    const record = index === 0 ? config.frontTyre : config.rearTyre;
    const slip = patch.longitudinalSlip?.[index];
    return {
      ...record,
      fields: patched(record.fields, patch.tyres?.[index] ?? undefined),
      longitudinalSlip: slip === undefined || slip === null ? record.longitudinalSlip : slip === "none" ? undefined : slip,
    };
  };
  return {
    ...config,
    car: { ...config.car, fields: patched(config.car.fields, patch.car) },
    body: {
      ...config.body,
      fields: patched(config.body.fields, patch.body),
      masses: patch.noMasses ? [] : config.body.masses,
      collisionSpheres: patch.spheres ? patch.spheres.map(([x, y, z, radius]: number[]) => ({ position: [x, y, z], radius }))
        : config.body.collisionSpheres,
    },
    engine: {
      ...config.engine,
      fields: patched(config.engine.fields, patch.engine),
      peakPowerRpm: patch.peakPowerRpm ?? config.engine.peakPowerRpm,
    },
    gearbox: { ...config.gearbox, fields: patched(config.gearbox.fields, patch.gearbox) },
    frontTyre: tyre(0),
    rearTyre: tyre(1),
    setup: {
      ...config.setup,
      fields: patched(config.setup.fields, patch.setup),
      gearRatios: patch.gears ? patch.gears.map(([index, ratio]: number[]) => ({ index, ratio })) : config.setup.gearRatios,
      ballast: patch.noMasses ? undefined : config.setup.ballast,
    },
  };
}

for (let n = 0; n < 1500; n++) {
  const id = choose(ids);
  const config = resolveCarConfig(db, id);
  const patch = makePatch(config);
  const options = choose(optionSets);
  await write({ car: id, patch: enc(patch), options: enc(options), setup: enc(describe(applyPatch(config, patch), options)) });
}
