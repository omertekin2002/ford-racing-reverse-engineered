// Runs the TypeScript engine's AI driver (engine/src/game/aiDriver.ts), its car limits (aiCarLimits.ts), the car-to-car
// collisions (engine/src/physics/collision.ts) and whole AI races (raceSweep.ts's runSweepTrack, through raceStep.ts)
// for the Rust fr3-physics AI oracle (rust/crates/fr3-physics/tests/ai_oracle.rs) to repeat and compare bit for bit,
// one JSON line per case.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-ai.ts [game-dir] [--sequences N] [--pairs N] [--races]
//     [--sweep-every N] [--finish-every N] [track ...] > oracle-ai.jsonl
//
// Run it with Node 24 or later, as rust-oracle-drive.ts: the vehicle physics uses `**`.
//
// Lines (every number is written as the hex bits of its IEEE 754 double, little-endian words packed as base64 for
// long arrays, so the Rust side reads exactly what TypeScript computed with):
// - {kind: "limits", car, braking, cornering}: measureAiCarLimits for every installed car (null when it could not run).
// - {kind: "pairs", count, lineup, inputs, outputs}: `--pairs` car-to-car contacts (default 4000) between random
//   installed cars on the AI's flat test road, each with a random pose, orientation and velocities close enough for their
//   collision spheres to touch or nearly touch. Inputs are both cars' bodies; outputs the impulse and both bodies after
//   resolveCarCollision.
// - {kind: "steps", count, car, inputs, outputs}: `--steps` cases (default 20,000) of raceStep.ts's helpers with random and
//   exact-threshold inputs: aiControlToDrivingInput, isAiCarBlocked, updateAiFlippedTimer, resolveTrackDifficultyScales
//   and updateAiRecovery on a real body (its speed and up vector set by hand, so it resets onto the road when flipped).
// - {kind: "ai", track, options, frames}: N driver sequences per track (default 2) of 240 frames each. The options are
//   random (difficulty level and perturbed fields, track scales, top speed, pack slot outside [-1, 1] too, mode, car
//   size, car limits, the line's heights, a wrong-length height array, the RACELINE power multiplier). Each frame is
//   the whole AiDriverFrame (a synthetic car moving along the line, sometimes stopped, sliding, uphill, flipped, rolling
//   backwards or off the road; up to seven obstacles around it, some stopped just ahead; catch-up gaps; boost charges)
//   and the step length (0, negative, NaN and long steps too), with an occasional reset(). The output of each frame is
//   the controls and every private of the driver. Most sequences also give the driver an OVERTAKE blocking strength
//   (0, OTMOD's typical values, above 1, below 0 and NaN) and a player car behind it and closing on it, as the last
//   obstacle and the frame's `player`.
// - {kind: "sweep", track, mode, difficulty, laps, seconds, overtake, drafting, result, digests, dumps}: with --races,
//   the engine's own runSweepTrack on every installed track (modes RACING, RACING_BOOST, RACELINE, OVERTAKE and
//   DRAFTING in turn, and EASY, MEDIUM and HARD), 45 s from GO; on every tenth track also a 2-lap race to the finish.
//   Each frame's digest covers the race status (DRAFTING's clock, bar and catches too) and every racer's body, recovery
//   timers, AI state and car-to-car impulse; dumps hold the whole vector every 200 frames and at the end. `--sweep-every
//   N` runs the 45 s race only on every Nth track and `--finish-every N` the race to the finish only on every Nth
//   (default 1 and 10). The 45 s races take the modes in turn over the tracks they run on, and the levels by track, so
//   with any N every mode and level still races (N = 5, which pull requests' CI samples with, is coprime with the three
//   levels). 20 keeps a finish in each of its three modes; pushes to main run every track.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import type { DifficultyLevel, RacingLine } from "../src/formats/databases.js";
import { resolveCarConfig } from "../src/formats/databases.js";
import { measureAiCarLimits } from "../src/game/aiCarLimits.js";
import { AiDriver, catchupPower, sampleRacingLine, type AiDriverOptions, type AiObstacle } from "../src/game/aiDriver.js";
import {
  draftingRules, overtakeRules, type DraftingStatus, type RaceManager, type RaceMode, type RacePhase,
} from "../src/game/raceManager.js";
import { aiControlToDrivingInput, isAiCarBlocked, resolveTrackDifficultyScales, updateAiFlippedTimer, updateAiRecovery } from "../src/game/raceStep.js";
import {
  installedSweepCars, installedSweepTracks, loadSweepTables, loadSweepTrack, runSweepTrack, SWEEP_LINEUP,
  type SweepFrameRacer, type SweepOptions,
} from "../src/game/raceSweep.js";
import { resolveCarCollision } from "../src/physics/collision.js";
import { TrackSpatial } from "../src/physics/trackSpatial.js";
import { VehiclePhysics } from "../src/physics/vehiclePhysics.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const nodeMajor = Number(process.versions.node.split(".")[0]);
if (nodeMajor < 24) throw new Error(`rust-oracle-ai.ts needs Node 24 or later, not ${process.versions.node}`);

const args = process.argv.slice(2);
const flagValue = (name: string, fallback: number) => {
  const at = args.indexOf(name);
  return at >= 0 ? Number(args[at + 1]) : fallback;
};
const races = args.includes("--races");
const sequenceCount = flagValue("--sequences", 2);
const pairCount = flagValue("--pairs", 4000);
const stepCount = flagValue("--steps", 20000);
const sweepEvery = flagValue("--sweep-every", 1);
const finishEvery = flagValue("--finish-every", 10);
if (!(Number.isInteger(sweepEvery) && sweepEvery >= 1 && Number.isInteger(finishEvery) && finishEvery >= 1)) {
  throw new Error(`--sweep-every and --finish-every need whole numbers of at least 1, not ${sweepEvery} and ${finishEvery}`);
}
const valued = new Set(["--sequences", "--pairs", "--steps", "--sweep-every", "--finish-every"]);
const positional = args.filter((arg, i) => !arg.startsWith("--") && !valued.has(args[i - 1] ?? ""));
const root = positional[0] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const only = new Set(positional.slice(1).map(id => id.toUpperCase()));
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};
/** A number array as base64 of its little-endian doubles. */
const pack = (values: readonly number[]): string => Buffer.from(new Float64Array(values).buffer).toString("base64");

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

/** mulberry32, as in rust-oracle-track.ts. */
function random(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function digest(values: readonly number[]): string {
  const view = new DataView(new ArrayBuffer(8));
  let hash = 0x811c9dc5;
  for (const value of values) {
    view.setFloat64(0, value, true);
    for (const word of [view.getUint32(0, true), view.getUint32(4, true)]) {
      hash = Math.imul(hash ^ word, 0x01000193) >>> 0;
    }
  }
  return hash.toString(16).padStart(8, "0");
}

const LEVELS: readonly DifficultyLevel[] = ["EASY", "MEDIUM", "HARD"];
const AI_MODES: readonly RaceMode[] = ["RACING", "RACING_BOOST", "ELIMINATION", "RACELINE", "OVERTAKE"];
const opt = (value: number | null | undefined) => (value === null || value === undefined ? [0, 0] : [1, value]);
const pick = <T>(next: () => number, values: readonly T[]): T => values[Math.floor(next() * values.length)]!;

/** AiDriver's private state, as the Rust driver's `internals()` lists it (NaN for undefined). */
function aiInternals(ai: AiDriver): number[] {
  const p = ai as unknown as Record<string, number | undefined | readonly number[]>;
  const n = (name: string) => (p[name] === undefined ? NaN : p[name] as number);
  return [
    n("laneOffset"), n("laneDeviation"), n("steer"), n("pedal"), n("previousError"), n("blockedTime"), n("stallTime"),
    n("reverseTime"), n("reverseSteer"), n("reverseAttempts"), n("lastU"), n("lastLateralOffset"), n("lastSlip"),
    n("slipRate"), p.crests === undefined ? 0 : 1,
  ];
}

const tables = await loadSweepTables(vfs);
const cars = installedSweepCars(vfs, tables);

// ---- Car limits ----

for (const car of cars) {
  const limits = measureAiCarLimits(resolveCarConfig(tables.vehicles, car));
  await write({ kind: "limits", car, braking: limits ? f64Bits(limits.braking) : null, cornering: limits ? f64Bits(limits.cornering) : null });
}

// ---- Car-to-car contacts ----

/** The same 2 km flat road aiCarLimits.ts measures on. */
const road = new TrackSpatial([], undefined, {
  version: 1, creationDate: "", timestamp: 0, sceneName: "", tolerance: 0, reverse: false,
  length: 6000, edgeModifier: 1, flyingLapStartInterpolant: 0, metadata: {},
  points: [
    { position: [0, 0, -3000], width: 2000, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 0 },
    { position: [0, 0, 3000], width: 2000, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 0 },
  ],
});

/** A random unit quaternion near upright (a yaw, plus a pitch and roll up to ~0.5 rad, sometimes upside down). */
function randomOrientation(next: () => number): [number, number, number, number] {
  const yaw = (next() - 0.5) * 2 * Math.PI;
  const flip = next() < 0.1 ? Math.PI : 0;
  const pitch = (next() - 0.5) * 1;
  const roll = (next() - 0.5) * 1 + flip;
  const cy = Math.cos(yaw / 2), sy = Math.sin(yaw / 2), cp = Math.cos(pitch / 2), sp = Math.sin(pitch / 2);
  const cr = Math.cos(roll / 2), sr = Math.sin(roll / 2);
  return [cy * sp * cr + sy * cp * sr, sy * cp * cr - cy * sp * sr, cy * cp * sr - sy * sp * cr, cy * cp * cr + sy * sp * sr];
}

/** The body vectors of an orientation, as the state stores them (right, up, forward). */
function basis([x, y, z, w]: readonly [number, number, number, number]): number[] {
  return [
    1 - 2 * (y * y + z * z), 2 * (x * y + w * z), 2 * (x * z - w * y),
    2 * (x * y - w * z), 1 - 2 * (x * x + z * z), 2 * (y * z + w * x),
    2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y),
  ];
}

/** One car's body as the pair inputs list it: position, orientation, right, up, forward, linear and angular velocity. */
function bodyVector(car: VehiclePhysics): number[] {
  const s = car.state;
  return [...s.position, ...s.orientation, ...s.right, ...s.up, ...s.forward, ...s.linearVelocity, ...s.angularVelocity];
}

/** The body after a contact: the pose and velocities, the speed and every wheel's world position. */
function bodyAfter(car: VehiclePhysics): number[] {
  const s = car.state;
  return [...s.position, ...s.linearVelocity, ...s.angularVelocity, s.speedMps, ...s.wheels.flatMap(w => w.worldPos)];
}

{
  const next = random(0x0c0ffee5);
  // Any installed car: nine of them have two collision spheres tied for the largest, so a car and its twin in the same
  // pose tie for the deepest contact.
  const lineup = cars.map(id => resolveCarConfig(tables.vehicles, id));
  const inputs: number[] = [];
  const outputs: number[] = [];
  for (let i = 0; i < pairCount; i++) {
    const separation = next() < 0.08 ? 0 : 0.5 + next() * 5.5;
    // Half the coincident cases are two of the same car in the same pose: every sphere centre then coincides with its
    // twin's (the contact normal falls back to the relative velocity, or [1, 0, 0] without one) and many sphere pairs
    // tie for the deepest penetration.
    const twin = separation === 0 && next() < 0.5;
    const ia = Math.floor(next() * lineup.length), ib = twin ? ia : Math.floor(next() * lineup.length);
    const bodies = [ia, ib].map(index => new VehiclePhysics(lineup[index]!, road, { position: [0, 0.6, 0], yaw: 0, automatic: true }));
    const angle = next() * 2 * Math.PI;
    for (const [k, car] of bodies.entries()) {
      const s = car.state;
      s.position = k === 0 ? [0, 0.4 + next() * 0.4, 0] : [Math.sin(angle) * separation, 0.4 + next() * 0.4, Math.cos(angle) * separation];
      s.orientation = randomOrientation(next);
      const b = basis(s.orientation);
      s.right = [b[0]!, b[1]!, b[2]!];
      s.up = [b[3]!, b[4]!, b[5]!];
      s.forward = [b[6]!, b[7]!, b[8]!];
      const speed = next() < 0.1 ? 0 : next() * 60;
      s.linearVelocity = [(next() - 0.5) * speed, (next() - 0.5) * 3, (next() - 0.5) * speed];
      s.angularVelocity = [(next() - 0.5) * 2, (next() - 0.5) * 6, (next() - 0.5) * 2];
    }
    if (twin) {
      const [a, b] = [bodies[0]!.state, bodies[1]!.state];
      b.position = [...a.position];
      b.orientation = [...a.orientation];
      b.right = [...a.right];
      b.up = [...a.up];
      b.forward = [...a.forward];
      // Now and then the twins share a velocity too, so the contact normal falls back to [1, 0, 0].
      if (next() < 0.5) b.linearVelocity = [...a.linearVelocity];
    }
    inputs.push(ia, ib, ...bodyVector(bodies[0]!), ...bodyVector(bodies[1]!));
    const j = resolveCarCollision(bodies[0]!, bodies[1]!);
    outputs.push(j, ...bodyAfter(bodies[0]!), ...bodyAfter(bodies[1]!));
  }
  await write({ kind: "pairs", count: pairCount, lineup: cars, inputs: pack(inputs), outputs: pack(outputs) });
}

// ---- Race-step helpers ----

{
  const next = random(0x5eed5eed);
  const exact = <T>(values: readonly T[], otherwise: () => T) => (next() < 0.5 ? pick(next, values) : otherwise());
  const car = new VehiclePhysics(resolveCarConfig(tables.vehicles, SWEEP_LINEUP[1]), road, { position: [0, 0.6, 0], yaw: 0, automatic: true });
  const inputs: number[] = [];
  const outputs: number[] = [];
  const phases: readonly RacePhase[] = ["INTRO", "COUNTDOWN", "RACING", "FINISHED"];
  for (let i = 0; i < stepCount; i++) {
    const control = {
      throttle: exact([0, 0.25, 1], next), brake: exact([0, 0.1, 0.10000000000000002, 1], next), steer: next() * 2 - 1,
      handbrake: next() < 0.3, boost: next() < 0.3, powerMultiplier: 1, driveDirection: (next() < 0.3 ? -1 : 1) as 1 | -1,
    };
    const gear = pick(next, [-1, 0, 1, 3]);
    const speed = exact([0, 1.5, 2, 2.2, 2.1999999999999997], () => next() * 4);
    const input = aiControlToDrivingInput(control, { gear, speedMps: speed });
    const impulse = exact([0, 50, 50.00000000000001, 49.99999999999999], () => next() * 120);
    const lowSpeed = exact([0, 1, 0.9999999999999999], () => next() * 2);
    const timer = exact([0, 2 - 1 / 60, 1.9833333333333334, 2], () => next() * 2);
    const upY = exact([0.25, 0.24999999999999997, -1, 1], () => next() * 2 - 1);
    const dt = exact([1 / 60, 0, -1, 1 / 30], () => next() * 0.1);
    const flipped = updateAiFlippedTimer(timer, upY, dt);
    const offsets = next() < 0.2 ? undefined : [(next() - 0.5) * 1.4, exact([-0.5, 0.5, -0.6], () => next() - 0.5), next() - 0.5] as [number, number, number];
    const scales = resolveTrackDifficultyScales(offsets);
    // updateAiRecovery on a real body: the speed and up vector set by hand, the phase and timers random.
    const yaw = next();
    car.setPose([0, 0.6, 0], yaw);
    car.state.speedMps = speed;
    car.state.up = [0, upY, 0];
    const racer = { physics: car, lowSpeedTimer: lowSpeed, flippedTimer: timer };
    const phase = pick(next, phases);
    const phaseElapsed = exact([1, 1.0000000000000002, 0], () => next() * 3);
    const reset = updateAiRecovery(racer, dt, phase, phaseElapsed);
    inputs.push(
      control.throttle, control.brake, control.steer, Number(control.handbrake), Number(control.boost), control.driveDirection,
      gear, speed, impulse, lowSpeed, timer, upY, dt, ...(offsets ? [1, ...offsets] : [0, 0, 0, 0]), yaw, phases.indexOf(phase),
      phaseElapsed,
    );
    outputs.push(
      input.throttle, input.brake, input.steer, Number(input.handbrake), Number(input.boost), Number(input.isAnalogSteer),
      Number(isAiCarBlocked(impulse, speed, lowSpeed)), flipped.timer, Number(flipped.shouldReset), ...scales,
      Number(reset), racer.lowSpeedTimer, racer.flippedTimer, ...car.state.position,
    );
  }
  await write({ kind: "steps", count: stepCount, car: SWEEP_LINEUP[1], inputs: pack(inputs), outputs: pack(outputs) });
}

// ---- AI driver sequences ----

interface SyntheticCar { u: number; lat: number; speed: number; yaw: number; pitch: number; slip: number; mode: number; timer: number }

const optionNumbers = (o: AiDriverOptions, levelIndex: number, heightsMode: number): number[] => {
  const d = o.difficulty;
  return [
    levelIndex, d.DIFFICULTY_LINE_VARIATION, d.DIFFICULTY_OVERTAKE_CLEARANCE, d.CATCHUP_ADDITIONAL_POWER,
    d.CATCHUP_SUBTRACTIVE_POWER, d.CATCHUP_RANGE_AHEAD, d.CATCHUP_RANGE_BEHIND, d.CATCHUP_START_FADEOUT,
    d.CATCHUP_STOP_FADEOUT, d.CATCHUP_PACK_SPREAD, d.CAR_BASE_DIFFICULTY_LEVEL, d.CAR_DIFFICULTY_LEVEL_SPREAD,
    ...(o.trackScales ? [1, ...o.trackScales] : [0, 0, 0, 0]), ...opt(o.maxSpeed), ...opt(o.packSlot),
    o.mode === undefined ? -1 : AI_MODES.indexOf(o.mode), ...opt(o.halfWidth), ...opt(o.halfLength),
    ...(o.carLimits ? [1, o.carLimits.braking, o.carLimits.cornering] : [0, 0, 0]), heightsMode,
    ...opt(o.powerMultiplier), ...opt(o.overtakeBlock),
  ];
};

async function runSequences(track: string, line: RacingLine, spatial: TrackSpatial, trackIndex: number): Promise<void> {
  for (let s = 0; s < sequenceCount; s++) {
    const next = random((0x9e3779b9 ^ (trackIndex * 7919 + s * 104729)) >>> 0);
    const levelIndex = Math.floor(next() * 3);
    const base = { ...tables.game.difficulty[LEVELS[levelIndex]!] };
    // Perturb a few fields now and then: negative clearances and spreads, a zero range.
    if (next() < 0.2) base.DIFFICULTY_OVERTAKE_CLEARANCE = (next() - 0.3) * 3;
    if (next() < 0.2) base.CATCHUP_PACK_SPREAD = (next() - 0.3) * 40;
    if (next() < 0.1) base.CATCHUP_RANGE_AHEAD = 0;
    if (next() < 0.2) base.DIFFICULTY_LINE_VARIATION = next() * 6;
    const heightsMode = Math.floor(next() * 4);
    const heights = heightsMode === 1 ? spatial.lineHeights()
      : heightsMode === 2 ? line.points.map((_, i) => Math.sin(i * 0.37) * 8 + (next() < 0.01 ? NaN : 0))
      : heightsMode === 3 ? [1, 2, 3] : undefined;
    const options: AiDriverOptions = {
      difficulty: base,
      ...(next() < 0.7 ? { trackScales: [0.5 + next(), 0.5 + next(), 0.5 + next()] as [number, number, number] } : {}),
      ...(next() < 0.5 ? { maxSpeed: 20 + next() * 70 } : {}),
      ...(next() < 0.8 ? { packSlot: (next() - 0.5) * 3 } : {}),
      ...(next() < 0.8 ? { mode: pick(next, AI_MODES) } : {}),
      ...(next() < 0.5 ? { halfWidth: 0.6 + next() * 1.2 } : {}),
      ...(next() < 0.5 ? { halfLength: 1.5 + next() * 2 } : {}),
      ...(next() < 0.7 ? { carLimits: { braking: 4 + next() * 14, cornering: 5 + next() * 12 } } : {}),
      ...(heights ? { lineHeights: heights } : {}),
      ...(next() < 0.5 ? { powerMultiplier: pick(next, [1, 1.25, 0.9, 2]) } : {}),
    };
    // OVERTAKE blocking: OTMOD's 0, its typical values, above 1 and below 0, and NaN; mostly in OVERTAKE, where it acts.
    if (next() < 0.6) {
      const block = pick(next, [0, 1, 0.5, 1.4, -1, -0.3, 0.1, NaN, next() * 4 - 1.5]);
      Object.assign(options, { overtakeBlock: block, ...(next() < 0.75 ? { mode: "OVERTAKE" } : {}) });
    }
    const ai = new AiDriver(line, options);
    // The player: a car mostly behind this one and closing on it, now and then level or ahead, as one of the obstacles.
    const player = next() < 0.75
      ? { du: -(4 + next() * 40) / line.length, lateralOffset: (next() - 0.5) * 8, speed: 0, locked: next() < 0.2 }
      : undefined;
    const car: SyntheticCar = { u: next(), lat: (next() - 0.5) * 6, speed: next() * 30, yaw: 0, pitch: 0, slip: 0, mode: 0, timer: 0 };
    const obstacles: (AiObstacle & { du: number; rate: number; locked: boolean })[] = [];
    const frames: number[] = [];
    const outputs: number[] = [];
    for (let f = 0; f < 240; f++) {
      const r = next();
      const dt = r < 0.01 ? NaN : r < 0.02 ? -1 / 60 : r < 0.04 ? 0 : r < 0.06 ? 0.4 : r < 0.3 ? 1 / 30
        : r < 0.45 ? 0.005 + next() * 0.045 : 1 / 60;
      const step = Number.isFinite(dt) ? Math.max(0, dt) : 0;
      // The car's behaviour changes now and then: drive (0), stop dead (1), slide (2), roll backwards (3), climb (4).
      if (car.timer <= 0) {
        car.mode = pick(next, [0, 0, 0, 1, 1, 2, 3, 4, 5]);
        car.timer = 20 + Math.floor(next() * 80) + (car.mode === 5 ? 150 : 0);
      }
      car.timer--;
      // Mode 5 parks the car dead on the line's centre, pointing along it: the exact ties of the passing lanes and the
      // centred reverse-out.
      if (car.mode === 1 || car.mode === 5) car.speed = next() < 0.5 || car.mode === 5 ? 0 : next() * 1.6;
      else car.speed = Math.max(0, Math.min(80, car.speed + (next() - 0.4) * 3));
      const direction = car.mode === 3 ? -1 : 1;
      if (car.mode !== 1 || next() < 0.2) car.u = car.u + direction * car.speed * step / line.length + (next() < 0.01 ? (next() - 0.5) * 0.2 : 0);
      car.lat = car.mode === 5 ? 0 : Math.max(-20, Math.min(20, car.lat + (next() - 0.5) * 0.9));
      car.yaw = car.mode === 5 ? 0 : car.yaw * 0.9 + (next() - 0.5) * (car.mode === 2 ? 0.6 : 0.08);
      car.pitch = car.mode === 4 ? 0.1 + next() * 0.3 : (next() - 0.5) * 0.12;
      car.slip = car.mode === 2 ? (next() - 0.5) * 1.6 : (next() - 0.5) * 0.06;
      const sample = sampleRacingLine(line, car.u, car.lat, false);
      const fw = sample.forward;
      const fl = Math.hypot(fw[0], fw[2]) || 1;
      const heading = Math.atan2(fw[0], fw[2]) + car.yaw + (car.mode === 3 && next() < 0.5 ? Math.PI : 0);
      const cp = Math.cos(car.pitch);
      const forward = next() < 0.01 ? [0, 1, 0] : [Math.sin(heading) * cp, Math.sin(car.pitch), Math.cos(heading) * cp];
      const travel = heading + car.slip;
      const vs = car.speed * direction;
      const velocity = [Math.sin(travel) * vs, (next() - 0.5) * 2, Math.cos(travel) * vs];
      const jitter = car.mode === 5 ? 0 : 1;
      const position = [sample.position[0] + (next() - 0.5) * 0.5 * fl * jitter, sample.position[1], sample.position[2] + (next() - 0.5) * 0.5 * jitter];
      // Traffic: up to seven cars around, drifting at their own rate; some park just ahead in this car's lane.
      if (next() < 0.05 && obstacles.length < 7) {
        const ahead = next() < 0.5;
        obstacles.push({
          u: car.u, du: ahead ? (2 + next() * 30) / line.length : (next() - 0.5) * 300 / line.length,
          lateralOffset: ahead && next() < 0.6 ? car.lat + (next() - 0.5) : (next() - 0.5) * 16,
          ...(next() < 0.9 ? { speed: ahead && next() < 0.5 ? pick(next, [0, 1.5, 1.5, next() * 1.4]) : next() * 60 } : {}),
          ...(next() < 0.3 ? { halfWidth: 0.6 + next() * 1.4 } : {}),
          ...(next() < 0.3 ? { halfLength: 1.5 + next() * 2.5 } : {}),
          rate: next() < 0.4 ? 0 : (next() - 0.3) * 40,
          // A locked obstacle sits exactly in this car's lane, every frame.
          locked: next() < 0.25,
        });
      }
      // Now and then a second car exactly level with one already there, in another lane or the same: a tie for the
      // nearest car to pass.
      if (next() < 0.03 && obstacles.length > 0 && obstacles.length < 7) {
        const twin = obstacles[Math.floor(next() * obstacles.length)]!;
        obstacles.push({ ...twin, lateralOffset: next() < 0.5 ? twin.lateralOffset : (next() - 0.5) * 16, locked: false });
      }
      if (next() < 0.03 && obstacles.length > 0) obstacles.splice(Math.floor(next() * obstacles.length), 1);
      for (const o of obstacles) {
        o.du += (o.rate - car.speed) * step / line.length;
        const moving = o as { u: number; lateralOffset: number };
        moving.u = car.u + o.du;
        moving.lateralOffset = o.locked ? car.lat : o.lateralOffset + (next() - 0.5) * 0.3;
      }
      if (player) {
        player.speed = Math.max(0, car.speed + (next() - 0.3) * 8);
        player.du += (player.speed - car.speed) * step / line.length;
        // Past the rival or dropped far back: start the approach again from behind.
        if (player.du * line.length > 15 || player.du * line.length < -70) player.du = -(4 + next() * 40) / line.length;
        player.lateralOffset = player.locked ? car.lat : Math.max(-12, Math.min(12, player.lateralOffset + (next() - 0.5) * 0.6));
      }
      const playerObstacle = player
        ? { u: car.u + player.du, lateralOffset: player.lateralOffset, ...(next() < 0.9 ? { speed: player.speed } : {}) }
        : undefined;
      const reset = next() < 0.005;
      const telemetry = {
        position, forward, speed: car.mode === 3 && next() < 0.3 ? -car.speed : car.speed,
        ...(next() < 0.15 ? { grip: 4 + next() * 10 } : {}),
        ...(next() < 0.15 ? { brakingDeceleration: 4 + next() * 12 } : {}),
        blocked: next() < (car.mode === 1 ? 0.6 : 0.02),
        ...(next() < 0.9 ? { velocity } : {}),
      };
      const frame = {
        car: telemetry as never,
        track: { u: car.u, lateralOffset: car.lat },
        obstacles: [
          ...obstacles.map(({ u, lateralOffset, speed, halfWidth, halfLength }): AiObstacle => ({
            u, lateralOffset, ...(speed === undefined ? {} : { speed }), ...(halfWidth === undefined ? {} : { halfWidth }),
            ...(halfLength === undefined ? {} : { halfLength }),
          })),
          ...(playerObstacle ? [playerObstacle] : []),
        ],
        ...(next() < 0.7 ? { referenceGap: (next() - 0.5) * 400 } : {}),
        ...(next() < 0.6 ? { boostCharges: Math.floor(next() * 3) } : {}),
        ...(next() < 0.5 ? { boostActive: next() < 0.3 } : {}),
        ...(playerObstacle ? { player: playerObstacle } : {}),
      };
      const t = telemetry as { grip?: number; brakingDeceleration?: number; velocity?: number[]; speed: number; blocked: boolean };
      frames.push(
        dt, Number(reset), ...position, ...forward, t.speed, ...opt(t.grip), ...opt(t.brakingDeceleration), Number(t.blocked),
        ...(t.velocity ? [1, ...t.velocity] : [0, 0, 0, 0]), frame.track.u, frame.track.lateralOffset,
        ...opt(frame.referenceGap), ...opt(frame.boostCharges),
        frame.boostActive === undefined ? -1 : Number(frame.boostActive), frame.obstacles.length,
        ...frame.obstacles.flatMap(o => [o.u, o.lateralOffset, ...opt(o.speed), ...opt(o.halfWidth), ...opt(o.halfLength)]),
        // The player is the last obstacle when there is one.
        playerObstacle ? frame.obstacles.length - 1 : -1,
      );
      if (reset) ai.reset();
      const control = ai.update(dt, frame);
      outputs.push(
        control.throttle, control.brake, control.steer, Number(control.handbrake), Number(control.boost),
        control.powerMultiplier, control.driveDirection, ...aiInternals(ai),
        // catchupPower on its own, with this frame's gap and the options' pack slot (unclamped).
        catchupPower(options.difficulty, frame.referenceGap ?? 0, options.packSlot ?? 0),
      );
    }
    await write({
      kind: "ai", track, options: pack(optionNumbers(options, levelIndex, heightsMode)),
      heights: heightsMode === 2 ? pack(heights!) : null, frames: pack(frames), outputs: pack(outputs),
    });
  }
}

// ---- Whole AI races (--races) ----

const SWEEP_MODES = ["RACING", "RACING_BOOST", "RACELINE", "OVERTAKE", "DRAFTING"] as const;

/** DRAFTING's status as numbers, as rust-oracle-race-rules.ts's `draftingVector` writes it, ids as their car number. */
function draftingVector(d: DraftingStatus): number[] {
  const slot = (id: string) => Number(id.slice(4));
  return [
    d.timeLimit, d.timeLeft, d.caught, d.rivals, d.result === null ? 0 : d.result === "WON" ? 1 : 2,
    ...(d.target ? [slot(d.target.id), d.target.power, Number(d.target.following)] : [-1, 0, 0]),
    ...d.catches.flatMap(c => [slot(c.id), c.time]),
  ];
}

/** The race status and every racer, as numbers: what each sweep frame's digest covers. */
function sweepVector(race: RaceManager, racers: readonly SweepFrameRacer[], carImpulse: readonly number[]): number[] {
  const values = [["INTRO", "COUNTDOWN", "RACING", "FINISHED"].indexOf(race.phase), race.phaseElapsed, race.elapsedRaceTime];
  for (const s of race.standings) {
    values.push(Number(s.id.slice(4)), s.place, s.progress, s.lap, s.completedLaps, s.lapTime, ...opt(s.finishTime), s.boostCharges);
  }
  const overtake = race.overtake;
  if (overtake) values.push(overtake.timeLeft, overtake.overtakes, overtake.recycles);
  const drafting = race.drafting;
  if (drafting) values.push(...draftingVector(drafting));
  racers.forEach((r, i) => {
    const s = r.physics.state;
    values.push(
      ...s.position, ...s.orientation, ...s.linearVelocity, ...s.angularVelocity, s.speedMps, s.gear, s.rpm, s.boostCharges,
      Number(s.boostActive), s.lastImpactImpulse, r.lowSpeedTimer, r.flippedTimer, r.physics.rolloverResets, carImpulse[i]!,
      ...aiInternals(r.ai),
    );
  });
  return values;
}

/** A sweep result as numbers, for the Rust test to compare bit for bit. */
function resultVector(result: ReturnType<typeof runSweepTrack>): number[] {
  const values: number[] = [];
  for (const car of result.cars) {
    values.push(car.distance, car.wrongWaySeconds, car.reversingSeconds, car.flipResets, Number(car.nan), car.spinOuts.length);
    for (const spin of car.spinOuts) values.push(spin.time, ["car", "wall", "both"].indexOf(spin.contact ?? ""), Number(spin.afterContact));
  }
  const o = result.overtake;
  values.push(...(o ? [1, o.timeLimit, o.required, o.overtakes, Number(o.reached), o.timeLeft, o.recycles] : [0]));
  const d = result.drafting;
  if (d) values.push(1, d.timeLimit, d.aiPower, d.caught, d.rivals, Number(d.won), d.raceTime, d.timeLeft);
  return values;
}

async function runSweep(
  track: string, loaded: Awaited<ReturnType<typeof loadSweepTrack>>, mode: (typeof SWEEP_MODES)[number],
  difficulty: DifficultyLevel, laps: number | undefined, seconds: number,
): Promise<void> {
  let rules = null;
  const group = resolveCarConfig(tables.vehicles, SWEEP_LINEUP[0]).car.fields.TIME_CAR_GROUP_TYPE;
  // DRAFTING's numbers, as runSweepTrack looks them up; the Rust test looks them up too and compares.
  const drafting = mode === "DRAFTING"
    ? draftingRules(tables.drafting, track, group, difficulty, tables.game.difficulty[difficulty])
    : null;
  if (mode === "OVERTAKE") {
    try {
      rules = overtakeRules(tables.overtake, track, group, difficulty);
    } catch {
      mode = "RACING";
    }
  }
  const digests: string[] = [];
  const dumps: [number, string][] = [];
  let last: number[] = [];
  let frames = 0;
  const options: SweepOptions = {
    mode, difficulty, seconds, ...(laps === undefined ? {} : { laps }),
    onFrame: (frame, race, racers, carImpulse) => {
      last = sweepVector(race, racers, carImpulse);
      digests.push(digest(last));
      if (frame % 200 === 0) dumps.push([frame, pack(last)]);
      frames = frame + 1;
    },
  };
  const result = runSweepTrack(loaded, tables, options);
  dumps.push([frames - 1, pack(last)]);
  const record = tables.tracks.get(track.toLowerCase());
  await write({
    kind: "sweep", track, mode, difficulty, laps: laps ?? 99, seconds,
    trackOffsets: record ? record.difficulty[difficulty].map(f64Bits) : null,
    overtake: rules ? [rules.timeLimit, rules.required, rules.startSpacing, rules.raceSpacing, rules.aiMod].map(f64Bits) : null,
    drafting: drafting ? [drafting.timeLimit, drafting.aiPower].map(f64Bits) : null,
    result, resultBits: pack(resultVector(result)), digests, dumps,
  });
}

const tracks = installedSweepTracks(vfs, tables).filter(id => only.size === 0 || only.has(id));
for (const [trackIndex, id] of tracks.entries()) {
  const loaded = await loadSweepTrack(vfs, tables, id);
  await runSequences(id, loaded.line, loaded.spatial, trackIndex);
  if (races) {
    if (trackIndex % sweepEvery === 0) {
      const mode = SWEEP_MODES[Math.floor(trackIndex / sweepEvery) % SWEEP_MODES.length]!;
      await runSweep(id, loaded, mode, LEVELS[trackIndex % 3]!, undefined, 45);
    }
    if (trackIndex % finishEvery === 0) {
      await runSweep(id, loaded, SWEEP_MODES[(trackIndex / finishEvery) % 3]!, "MEDIUM", 2, 900);
    }
  }
}
