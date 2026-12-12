// The per-frame race-step pieces that `FordRacing3App.stepRace` runs for every car, shared with the headless race
// sweep (engine/scripts/race-sweep.ts) so the sweep measures exactly what the browser build drives.

import type { RacingLine, ResolvedCarConfig } from "../formats/databases";
import type { DrivingInput } from "../input/inputManager";
import { resolveCarCollision } from "../physics/collision";
import type { TrackProgress, TrackSpatial } from "../physics/trackSpatial";
import type { VehiclePhysics } from "../physics/vehiclePhysics";
import type { AiDriver, AiObstacle, CarControlOutput, TrackProgressSample } from "./aiDriver";
import type { OvertakeRecycle, RacePhase } from "./raceManager";
import { clamp, type Vec3 } from "../math/mat4";

export const EMPTY_DRIVING: DrivingInput = {
  throttle: 0, brake: 0, steer: 0, handbrake: false, boost: false,
  gearUpPressed: false, gearDownPressed: false, cameraNextPressed: false,
  lookBack: false, pausePressed: false, resetPressed: false, isAnalogSteer: false,
};

/** Translate AI driving output into VehiclePhysics inputs, honoring driveDirection without tripping auto-reverse when braking. */
export function aiControlToDrivingInput(
  control: CarControlOutput,
  state: { readonly gear: number; readonly speedMps: number },
): DrivingInput {
  if (control.driveDirection < 0) {
    return {
      ...EMPTY_DRIVING,
      throttle: 0,
      brake: control.throttle,
      steer: control.steer,
      handbrake: false,
      boost: false,
      isAnalogSteer: true,
    };
  }
  if (state.gear < 0 && control.throttle === 0 && control.brake > 0) {
    return {
      ...EMPTY_DRIVING,
      throttle: 0.25,
      brake: 0,
      steer: control.steer,
      handbrake: true,
      boost: false,
      isAnalogSteer: true,
    };
  }
  const holdStopped = state.gear >= 0 && state.speedMps < 2.2 && control.brake > 0.1 && control.throttle === 0;
  return {
    ...EMPTY_DRIVING,
    throttle: control.throttle,
    brake: control.brake,
    steer: control.steer,
    handbrake: control.handbrake || holdStopped,
    boost: control.boost,
    isAnalogSteer: true,
  };
}

/** TRACKS.DAT stores signed difficulty offsets around 0 (e.g. [0, -0.04, -0.15]); convert to positive AI multipliers. */
export function resolveTrackDifficultyScales(
  offsets?: readonly [number, number, number],
): [number, number, number] {
  if (!offsets) return [1, 1, 1];
  return [
    clamp(1 + offsets[0], 0.5, 1.5),
    clamp(1 + offsets[1], 0.5, 1.5),
    clamp(1 + offsets[2], 0.5, 1.5),
  ];
}

export const AI_BLOCKED_IMPULSE_THRESHOLD = 50;
export const AI_FLIPPED_UP_THRESHOLD = 0.25;
export const AI_FLIPPED_RESET_SECONDS = 2.0;

/** Detect when an AI car is pinned against a barrier/car or stalled at low speed. */
export function isAiCarBlocked(
  lastImpactImpulse: number,
  speedMps: number,
  lowSpeedContactSeconds = 0,
): boolean {
  return (lastImpactImpulse > AI_BLOCKED_IMPULSE_THRESHOLD && speedMps < 2.0)
    || (lowSpeedContactSeconds >= 1.0 && speedMps < 1.5);
}

/** Track how long an AI car has been overturned (`up[1] < 0.25`) and trigger upright recovery after 2s. */
export function updateAiFlippedTimer(
  currentTimer: number,
  upY: number,
  dt: number,
): { timer: number; shouldReset: boolean } {
  if (upY < AI_FLIPPED_UP_THRESHOLD) {
    const next = currentTimer + Math.max(0, dt);
    if (next >= AI_FLIPPED_RESET_SECONDS) return { timer: 0, shouldReset: true };
    return { timer: next, shouldReset: false };
  }
  return { timer: 0, shouldReset: false };
}

/** A racer as the race step sees it: its body plus the AI recovery timers the app keeps per car. */
export interface RaceStepRacer {
  readonly physics: VehiclePhysics;
  lowSpeedTimer: number;
  flippedTimer: number;
}

/** A car's place on the racing line, with its speed: what AiDriver reads about every car. */
export interface RacerTrackSample extends TrackProgressSample {
  readonly speed: number;
}

/** `progress.lateralOffset` signed along the racing line's own lateral axis (the spatial corridor's may be flipped). */
export function lineLateralOffset(line: RacingLine, progress: TrackProgress): number {
  const point = line.points[progress.segmentIndex];
  if (!point) return progress.lateralOffset;
  const align = point.lateral[0] * progress.right[0] + point.lateral[2] * progress.right[2];
  return align < 0 ? -progress.lateralOffset : progress.lateralOffset;
}

/** Every racer's line progress, lateral offset and speed at the start of the frame. */
export function sampleRacers(spatial: TrackSpatial, line: RacingLine, racers: readonly RaceStepRacer[]): RacerTrackSample[] {
  return racers.map(r => {
    const progress = spatial.queryTransientProgress(r.physics.state.position[0], r.physics.state.position[2]);
    return { u: progress.interpolant, lateralOffset: lineLateralOffset(line, progress), speed: r.physics.state.speedMps };
  });
}

/**
 * The racers still in the race. A car an ELIMINATION cut knocked out leaves it: it is no longer stepped, collided
 * with, rendered or seen as traffic by the AI. The player's car stays (the race has ended for it, and the camera and
 * the results hold still follow it).
 */
export function racersStillRacing<T extends { readonly id: string; readonly isPlayer?: boolean }>(
  racers: readonly T[], race: { isEliminated(id: string): boolean },
): T[] {
  return racers.filter(racer => racer.isPlayer === true || !race.isEliminated(racer.id));
}

/** The other racers as AiDriver obstacles for racer `self`. */
export function aiObstaclesFor(samples: readonly RacerTrackSample[], self: number): AiObstacle[] {
  return samples
    .filter((_, index) => index !== self)
    .map(other => ({ u: other.u, lateralOffset: other.lateralOffset, speed: other.speed }));
}

/**
 * `aiObstaclesFor` into a reused array, holding the samples themselves (they carry exactly the fields the copies did).
 * Only for a synchronous `AiDriver.update`, which copies what it needs and keeps no reference to the frame.
 */
function aiObstaclesInto(samples: readonly RacerTrackSample[], self: number, out: AiObstacle[]): AiObstacle[] {
  let count = 0;
  for (let i = 0; i < samples.length; i++) if (i !== self) out[count++] = samples[i]!;
  out.length = count;
  return out;
}
const obstacleScratch: AiObstacle[] = [];

/**
 * Upright recovery and the low-speed contact timer of an AI-driven car, run before its AI reads the car.
 * Returns true when the car was flipped for too long and has been reset onto the track.
 */
export function updateAiRecovery(racer: RaceStepRacer, dt: number, phase: RacePhase, phaseElapsed: number): boolean {
  const state = racer.physics.state;
  const flipped = updateAiFlippedTimer(racer.flippedTimer, state.up[1], dt);
  racer.flippedTimer = flipped.timer;
  if (flipped.shouldReset) {
    racer.physics.resetToTrack();
    racer.lowSpeedTimer = 0;
  }
  if (phase === "RACING" && phaseElapsed > 1.0 && state.speedMps < 1.5) {
    racer.lowSpeedTimer += dt;
  } else if (state.speedMps >= 2.0) {
    racer.lowSpeedTimer = 0;
  }
  return flipped.shouldReset;
}

/**
 * One AiDriver update for `racer`, from the frame's samples of every car. `player` is the player's index in `samples`
 * (if it is racing): every other car sees it as the player, which an OVERTAKE rival blocks (`overtakeBlock`).
 */
export function driveAiRacer(
  ai: AiDriver, racer: RaceStepRacer, dt: number, samples: readonly RacerTrackSample[], self: number,
  referenceGap: number | undefined, player?: number,
): CarControlOutput {
  const state = racer.physics.state;
  const sample = samples[self]!;
  const playerSample = player === undefined || player === self ? undefined : samples[player];
  return ai.update(dt, {
    car: {
      position: state.position,
      forward: state.forward,
      rotation: state.orientation,
      speed: state.speedMps,
      blocked: isAiCarBlocked(state.lastImpactImpulse, state.speedMps, racer.lowSpeedTimer),
      velocity: state.linearVelocity,
    },
    track: { u: sample.u, lateralOffset: sample.lateralOffset },
    obstacles: aiObstaclesInto(samples, self, obstacleScratch),
    referenceGap,
    boostCharges: state.boostCharges,
    boostActive: state.boostActive,
    ...(playerSample === undefined ? {} : { player: playerSample }),
  });
}

/** Resolve every pair of cars once, after all of them stepped; `onImpact` sees each pair's impulse. */
export function resolveRacerCollisions(
  racers: readonly RaceStepRacer[], onImpact?: (a: number, b: number, impulse: number) => void,
): void {
  for (let a = 0; a < racers.length; a++) {
    for (let b = a + 1; b < racers.length; b++) {
      const impulse = resolveCarCollision(racers[a]!.physics, racers[b]!.physics);
      onImpact?.(a, b, impulse);
    }
  }
}

const MPH_TO_MPS = 0.44704;

/** OVERTAKE: the car's CARDATA `CAR_APPROXIMATE_TOP_SPEED` in m/s, the fastest it is recycled at (none if unauthored). */
export function overtakeTopSpeed(config: Pick<ResolvedCarConfig, "car">): number | undefined {
  const mph = config.car.fields.CAR_APPROXIMATE_TOP_SPEED ?? 0;
  return mph > 0 ? mph * MPH_TO_MPS : undefined;
}

/**
 * OVERTAKE: put a recycled rival's body where `RaceManager` moved it, rolling at the speed it chose (the car it was
 * placed ahead of, capped at its own `topSpeed`), with its AI and recovery timers starting afresh.
 */
export function applyOvertakeRecycle(
  racer: RaceStepRacer & { readonly ai?: Pick<AiDriver, "reset"> }, recycle: OvertakeRecycle,
): void {
  // The same 5 cm lift a grid slot gets, so the wheels settle onto the road instead of starting inside it.
  const [x, y, z] = recycle.position;
  racer.physics.placeRolling([x, y + 0.05, z], recycle.yaw, recycle.speed);
  racer.ai?.reset();
  racer.lowSpeedTimer = 0;
  racer.flippedTimer = 0;
}

/** AI pedal while held on the grid before GO: revs up against the brakes, as the countdown shows. */
export const AI_GRID_HOLD_THROTTLE = 0.45;

/** The input of a car held on the grid before the race can move. */
export function gridHoldInput(throttle: number): DrivingInput {
  return { ...EMPTY_DRIVING, throttle, brake: 1, handbrake: true };
}

/** Put a car back on its grid slot after a held step, so it cannot creep before GO. */
export function holdOnGrid(physics: VehiclePhysics, slot: { readonly position: Readonly<Vec3>; readonly forward: Readonly<Vec3> }): void {
  physics.setPose([slot.position[0], slot.position[1] + 0.05, slot.position[2]], Math.atan2(slot.forward[0], slot.forward[2]));
}
