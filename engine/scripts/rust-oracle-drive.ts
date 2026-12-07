// Drives the TypeScript engine's VehiclePhysics (engine/src/physics/vehiclePhysics.ts) over scripted inputs on test
// planes, for the Rust fr3-physics drive oracle (rust/crates/fr3-physics/tests/drive_oracle.rs) to replay frame by
// frame and compare, one JSON line per run.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-drive.ts [game-dir] [--full] [car ...] > oracle-drive.jsonl
//
// Run it with Node 24 or later, as rust-oracle-physics.ts: the tyre and drag code uses `**`.
//
// Every installed car (or the named ones) runs each scenario below: a track (a plane, its slope, surface and an
// optional wall, built with the same arithmetic as fr3-physics's PlaneTrack), the VehiclePhysics options, a start pose
// (optionally rolling), then a schedule of frames, each a step length and a DrivingInput. After each frame the script
// records the car's state (see stateVector: the public state, each wheel and the private fields the step carries over),
// as a 32-bit FNV-1a digest of its bits, and the whole vector every 50th frame and at the last one (every frame with
// --full). Numbers are written as the hex bits of their little-endian IEEE 754 encoding.
//
// A line is {car, scenario, track, options, start, kicks, frames, digests, dumps}: frames are [dt, throttle, brake, steer,
// flags] with flags bit 0 handbrake, 1 boost, 2 gearUpPressed, 3 gearDownPressed, 4 resetPressed, 5 isAnalogSteer;
// dumps are [frame, vector] pairs. A car whose constructor throws gets {car, scenario, threw}.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { loadVehicleDatabases, resolveCarConfig } from "../src/formats/databases.js";
import type { DrivingInput } from "../src/input/inputManager.js";
import type { BarrierContact, GroundHit, TrackSpatial, WorldSphere } from "../src/physics/trackSpatial.js";
import { VehiclePhysics, type VehiclePhysicsOptions } from "../src/physics/vehiclePhysics.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const nodeMajor = Number(process.versions.node.split(".")[0]);
if (nodeMajor < 24) throw new Error(`rust-oracle-drive.ts needs Node 24 or later, not ${process.versions.node}`);

const args = process.argv.slice(2);
const full = args.includes("--full");
const positional = args.filter(arg => arg !== "--full");
const root = positional[0] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const only = new Set(positional.slice(1).map(id => id.toLowerCase()));
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

interface Surface {
  FRICTION?: number;
  DRAG?: number;
  VALID_RACING_SURFACE?: boolean;
}

interface PlaneSpec {
  height: number;
  slopeX: number;
  slopeZ: number;
  surfaceName: string;
  surface?: Surface;
  wallX?: number;
}

/** fr3-physics's PlaneTrack as a TrackSpatial stub: the same plane, normal, wall and reset point. */
function planeTrack(spec: PlaneSpec): TrackSpatial {
  const length = Math.hypot(-spec.slopeX, 1, -spec.slopeZ);
  const normal = [-spec.slopeX / length, 1 / length, -spec.slopeZ / length];
  const heightAt = (x: number, z: number) => spec.height + spec.slopeX * x + spec.slopeZ * z;
  const into = (x: number, z: number, out: GroundHit): GroundHit => {
    out.hit = true;
    out.height = heightAt(x, z);
    out.normal[0] = normal[0]!;
    out.normal[1] = normal[1]!;
    out.normal[2] = normal[2]!;
    out.surfaceName = spec.surfaceName;
    out.surface = spec.surface as GroundHit["surface"];
    return out;
  };
  const track = {
    queryGroundBelowInto: (x: number, _top: number, z: number, out: GroundHit) => into(x, z, out),
    queryGroundBelowAt: (point: readonly number[], out: GroundHit) => into(point[0]!, point[2]!, out),
    queryGroundInto: (x: number, _y: number, z: number, out: GroundHit) => into(x, z, out),
    queryGround: (x: number, _y: number, z: number) =>
      into(x, z, { hit: false, height: 0, normal: [0, 1, 0], surfaceName: "", surface: undefined }),
    queryBarrierContacts: (spheres: readonly WorldSphere[]): BarrierContact[] => {
      const contacts: BarrierContact[] = [];
      if (spec.wallX === undefined) return contacts;
      spheres.forEach(({ center, radius }, sphereIndex) => {
        const penetration = center[0] + radius - spec.wallX!;
        if (penetration > 0) {
          contacts.push({ sphereIndex, point: [spec.wallX!, center[1], center[2]], normal: [-1, 0, 0], penetration });
        }
      });
      return contacts;
    },
    queryProgress: (x: number, z: number) => ({ point: [x, heightAt(x, z), z], forward: [0, 0, 1] }),
  };
  return track as unknown as TrackSpatial;
}

interface Frame {
  dt: number;
  input: DrivingInput;
}

interface Scenario {
  name: string;
  track: PlaneSpec;
  options: VehiclePhysicsOptions;
  position: [number, number, number];
  yaw: number;
  /** placeRolling's speed, when the car starts rolling. */
  rolling?: number;
  /** Frames before which the car is kicked: an upward impulse of 4 m/s times its mass, 1 m right of its centre of mass. */
  kicks?: number[];
  frames: number;
  input(frame: number): Partial<DrivingInput>;
}

const tarmac: Surface = { FRICTION: 1, DRAG: 0.001, VALID_RACING_SURFACE: true };
const gravel: Surface = { FRICTION: 0.7, DRAG: 1.2, VALID_RACING_SURFACE: false };
/** Step lengths cycled through: mostly 60 Hz, with frames that take 1, 2, 4 and 6 substeps. */
const stepLengths = [1 / 60, 1 / 60, 1 / 60, 1 / 30, 1 / 144, 0.05, 1 / 60, 1 / 90];
/** A deterministic steering sweep in [-1, 1]. */
const sweep = (frame: number) => ((frame * 37) % 21 - 10) / 10;

const scenarios: Scenario[] = [
  {
    // Launch, top-gear acceleration, a stop, an analog slalom and a handbrake turn on flat tarmac.
    name: "tarmac-launch",
    track: { height: 0, slopeX: 0, slopeZ: 0, surfaceName: "TARMAC_TEST", surface: tarmac },
    options: {},
    position: [0, 0.5, 0],
    yaw: 0,
    frames: 560,
    input: frame => frame < 240 ? { throttle: 1 }
      : frame < 300 ? { brake: 1 }
      : frame < 480 ? { throttle: 0.7, steer: sweep(frame) * 0.6, isAnalogSteer: true }
      : { handbrake: frame >= 500 && frame < 520, steer: 1, isAnalogSteer: true, throttle: frame >= 520 ? 0.5 : 0 },
  },
  {
    // Off-road surface with digital steering, boosts, manual shifts on the automatic box, a stop into reverse, a
    // reverse launch, back to drive, and a reset to the track.
    name: "gravel-mixed",
    track: { height: 1.25, slopeX: 0, slopeZ: 0, surfaceName: "GRAVEL_TEST", surface: gravel },
    options: { boostTorqueMultiplier: 1.35 },
    position: [3, 1.8, -20],
    yaw: 0.4,
    frames: 640,
    input: frame => ({
      throttle: frame < 300 ? 1 : frame < 540 ? 0 : 1,
      brake: frame >= 300 && frame < 540 ? 1 : 0,
      steer: frame < 300 ? [0, 1, 0, -1][Math.floor(frame / 45) % 4]! : 0,
      boost: (frame >= 60 && frame < 66) || (frame >= 200 && frame < 206),
      gearUpPressed: frame === 100,
      gearDownPressed: frame === 140,
      resetPressed: frame === 600,
    }),
  },
  {
    // A 12% grade with the manual box and no stability aid: a hill start, upshifts, then steering into a wall.
    name: "hill-wall",
    track: { height: 0, slopeX: 0, slopeZ: 0.12, surfaceName: "TARMAC_TEST", surface: tarmac, wallX: 5 },
    options: { automatic: false, stabilityControl: false },
    position: [0, 0.5, 0],
    yaw: 0,
    frames: 540,
    input: frame => ({
      throttle: 1,
      gearUpPressed: frame > 0 && frame % 90 === 0,
      steer: frame >= 200 ? -0.5 : 0,
      isAnalogSteer: true,
    }),
  },
  {
    // Dropped rolling at 45 m/s with no aids and a power boost, then full-lock swerves with the handbrake and boost:
    // airborne wheels, landings, slides and rollovers.
    name: "rolling-swerve",
    track: { height: -2, slopeX: 0.03, slopeZ: 0, surfaceName: "", surface: undefined },
    options: { tractionControl: false, stabilityControl: false, powerMultiplier: 1.08, boostTorqueMultiplier: 2 },
    position: [0, -0.5, 0],
    yaw: -0.3,
    rolling: 45,
    frames: 600,
    input: frame => ({
      throttle: frame % 120 < 90 ? 1 : 0,
      brake: frame % 120 >= 100 ? 0.6 : 0,
      steer: frame < 30 ? 0 : (Math.floor(frame / 40) % 2 ? 1 : -1),
      handbrake: frame % 80 >= 60,
      boost: frame === 200 || frame === 201,
      isAnalogSteer: frame % 160 < 80,
    }),
  },
  {
    // Kicked into roll-overs while rolling at 20 m/s on flat tarmac: tumbling, landing upside down and the auto-righting
    // after a second inverted.
    name: "kicked-roll",
    track: { height: 0, slopeX: 0, slopeZ: 0, surfaceName: "TARMAC_TEST", surface: tarmac },
    options: {},
    position: [0, 0.3, 0],
    yaw: 1.2,
    rolling: 20,
    kicks: [0, 200, 400],
    frames: 560,
    input: frame => ({ throttle: frame % 200 > 120 ? 1 : 0, steer: frame % 200 > 150 ? 0.4 : 0, isAnalogSteer: true }),
  },
  {
    // Across a 42° side slope (the steepest a body probe rests on is 45°): slides, roll-overs and the auto-righting.
    name: "side-slope-roll",
    track: { height: 0, slopeX: 0.9, slopeZ: 0, surfaceName: "TARMAC_TEST", surface: tarmac },
    options: { stabilityControl: false },
    position: [0, 0.8, 0],
    yaw: 0,
    frames: 600,
    input: frame => ({ throttle: frame % 200 < 150 ? 1 : 0, steer: frame % 100 < 50 ? 1 : -1, isAnalogSteer: true }),
  },
];

/** The state the Rust test compares after each frame; the order is the test's. */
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

/** FNV-1a over each value's low then high 32-bit word. */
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

const db = await loadVehicleDatabases(vfs);
const ids = [...db.cars.values()].map(({ id }) => id).filter(id => only.size === 0 || only.has(id.toLowerCase()));
for (const id of ids) {
  const config = resolveCarConfig(db, id);
  for (const scenario of scenarios) {
    const track = planeTrack(scenario.track);
    let car: VehiclePhysics;
    try {
      car = new VehiclePhysics(config, track, { ...scenario.options, position: scenario.position, yaw: scenario.yaw });
    } catch (error) {
      await write({ car: id, scenario: scenario.name, threw: error instanceof Error ? error.message : String(error) });
      continue;
    }
    if (scenario.rolling !== undefined) car.placeRolling(scenario.position, scenario.yaw, scenario.rolling);
    const frames: Frame[] = [];
    for (let frame = 0; frame < scenario.frames; frame++) {
      frames.push({ dt: stepLengths[frame % stepLengths.length]!, input: frameInput(scenario.input(frame)) });
    }
    const digests: string[] = [];
    const dumps: [number, string[]][] = [[-1, stateVector(car).map(f64Bits)]];
    frames.forEach(({ dt, input }, frame) => {
      if (scenario.kicks?.includes(frame)) {
        const center = car.centerOfMassWorld, right = car.state.right;
        car.applyImpulse([0, car.massProperties.mass * 4, 0],
          [center[0] + right[0], center[1] + right[1], center[2] + right[2]]);
      }
      car.step(dt, input);
      const values = stateVector(car);
      digests.push(digest(values));
      if (full || frame % 50 === 0 || frame === frames.length - 1) dumps.push([frame, values.map(f64Bits)]);
    });
    const { track: spec } = scenario;
    await write({
      car: id,
      scenario: scenario.name,
      track: {
        height: f64Bits(spec.height), slopeX: f64Bits(spec.slopeX), slopeZ: f64Bits(spec.slopeZ),
        surfaceName: spec.surfaceName,
        surface: spec.surface && {
          friction: spec.surface.FRICTION === undefined ? null : f64Bits(spec.surface.FRICTION),
          drag: spec.surface.DRAG === undefined ? null : f64Bits(spec.surface.DRAG),
          validRacingSurface: spec.surface.VALID_RACING_SURFACE ?? null,
        },
        wallX: spec.wallX === undefined ? null : f64Bits(spec.wallX),
      },
      options: Object.fromEntries(Object.entries(scenario.options)
        .map(([key, value]) => [key, typeof value === "number" ? f64Bits(value) : value])),
      start: {
        position: scenario.position.map(f64Bits), yaw: f64Bits(scenario.yaw),
        rolling: scenario.rolling === undefined ? null : f64Bits(scenario.rolling),
      },
      kicks: scenario.kicks ?? [],
      frames: frames.map(({ dt, input }) => [f64Bits(dt), f64Bits(input.throttle), f64Bits(input.brake),
        f64Bits(input.steer), flags(input)]),
      digests,
      dumps,
    });
  }
}
