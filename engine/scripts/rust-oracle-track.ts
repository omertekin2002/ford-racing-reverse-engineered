// Queries and drives the TypeScript engine's TrackSpatial (engine/src/physics/trackSpatial.ts) on every installed track,
// for the Rust fr3-physics track oracle (rust/crates/fr3-physics/tests/track_oracle.rs) to repeat and compare bit for
// bit, one JSON line per track and per drive.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-track.ts [game-dir] [--queries N] [--drives] [--drive-every N] [track ...] > oracle-track.jsonl
//
// Run it with Node 24 or later, as rust-oracle-drive.ts: the vehicle physics uses `**`.
//
// Each track is built as FordRacing3App.loadRace builds it (loadSweepTrack: the parsed XBX model, the 3dobjdb scene,
// the racing line, SURFACE.DAT and the track's DEFAULT_TRACK_SURFACE). A {kind: "track"} line carries the track's
// line heights, triangle and barrier counts, and N queries (default 400) at deterministic points around the racing
// line (on the road, past its edges, above, below and far away, plus NaN and huge coordinates). Each query is
// [x, y, z, hint, radius] and its results: queryGroundBelowInto(x, y, z), queryGroundInto(x, y, z),
// queryProgress(x, z) and queryProgress(x, z, hint), and queryBarrierContacts for three spheres around the point (every
// eighth query's spanning several grid cells).
//
// With --drives, a {kind: "drive"} line per track drives one car (cycling through raceSweep's lineup) from where
// `new VehiclePhysics` puts it without a position (the racing line's start) for one lap or at most `maxFrames`, with a
// pure-pursuit driver that steers at a point ahead on the racing line, lifts for corners, runs wide into the barriers
// for 120 of every 900 frames, and presses reset after three seconds stuck. Frames, digests and dumps are as in
// rust-oracle-drive.ts, with the car's queryProgress (interpolant, segment, lateral offset, point) and the lap
// progress summed with trackProgressDelta appended to each state vector. Numbers are the hex bits of their
// little-endian IEEE 754 encoding. `--drive-every N` drives only on every Nth track (default 1); the cars still cycle
// through the whole lineup. Pull requests' CI drives every fifth track; pushes to main drive every track.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { resolveCarConfig } from "../src/formats/databases.js";
import { trackProgressDelta } from "../src/game/aiDriver.js";
import { installedSweepTracks, loadSweepTables, loadSweepTrack, SWEEP_LINEUP } from "../src/game/raceSweep.js";
import type { DrivingInput } from "../src/input/inputManager.js";
import type { BarrierContact, GroundHit, TrackProgress, TrackSpatial } from "../src/physics/trackSpatial.js";
import { VehiclePhysics } from "../src/physics/vehiclePhysics.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const nodeMajor = Number(process.versions.node.split(".")[0]);
if (nodeMajor < 24) throw new Error(`rust-oracle-track.ts needs Node 24 or later, not ${process.versions.node}`);

const args = process.argv.slice(2);
const drives = args.includes("--drives");
const queriesAt = args.indexOf("--queries");
const queryCount = queriesAt >= 0 ? Number(args[queriesAt + 1]) : 400;
const driveEveryAt = args.indexOf("--drive-every");
const driveEvery = driveEveryAt >= 0 ? Number(args[driveEveryAt + 1]) : 1;
if (!(Number.isInteger(driveEvery) && driveEvery >= 1)) {
  throw new Error(`--drive-every needs a whole number of at least 1, not ${driveEvery}`);
}
const valueAt = new Set([queriesAt, driveEveryAt].filter(at => at >= 0).map(at => at + 1));
const positional = args.filter((arg, i) => !arg.startsWith("--") && !valueAt.has(i));
const root = positional[0] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const only = new Set(positional.slice(1).map(id => id.toUpperCase()));
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

/** A deterministic generator (mulberry32), so every run writes the same queries. */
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

const groundValues = (hit: GroundHit) =>
  [Number(hit.hit), hit.height, ...hit.normal, hit.surfaceName === "" ? 0 : 1, hit.surface?.FRICTION ?? -1];
const progressValues = (p: TrackProgress) => [p.interpolant, p.segmentIndex, p.distanceAlongTrack, p.lateralOffset,
  p.halfWidth, ...p.point, ...p.forward, ...p.right, p.curvatureRadius];
const contactValues = (contacts: BarrierContact[]) =>
  contacts.flatMap(c => [c.sphereIndex, ...c.point, ...c.normal, c.penetration]);

function queryPoints(spatial: TrackSpatial, heights: number[], seed: number): number[][] {
  const line = spatial.racingLine.points;
  const next = random(seed);
  const points: number[][] = [];
  for (let i = 0; i < queryCount; i++) {
    const k = Math.floor(next() * line.length);
    const point = line[k]!;
    const height = heights[k]!;
    const kind = i % 10;
    let x: number, y: number, z: number;
    if (kind < 7) {
      // Around the line: on the road, at its edges and past them, from below the road to well above it.
      const lateral = (next() * 2 - 1) * (point.width * 0.9 + 12);
      const along = (next() * 2 - 1) * 6;
      x = point.position[0] + point.lateral[0] * lateral + point.forward[0] * along;
      z = point.position[2] + point.lateral[2] * lateral + point.forward[2] * along;
      y = height + (next() * 2 - 1) * (kind < 5 ? 1.5 : 25);
    } else if (kind < 9) {
      // Anywhere near the track, up to 200 m out.
      x = point.position[0] + (next() * 2 - 1) * 200;
      z = point.position[2] + (next() * 2 - 1) * 200;
      y = height + (next() * 2 - 1) * 60;
    } else {
      const odd = [NaN, Infinity, -1e12, 1e15, 0.5, -0];
      x = i % 20 === 9 ? odd[Math.floor(next() * odd.length)]! : point.position[0];
      z = i % 20 === 19 ? odd[Math.floor(next() * odd.length)]! : point.position[2];
      y = height + 0.2;
    }
    const hint = next() < 0.5 ? NaN : Math.floor(next() * (line.length + 4)) - 2 + (next() < 0.2 ? 0.7 : 0);
    // Mostly car-sized spheres; every eighth one spans several grid cells, so contacts come from many segments.
    const radius = i % 8 === 3 ? 20 + next() * 60 : 0.3 + next() * 2.5;
    points.push([x, y, z, hint, radius]);
  }
  return points;
}

/** The racing-line point index `distance` metres of chord ahead of `index`, and the heading change on the way. */
function ahead(line: TrackSpatial["racingLine"], index: number, distance: number): { index: number; turn: number } {
  const points = line.points;
  let i = index, travelled = 0, turn = 0;
  while (travelled < distance && travelled < line.length) {
    const a = points[i % points.length]!, b = points[(i + 1) % points.length]!;
    travelled += Math.hypot(b.position[0] - a.position[0], b.position[2] - a.position[2]);
    const dot = a.forward[0] * b.forward[0] + a.forward[2] * b.forward[2];
    turn += Math.acos(Math.max(-1, Math.min(1, dot / (Math.hypot(a.forward[0], a.forward[2]) * Math.hypot(b.forward[0], b.forward[2]) || 1))));
    i++;
  }
  return { index: i % points.length, turn };
}

/** The car state the Rust test compares, as in rust-oracle-drive.ts. */
function stateVector(car: VehiclePhysics): number[] {
  const s = car.state;
  const p = car as unknown as Record<string, any>;
  const values = [...s.position, ...s.orientation, ...s.forward, ...s.right, ...s.up, ...s.linearVelocity,
    ...s.angularVelocity, s.speedMps, s.speedMph, s.speedKph, s.rpm, s.inductionPressure, s.turboSpeed, s.gear,
    s.throttle, s.brake, s.steerAngleRad, Number(s.handbrake), s.boostCharges, s.boostTimer, Number(s.boostActive),
    s.lastImpactImpulse, car.rolloverResets];
  for (const w of s.wheels) {
    values.push(...w.worldPos, w.compression, w.steerAngle, w.spinAngle, w.angularVel, w.slipRatio, w.slipAngle,
      Number(w.grounded), w.surfaceName === "" ? 0 : 1);
  }
  values.push(p.autoShiftTimer, p.clutch, p.shiftRemaining, p.handbrakeAmount, p.launchGrip, p.hillHold,
    Number(p.boostHeld), p.fuel, p.fuelOutput, p.enginePhase, p.engineLoad, p.flippedTime);
  for (const runtime of p.wheelRuntime as { length: number; extensionSpeed: number; lateralForce: number }[]) {
    values.push(runtime.length, runtime.extensionSpeed, runtime.lateralForce);
  }
  return values;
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

function frameInput(partial: Partial<DrivingInput>): DrivingInput {
  return {
    throttle: 0, brake: 0, steer: 0, handbrake: false, boost: false, gearUpPressed: false, gearDownPressed: false,
    cameraNextPressed: false, lookBack: false, pausePressed: false, resetPressed: false, isAnalogSteer: false,
    ...partial,
  };
}

const flags = (input: DrivingInput) => Number(input.handbrake) | Number(input.boost) << 1
  | Number(input.gearUpPressed) << 2 | Number(input.gearDownPressed) << 3 | Number(input.resetPressed) << 4
  | Number(input.isAnalogSteer) << 5;

const stepLengths = [1 / 60, 1 / 60, 1 / 60, 1 / 30, 1 / 144, 0.05, 1 / 60, 1 / 90];
const maxFrames = 15000;

const tables = await loadSweepTables(vfs);
const tracks = installedSweepTracks(vfs, tables).filter(id => only.size === 0 || only.has(id));
let driveIndex = 0;
for (const [trackIndex, id] of tracks.entries()) {
  const { spatial, line, record } = await loadSweepTrack(vfs, tables, id);
  const heights = spatial.lineHeights();
  const internals = spatial as unknown as Record<string, any>;
  const points = queryPoints(spatial, heights, 0x9e3779b9 ^ trackIndex);
  const queries = points.map(([x, y, z, hint, radius]) => {
    const r = radius!;
    const spheres = [
      { center: [x!, y!, z!] as const, radius: r },
      { center: [x! + 1.1, y!, z! - 0.7] as const, radius: r * 0.5 },
      { center: [x! - 2.3, y! + 0.4, z! + 1.9] as const, radius: r * 1.4 },
    ];
    const blank = (): GroundHit => ({ hit: false, height: 0, normal: [0, 1, 0], surfaceName: "", surface: undefined });
    const values = [
      ...groundValues(spatial.queryGroundBelowInto(x!, y!, z!, blank())),
      ...groundValues(spatial.queryGroundInto(x!, y!, z!, blank())),
      ...progressValues(spatial.queryProgress(x!, z!)),
      ...progressValues(spatial.queryProgress(x!, z!, Number.isNaN(hint) ? undefined : hint)),
    ];
    const contacts = spatial.queryBarrierContacts(spheres);
    return [[x, y, z, hint, radius].map(n => f64Bits(n!)), values.map(f64Bits), contactValues(contacts).map(f64Bits)];
  });
  await write({
    kind: "track",
    track: id,
    defaultSurface: record?.DEFAULT_TRACK_SURFACE ?? "",
    length: f64Bits(internals.length),
    cellSize: f64Bits(internals.cellSize),
    // The ground grid is typed arrays now (buildGroundGrid): one surface entry per indexed triangle.
    triangles: (internals.groundSurfaces as Uint16Array).length,
    barriers: (internals.barriers.ids as Map<unknown, number>).size,
    lineHeights: heights.map(f64Bits),
    queries,
  });

  if (!drives || trackIndex % driveEvery !== 0) continue;
  const carId = SWEEP_LINEUP[driveIndex++ % SWEEP_LINEUP.length]!;
  const config = resolveCarConfig(tables.vehicles, carId);
  const car = new VehiclePhysics(config, spatial, {});
  const frames: { dt: number; input: DrivingInput }[] = [];
  const digests: string[] = [];
  const extra = (progress: TrackProgress, laps: number) =>
    [progress.interpolant, progress.segmentIndex, progress.lateralOffset, ...progress.point, laps];
  let progress = spatial.queryProgress(car.state.position[0], car.state.position[2]);
  let laps = 0, previousU = progress.interpolant, stuck = 0, lastReset = -1000;
  const dumps: [number, string[]][] = [[-1, [...stateVector(car), ...extra(progress, laps)].map(f64Bits)]];
  for (let frame = 0; frame < maxFrames && laps < 1; frame++) {
    const dt = stepLengths[frame % stepLengths.length]!;
    const s = car.state;
    const speed = s.speedMps;
    const target = ahead(line, progress.segmentIndex, 12 + speed * 0.7);
    const corner = ahead(line, progress.segmentIndex, 30 + speed * 1.6);
    const point = line.points[target.index]!;
    // For two of every fifteen seconds' worth of frames, aim well past the road's edge, into the barriers.
    const wide = frame % 900 >= 600 && frame % 900 < 720 ? point.width * 1.5 + 4 : 0;
    const tx = point.position[0] + point.lateral[0] * wide - s.position[0];
    const tz = point.position[2] + point.lateral[2] * wide - s.position[2];
    let error = Math.atan2(tx, tz) - Math.atan2(s.forward[0], s.forward[2]);
    error -= Math.round(error / (2 * Math.PI)) * 2 * Math.PI;
    const targetSpeed = Math.max(14, 75 - 55 * corner.turn);
    stuck = speed < 1.5 ? stuck + dt : 0;
    const reset = stuck > 3 && frame - lastReset > 300;
    if (reset) {
      lastReset = frame;
      stuck = 0;
    }
    const input = frameInput({
      throttle: speed < targetSpeed ? 1 : 0.2,
      brake: speed > targetSpeed + 6 ? 1 : 0,
      steer: Math.max(-1, Math.min(1, 1.8 * error)),
      isAnalogSteer: true,
      handbrake: corner.turn > 1.4 && speed > 30,
      resetPressed: reset,
    });
    frames.push({ dt, input });
    car.step(dt, input);
    progress = spatial.queryProgress(car.state.position[0], car.state.position[2]);
    laps += trackProgressDelta(previousU, progress.interpolant);
    previousU = progress.interpolant;
    const values = [...stateVector(car), ...extra(progress, laps)];
    digests.push(digest(values));
    if (frame % 50 === 0) dumps.push([frame, values.map(f64Bits)]);
  }
  dumps.push([frames.length - 1, [...stateVector(car), ...extra(progress, laps)].map(f64Bits)]);
  await write({
    kind: "drive",
    track: id,
    car: carId,
    laps: f64Bits(laps),
    frames: frames.map(({ dt, input }) => [f64Bits(dt), f64Bits(input.throttle), f64Bits(input.brake),
      f64Bits(input.steer), flags(input)]),
    digests,
    dumps,
  });
}
