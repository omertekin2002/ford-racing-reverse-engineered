// What a car can really do under braking and in a corner, measured by driving it through the same VehiclePhysics the
// race uses: a straight-line stop and a skidpad run on a flat, featureless road. AiDriver plans braking points and
// corner speeds with these instead of assuming every car stops and corners alike.

import type { ResolvedCarConfig } from "../formats/databases";
import { TrackSpatial } from "../physics/trackSpatial";
import { VehiclePhysics } from "../physics/vehiclePhysics";
import { EMPTY_DRIVING } from "./raceStep";
import { hypot2 } from "../math/hypot";
import { PRECOMPUTED_AI_CAR_LIMITS } from "./aiCarLimitsTable";

export interface AiCarLimits {
  /** Average deceleration (m/s²) of a full pedal stop from `BRAKE_FROM_MPS` to `BRAKE_TO_MPS`. */
  readonly braking: number;
  /** Peak lateral acceleration (m/s²) on the skidpad run. */
  readonly cornering: number;
}

const dt = 1 / 60;
/** The stop: full throttle up to BRAKE_ENTRY_MPS, then full brake; timed from BRAKE_FROM_MPS down to BRAKE_TO_MPS. */
const BRAKE_ENTRY_MPS = 28;
const BRAKE_FROM_MPS = 25;
const BRAKE_TO_MPS = 12;
/** The skidpad: full throttle up to SKIDPAD_MPS, then hold it while the steering ramps to full lock over SKIDPAD_RAMP_SECONDS. */
const SKIDPAD_MPS = 16;
const SKIDPAD_RAMP_SECONDS = 4;
/** Give up on a phase that has not finished in this long (a car too slow to reach the entry speed). */
const PHASE_LIMIT_SECONDS = 30;

const ROAD_HALF_LENGTH = 3000;
let flatRoad: TrackSpatial | undefined;
/** A straight, level, 2 km-wide road with no geometry: nothing but the tyres and the default surface. */
function road(): TrackSpatial {
  return flatRoad ??= new TrackSpatial([], undefined, {
    version: 1, creationDate: "", timestamp: 0, sceneName: "", tolerance: 0, reverse: false,
    length: 2 * ROAD_HALF_LENGTH, edgeModifier: 1, flyingLapStartInterpolant: 0, metadata: {},
    points: [
      { position: [0, 0, -ROAD_HALF_LENGTH], width: 2000, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 0 },
      { position: [0, 0, ROAD_HALF_LENGTH], width: 2000, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 0 },
    ],
  });
}

function startCar(config: ResolvedCarConfig): VehiclePhysics {
  return new VehiclePhysics(config, road(), { position: [0, 0.5, 50 - ROAD_HALF_LENGTH], yaw: 0, automatic: true });
}

/** Full-pedal stop deceleration, or undefined when the car cannot reach the entry speed. */
function measureBraking(config: ResolvedCarConfig): number | undefined {
  const car = startCar(config);
  let braking = false, from: number | undefined;
  for (let time = 0; time < 2 * PHASE_LIMIT_SECONDS; time += dt) {
    const speed = car.state.speedMps;
    if (!braking) {
      if (time > PHASE_LIMIT_SECONDS) return undefined;
      braking = speed >= BRAKE_ENTRY_MPS;
    }
    car.step(dt, braking ? { ...EMPTY_DRIVING, brake: 1 } : { ...EMPTY_DRIVING, throttle: 1 });
    if (!braking) continue;
    const after = car.state.speedMps;
    if (from === undefined && after <= BRAKE_FROM_MPS) from = time;
    if (from !== undefined && after <= BRAKE_TO_MPS) return (BRAKE_FROM_MPS - BRAKE_TO_MPS) / Math.max(dt, time - from);
  }
  return undefined;
}

/** Peak lateral acceleration while the steering winds on at a held speed, or undefined if the car never gets there. */
function measureCornering(config: ResolvedCarConfig): number | undefined {
  const car = startCar(config);
  let steer = 0, peak = 0, reached = false;
  for (let time = 0; time < PHASE_LIMIT_SECONDS + SKIDPAD_RAMP_SECONDS; time += dt) {
    const speed = car.state.speedMps;
    if (!reached && time > PHASE_LIMIT_SECONDS) return undefined;
    reached ||= speed >= SKIDPAD_MPS;
    if (reached) steer = Math.min(1, steer + dt / SKIDPAD_RAMP_SECONDS);
    const error = SKIDPAD_MPS - speed;
    car.step(dt, {
      ...EMPTY_DRIVING, throttle: reached ? Math.max(0, Math.min(1, 0.5 + error / 2)) : 1,
      brake: error < -1 ? Math.min(1, -error / 5) : 0, steer, isAnalogSteer: true,
    });
    if (!reached) continue;
    const v = car.state.linearVelocity;
    const horizontal = hypot2(v[0], v[2]);
    if (horizontal > SKIDPAD_MPS * 0.6) peak = Math.max(peak, Math.abs(horizontal * car.state.angularVelocity[1]));
    if (steer >= 1) break;
  }
  return reached && peak > 0 ? peak : undefined;
}

/**
 * A 53-bit digest of everything the runs read: the whole resolved car (physics only reads the config and the flat road).
 * A precomputed entry is used only when its digest matches, so edited or different car data is measured afresh.
 */
export function aiCarConfigDigest(config: ResolvedCarConfig): string {
  const text = JSON.stringify(config);
  let h1 = 0xdeadbeef, h2 = 0x41c6ce57;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 2654435761);
    h2 = Math.imul(h2 ^ c, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(16).padStart(14, "0");
}

/** Drive the two runs now, ignoring the cache and the precomputed table. */
export function runAiCarLimits(config: ResolvedCarConfig): AiCarLimits | undefined {
  const braking = measureBraking(config), cornering = measureCornering(config);
  return braking !== undefined && cornering !== undefined && Number.isFinite(braking) && Number.isFinite(cornering)
    ? { braking, cornering } : undefined;
}

/** The precomputed result for this exact car data: limits, null (the runs did not finish), or undefined (no entry). */
function precomputed(key: string, config: ResolvedCarConfig): AiCarLimits | null | undefined {
  const entry = PRECOMPUTED_AI_CAR_LIMITS[key];
  if (!entry || entry[0] !== aiCarConfigDigest(config)) return undefined;
  return entry.length === 3 ? { braking: entry[1], cornering: entry[2] } : null;
}

const cache = new Map<string, AiCarLimits | null>();

/**
 * The car's measured braking and cornering limits, or undefined when it could not finish the runs (the AI then keeps
 * its default assumptions). Deterministic, and cached per car id: every racer of the same car shares one measurement.
 * The shipped cars' results are precomputed (`aiCarLimitsTable.ts`, `npm run ai-car-limits`), so a race load only drives
 * the runs for a car whose data differs from the table's.
 */
export function measureAiCarLimits(config: ResolvedCarConfig): AiCarLimits | undefined {
  const key = config.car.id.toUpperCase();
  let limits = cache.get(key);
  if (limits === undefined) {
    limits = precomputed(key, config);
    if (limits === undefined) limits = runAiCarLimits(config) ?? null;
    cache.set(key, limits);
  }
  return limits ?? undefined;
}
