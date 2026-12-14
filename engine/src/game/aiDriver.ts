import type { GameSettings, DifficultyLevel, RacingLine } from "../formats/databases";
import type { DrivingInput } from "../input/inputManager";
import { clamp, lerp, wrapAngle, type Quat, type Vec3 } from "../math/mat4";
import { hypot2 } from "../math/hypot";

export interface CarTelemetryView {
  readonly position: Readonly<Vec3>;
  readonly forward: Readonly<Vec3>;
  readonly rotation?: Readonly<Quat>;
  /** Speed magnitude in meters per second. */
  readonly speed: number;
  /** Surface-adjusted lateral acceleration capacity in m/s². */
  readonly grip?: number;
  readonly brakingDeceleration?: number;
  readonly blocked?: boolean;
  /** World velocity in m/s; when present the driver catches slides (heading off the direction of travel). */
  readonly velocity?: Readonly<Vec3>;
}

export interface TrackProgressSample {
  /** Wrapped progress along the line, independent of the start/finish location. */
  readonly u: number;
  /** Signed meters along the line's lateral axis, relative to its center. */
  readonly lateralOffset: number;
}

export interface CarControlOutput extends Pick<DrivingInput, "throttle" | "brake" | "steer" | "handbrake" | "boost"> {
  readonly powerMultiplier: number;
  /** Apply the pedals in this gear direction. */
  readonly driveDirection: 1 | -1;
}

export interface AiObstacle extends TrackProgressSample {
  readonly speed?: number;
  readonly halfWidth?: number;
  readonly halfLength?: number;
}

export interface AiDriverFrame {
  readonly car: CarTelemetryView;
  readonly track: TrackProgressSample;
  readonly obstacles?: readonly AiObstacle[];
  /** Signed gap to the reference racer in meters, positive when ahead. */
  readonly referenceGap?: number;
  readonly boostCharges?: number;
  readonly boostActive?: boolean;
  /**
   * The player's car (also one of `obstacles`), for an OVERTAKE rival with `overtakeBlock` to defend its place against.
   * Left out for the player's own car.
   */
  readonly player?: AiObstacle;
}

export type GameDataDifficulty = GameSettings["difficulty"][DifficultyLevel];

export interface AiDriverOptions {
  readonly difficulty: GameDataDifficulty;
  /** Resolved track grip, top-speed and braking scales, in that order. */
  readonly trackScales?: readonly [number, number, number];
  readonly maxSpeed?: number;
  /** Stable position within the pack, in [-1, 1]. */
  readonly packSlot?: number;
  readonly mode?: "RACING" | "RACING_BOOST" | "ELIMINATION" | "RACELINE" | "OVERTAKE" | "DRAFTING";
  readonly halfWidth?: number;
  readonly halfLength?: number;
  /**
   * The car's own braking and cornering limits on a nominal road (`measureAiCarLimits`). Without them the AI plans as
   * if every car could stop at 8 m/s² and corner at 9 m/s².
   */
  readonly carLimits?: { readonly braking: number; readonly cornering: number };
  /**
   * The ground height under each racing-line point (`TrackSpatial.lineHeights`). With it the AI plans corner speeds
   * with the grip a car has left over a crest; without it every point counts as flat.
   */
  readonly lineHeights?: readonly number[];
  /**
   * The car's own `VehiclePhysics` power multiplier (RACELINE's AI boost, `aiPowerMultiplier`). Above 1 the AI damps the
   * rate at which a slide grows or unwinds (`boostedSlipDamping`); at 1 (the default) it drives exactly as without it.
   */
  readonly powerMultiplier?: number;
  /**
   * OVERTAKE only: how hard this rival blocks the player (`OTMOD.DAT`'s value for the track and the player's car group).
   * 0 or unset blocks nothing, 1 is full strength, above 1 blocks fully over more of the approach, and below 0 moves the
   * rival out of the player's way. See `overtakeBlockLane`.
   */
  readonly overtakeBlock?: number;
}

/** Forward track progress (m/s) above which a slow AI car counts as advancing rather than stalled. */
const stallProgressRate = 0.25;
/** Forward-vector rise (sine of pitch, ~5.7°) above which an AI car counts as facing uphill. */
const climbingSlope = 0.1;
/** Stall patience for an uphill car inside its lane that is not advancing (e.g. briefly sliding on a loose grid). */
const climbingStallSeconds = 6;
/** Uphill feed-forward: throttle per unit grade (sine of pitch) added to the AI pedal, and its upper bound. */
const uphillPedalGain = 2.5;
const uphillPedalMax = 0.6;
/** Braking deceleration (m/s²) and lateral grip (m/s²) the AI plans with for a car it knows nothing about, and the most
 * it plans with for any car. */
const defaultPlannedDeceleration = 8;
const defaultPlannedGrip = 9;
/**
 * Shares of a car's measured limits the AI plans braking points and corner speeds with. The pedal is proportional to
 * the speed error and only reaches full brake 6 m/s over the target, so a braking curve planned at the car's full
 * deceleration is followed late and the car reaches the corner too fast; 0.6 leaves the same headroom the 8 m/s²
 * default leaves a typical road car (which stops at about 12–14 m/s² here). The cornering share keeps a margin for load
 * transfer and the bumps and crests a skidpad does not have.
 */
const plannedDecelerationShare = 0.6;
const plannedGripShare = 0.85;
/** The simulation's gravity (m/s², as in VehiclePhysics): downhill, its share along the slope works against the brakes. */
const gravity = 12.7530002594;
/** Fastest sideways rate (m/s) at which the AI moves away from the authored racing line to pass, or back onto it. */
const laneChangeSpeed = 1.5;
/** Seconds of closing speed on a car ahead within which the AI plans to pass it. */
const passClosingSeconds = 2;
/** Share of the road's speed under which following a car ahead counts as being held up by it, worth passing. */
const heldUpShare = 0.8;
/** Clearance (m) the AI keeps between its body and the road edge, passing or not: the edges are where kerbs and loose
 * verges unsettle a car. */
const laneEdgeMargin = 1;
/** Speed (m/s, ~85 mph) above which the steering gain falls off as 1/speed. */
const steerGainFadeSpeed = 38;
/** Extra counter-steer (full lock per radian) per radian of slip, on top of what heading pursuit already gives. */
const slideCounterSteer = 2.5;
/**
 * Edge guard (issue #163): while the car moves outward, steering (full lock per metre) toward the road's centre for
 * every metre its lateral offset, projected `edgePreviewSeconds` ahead at its current outward rate, lies past the lane
 * limit. Heading pursuit at racing speed corrects a few metres of drift too gently: its lookahead grows with speed and its
 * gain falls above `steerGainFadeSpeed`. So the guard fades in from `edgeGuardFromSpeed` to `steerGainFadeSpeed`: below
 * that, pursuit has the gain to bring the car back, and a car shoved wide by traffic at low speed (or racing a line whose
 * authored width leaves no lane, as on ICECR) is not yanked back into the cars beside it.
 */
const edgeSteerPerMetre = 0.3;
const edgePreviewSeconds = 0.5;
const edgeGuardFromSpeed = 25;
/**
 * The edge guard stands down while another car is within this distance along the track, ahead or behind: next to
 * traffic, the lane a car holds is the passing logic's call, and steering toward the centre turns a shove or a pass
 * into a second contact.
 */
const edgeGuardTrafficRange = 60;
/** Slip angle (rad) at which the AI starts lifting off the throttle, and the further slip over which it lifts fully. */
const slideLiftStart = 0.1;
const slideLiftRange = 0.2;
/** Speed (m/s) along the nose below which slip is not measured: at walking pace the direction of travel is noise. */
const slideMinSpeed = 3;
/**
 * Issue #197: a car with a power multiplier above 1 (RACELINE's AI) steers `boostedSlipDamping` (full lock per rad/s)
 * along the rate of change of its slip, on top of the counter-steer. The counter-steer is proportional to the slip
 * alone, so it holds full lock while a slide unwinds and swings the car into a slide the other way, or catches a growing
 * slide late; with the boost's harder acceleration out of every corner the pack spun out 2–4 times as often. The rate
 * is low-passed at `slipRateResponse` (1/s) and the damping fades in between `slipDampingFrom` and `slipDampingFull`
 * (rad of slip), so it does nothing while the car tracks its line.
 */
const boostedSlipDamping = 0.8;
const slipRateResponse = 20;
const slipDampingFrom = 0.03;
const slipDampingFull = 0.08;

/**
 * OVERTAKE blocking (issue #253). `OTMOD.DAT` sets how hard rivals block the player, but the game's own blocking routine
 * is not byte-checked: the rule below and its constants are this engine's **reimplementation choices**, the same on
 * every track. A rival defends against the player while the player is behind it, its nose between
 * `overtakeBlockReleaseGap` and `overtakeBlockRange` metres from the rival's tail, and not dropping back faster than
 * `overtakeBlockClosingMargin`. The defence is full from `overtakeBlockReleaseGap + overtakeBlockReleaseRamp` out to
 * `overtakeBlockRange - overtakeBlockFadeLength`, and ramps to nothing at both ends, so the rival lets go before the
 * player draws alongside. The rival only moves across while no other car is beside it on that side (within
 * `overtakeBlockSideGap` of overlapping it along the track, `AiDriver.besideClear`). Its braking for the cars ahead, the
 * passing lanes and `DIFFICULTY_OVERTAKE_CLEARANCE` are unchanged.
 */
export const overtakeBlockRange = 30;
export const overtakeBlockFadeLength = 10;
export const overtakeBlockReleaseGap = 2;
export const overtakeBlockReleaseRamp = 4;
export const overtakeBlockClosingMargin = 2;
export const overtakeBlockSideGap = 2;

/**
 * The lane an OVERTAKE rival prefers with the player behind it: `preferredLane` blended toward the player's lateral
 * offset (positive `strength`), or out to the side of the player it is already on, `clearance` (both cars' half widths
 * plus `DIFFICULTY_OVERTAKE_CLEARANCE`) from it and never closer than it was (negative `strength`). The blend is
 * `|strength|` times the approach weight (see `overtakeBlockRange`), capped at 1; the result stays within `laneLimit`.
 * `behind` is how far the player's centre is behind the rival's along the line (m), `length` both cars' half lengths.
 * A `strength` of 0 (or NaN) returns `preferredLane` as it is.
 */
export function overtakeBlockLane(
  strength: number, preferredLane: number, laneLimit: number, behind: number, length: number,
  playerLateralOffset: number, playerSpeed: number, speed: number, clearance: number,
): number {
  if (!(Math.abs(strength) > 0) || !(behind > 0) || playerSpeed < speed - overtakeBlockClosingMargin) return preferredLane;
  const gap = behind - length;
  const release = clamp((gap - overtakeBlockReleaseGap) / overtakeBlockReleaseRamp, 0, 1);
  const fade = clamp((overtakeBlockRange - gap) / overtakeBlockFadeLength, 0, 1);
  const share = clamp(Math.abs(strength) * release * fade, 0, 1);
  if (!(share > 0)) return preferredLane;
  let goal = playerLateralOffset;
  if (strength < 0) {
    const side = preferredLane - playerLateralOffset;
    // The side it is on; dead level, the side toward the road's centre.
    const away = side > 0 || (!(side < 0) && !(playerLateralOffset > 0));
    goal = away ? Math.max(preferredLane, playerLateralOffset + clearance) : Math.min(preferredLane, playerLateralOffset - clearance);
  }
  return clamp(lerp(preferredLane, goal, share), -laneLimit, laneLimit);
}

export function wrapTrackProgress(u: number): number {
  return u - Math.floor(u);
}

export function trackProgressDelta(previous: number, current: number): number {
  return wrapTrackProgress(current - previous + 0.5) - 0.5;
}

export function validateCircuit(line: RacingLine): void {
  if (!Number.isFinite(line.length) || line.length <= 0 || line.points.length < 3) {
    throw new RangeError("A circuit needs a positive length and at least three line points");
  }
}

interface LineSample {
  readonly position: Vec3;
  readonly forward: Vec3;
  /** The line's lateral axis (unnormalized), along which `lateralOffset`s are measured. */
  readonly lateral: Vec3;
  readonly offset: number;
  readonly halfWidth: number;
  readonly curvatureRadius: number;
}

/** Interpolate a closed, evenly sampled centerline and a bounded lateral offset. */
export function sampleRacingLine(line: RacingLine, u: number, lane = 0, useAuthoredOffset = true): LineSample {
  const out: MutableLineSample = newLineSample();
  sampleRacingLineInto(line, u, lane, useAuthoredOffset, out);
  return {
    position: out.position, forward: out.forward, lateral: out.lateral, offset: out.offset, halfWidth: out.halfWidth,
    curvatureRadius: out.curvatureRadius,
  };
}

export interface MutableLineSample {
  readonly position: Vec3;
  readonly forward: Vec3;
  readonly lateral: Vec3;
  offset: number;
  halfWidth: number;
  curvatureRadius: number;
}

export function newLineSample(): MutableLineSample {
  return { position: [0, 0, 0], forward: [0, 0, 0], lateral: [0, 0, 0], offset: 0.5, halfWidth: 0.5, curvatureRadius: 0.5 };
}

/** `sampleRacingLine` written into `out`'s arrays and fields (the same values; allocates nothing). */
export function sampleRacingLineInto(line: RacingLine, u: number, lane: number, useAuthoredOffset: boolean, out: MutableLineSample): void {
  const count = line.points.length;
  const index = wrapTrackProgress(u) * count;
  const base = Math.floor(index);
  const t = index - base;
  const a = line.points[base % count]!;
  const b = line.points[(base + 1) % count]!;
  const previous = line.points[(base + count - 1) % count]!;
  const next = line.points[(base + 2) % count]!;
  const width = Math.max(0, lerp(a.width, b.width, t) / 2);
  const offset = lerp(a.offset, b.offset, t);
  const lateral = clamp(lane + (useAuthoredOffset ? offset : 0), -width, width);
  const lateralX = lerp(a.lateral[0], b.lateral[0], t);
  const lateralZ = lerp(a.lateral[2], b.lateral[2], t);
  const lateralLength = hypot2(lateralX, lateralZ) || 1;
  const position = out.position;
  const forward = out.forward;
  for (let k = 0; k < 3; k++) {
    const axis = k as 0 | 1 | 2;
    const start = a.position[axis];
    const end = b.position[axis];
    const startSlope = (end - previous.position[axis]) / 2;
    const endSlope = (next.position[axis] - start) / 2;
    const curve = start + t * (startSlope + t * (3 * (end - start) - 2 * startSlope - endSlope
      + t * (2 * (start - end) + startSlope + endSlope)));
    position[axis] = curve + lateral * lerp(a.lateral[axis], b.lateral[axis], t) / lateralLength;
    forward[axis] = lerp(a.forward[axis], b.forward[axis], t);
  }
  const lateralOut = out.lateral;
  lateralOut[0] = lateralX;
  lateralOut[1] = lerp(a.lateral[1], b.lateral[1], t);
  lateralOut[2] = lateralZ;
  out.offset = offset;
  out.halfWidth = width;
  out.curvatureRadius = Math.abs(lerp(a.curvatureRadius, b.curvatureRadius, t));
}

/** One obstacle as `update` sees it: the frame's obstacle plus its distance and clearances from this car. */
interface ObstacleRecord {
  lateralOffset: number;
  /** The obstacle's speed, or 0 without one (`speed ?? 0`; kept as a plain number so it is stored unboxed). */
  speed: number;
  distance: number;
  clearance: number;
  minClearance: number;
  length: number;
}

const DEFAULT_TRACK_SCALES: readonly [number, number, number] = [1, 1, 1];
const NO_OBSTACLES: readonly AiObstacle[] = [];

/** Bounded power adjustment with a separate fading window for cars ahead. */
export function catchupPower(difficulty: GameDataDifficulty, gap: number, packSlot = 0): number {
  const shiftedGap = gap - clamp(packSlot, -1, 1) * Math.max(0, difficulty.CATCHUP_PACK_SPREAD);
  if (shiftedGap <= 0) {
    const amount = clamp(-shiftedGap / Math.max(0.001, difficulty.CATCHUP_RANGE_BEHIND), 0, 1);
    return clamp(1 + difficulty.CATCHUP_ADDITIONAL_POWER * amount, 0, 2);
  }
  const amount = clamp(shiftedGap / Math.max(0.001, difficulty.CATCHUP_RANGE_AHEAD), 0, 1);
  const fadeStart = Math.max(0, difficulty.CATCHUP_START_FADEOUT);
  const fadeStop = Math.max(fadeStart + 0.001, difficulty.CATCHUP_STOP_FADEOUT);
  const fade = 1 - clamp((shiftedGap - fadeStart) / (fadeStop - fadeStart), 0, 1);
  return clamp(1 - Math.abs(difficulty.CATCHUP_SUBTRACTIVE_POWER) * amount * fade, 0, 2);
}

/**
 * How sharply the ground along the line crests at each point (1/m, 0 where it is flat or sags): the convex part of the
 * vertical curvature, from the heights' second difference over the line's point spacing.
 */
function crestCurvatures(line: RacingLine, heights: readonly number[] | undefined): number[] | undefined {
  const count = line.points.length;
  if (!heights || heights.length !== count) return undefined;
  const spacing = line.length / count;
  return heights.map((height, i) => {
    const before = heights[(i + count - 1) % count]!, after = heights[(i + 1) % count]!;
    const curvature = -(before - 2 * height + after) / (spacing * spacing);
    return Number.isFinite(curvature) ? Math.max(0, curvature) : 0;
  });
}

export class AiDriver {
  private laneOffset = 0;
  /** How far the lane sits off the authored racing line (passing, or the pack spread), in meters. */
  private laneDeviation = 0;
  private steer = 0;
  private pedal = 0;
  private previousError?: number;
  private blockedTime = 0;
  private stallTime = 0;
  private reverseTime = 0;
  private reverseSteer = 0;
  private reverseAttempts = 0;
  private lastU?: number;
  private lastLateralOffset?: number;
  private lastSlip?: number;
  /** Low-passed rate of change of the slip angle (rad/s). */
  private slipRate = 0;
  private readonly crests: readonly number[] | undefined;
  /** Reused per update: the line samples, and the obstacle records (the first `obstacleCount` are this update's). */
  private readonly here = newLineSample();
  private readonly look = newLineSample();
  private readonly aim = newLineSample();
  private readonly obstacleRecords: ObstacleRecord[] = [];
  private obstacleCount = 0;
  /** This update's planning numbers, read by `worthPassing` and `isClear` (fields, so no number is boxed). */
  private readonly plan = { horizon: 0.5, speed: 0.5, lookahead: 0.5, deceleration: 0.5, targetSpeed: 0.5, passHorizon: 0.5 };

  constructor(private readonly line: RacingLine, private readonly options: AiDriverOptions) {
    validateCircuit(line);
    this.crests = crestCurvatures(line, options.lineHeights);
  }

  reset(): void {
    this.laneOffset = this.laneDeviation = this.steer = this.pedal = this.blockedTime = this.stallTime = this.reverseTime = this.reverseSteer = 0;
    this.reverseAttempts = 0;
    this.previousError = undefined;
    this.lastU = undefined;
    this.lastLateralOffset = undefined;
    this.lastSlip = undefined;
    this.slipRate = 0;
  }

  update(dt: number, frame: AiDriverFrame): CarControlOutput {
    const elapsed = Number.isFinite(dt) ? Math.max(0, dt) : 0;
    const { car, track } = frame;
    const speed = Math.max(0, car.speed);
    const difficulty = this.options.difficulty;
    const packSlot = clamp(this.options.packSlot ?? 0, -1, 1);
    const powerMultiplier = frame.referenceGap === undefined ? 1 : catchupPower(difficulty, frame.referenceGap, packSlot);
    const trackScales = this.options.trackScales ?? DEFAULT_TRACK_SCALES;
    const gripScale = trackScales[0], speedScale = trackScales[1], brakeScale = trackScales[2];
    const skill = clamp(difficulty.CAR_BASE_DIFFICULTY_LEVEL + packSlot * difficulty.CAR_DIFFICULTY_LEVEL_SPREAD, 0, 1);
    // A car that stops or corners worse than the defaults assume gets braking points and corner speeds it can make.
    const limits = this.options.carLimits;
    const plannedGrip = Math.min(defaultPlannedGrip, (limits?.cornering ?? Infinity) * plannedGripShare);
    const plannedDeceleration = Math.min(defaultPlannedDeceleration, (limits?.braking ?? Infinity) * plannedDecelerationShare);
    const grip = Math.max(0.1, (car.grip ?? plannedGrip) * gripScale * lerp(0.8, 1.1, skill));
    // Pointing downhill, gravity takes `g · sin(pitch)` off whatever the brakes do: a weak-braking car on a steep descent
    // (PACBF) can barely slow at all, so it has to plan for that or it runs into the next corner on locked wheels.
    const deceleration = Math.max(0.5, (car.brakingDeceleration ?? plannedDeceleration) * brakeScale
      + gravity * Math.min(0, car.forward[1]));
    const topSpeed = Math.max(0, (this.options.maxSpeed ?? 65) * speedScale);
    const lookahead = clamp(5 + 0.55 * speed, 5, 55);
    const horizon = Math.min(this.line.length, Math.max(lookahead, speed * speed / (2 * deceleration) + 5));
    const points = this.line.points;
    const spacing = this.line.length / points.length;
    const sampleIndex = wrapTrackProgress(track.u) * points.length;
    const baseIndex = Math.floor(sampleIndex);
    const currentCrest = this.crests
      ? lerp(this.crests[baseIndex % points.length]!, this.crests[(baseIndex + 1) % points.length]!, sampleIndex - baseIndex)
      : 0;
    sampleRacingLineInto(this.line, track.u, 0, true, this.here);
    let targetSpeed = this.cornerSpeed(this.here.curvatureRadius, grip, topSpeed, currentCrest);
    const crests = this.crests;
    for (let index = baseIndex + 1; index <= sampleIndex + horizon / spacing; index++) {
      const distance = (index - sampleIndex) * spacing;
      // `cornerSpeed` spelled out: this loop runs dozens of times per car per frame, and the call (not inlined into
      // this large method) boxed each of its number arguments.
      const radius = Math.abs(points[index % points.length]!.curvatureRadius);
      let cornerSpeed = topSpeed;
      if (radius > 0) {
        // Without a phi of undefined and the crest (that merge boxed the number every iteration).
        let crest = 0;
        if (crests !== undefined) {
          const value = crests[index % points.length];
          if (value !== undefined) crest = value;
        }
        const gripRadius = grip * radius;
        cornerSpeed = Math.min(topSpeed, Math.sqrt(gripRadius / (1 + gripRadius * Math.max(0, crest) / gravity)));
      }
      const brakingDistance = Math.max(0, distance - speed * 0.15);
      targetSpeed = Math.min(targetSpeed, Math.sqrt(cornerSpeed ** 2 + 2 * deceleration * brakingDistance));
    }

    const targetU = track.u + lookahead / this.line.length;
    const look = this.look;
    sampleRacingLineInto(this.line, targetU, 0, true, look);
    const halfWidth = this.options.halfWidth ?? 1;
    const halfLength = this.options.halfLength ?? 2.2;
    const clearance = Math.max(0, difficulty.DIFFICULTY_OVERTAKE_CLEARANCE);
    const laneLimit = Math.max(0, look.halfWidth - halfWidth - laneEdgeMargin);
    let preferredLane = clamp(look.offset + packSlot * difficulty.DIFFICULTY_LINE_VARIATION, -laneLimit, laneLimit);
    // Pooled records (one per obstacle, refilled every update), in the frame's order.
    const frameObstacles = frame.obstacles ?? NO_OBSTACLES;
    const obstacles = this.obstacleRecords;
    const obstacleCount = this.obstacleCount = frameObstacles.length;
    for (let i = 0; i < obstacleCount; i++) {
      const obstacle = frameObstacles[i]!;
      const record = obstacles[i] ??= { lateralOffset: 0.5, speed: 0.5, distance: 0.5, clearance: 0.5, minClearance: 0.5, length: 0.5 };
      const combinedHalfWidth = halfWidth + (obstacle.halfWidth ?? 1);
      record.lateralOffset = obstacle.lateralOffset;
      record.speed = obstacle.speed ?? 0;
      record.distance = trackProgressDelta(track.u, obstacle.u) * this.line.length;
      record.clearance = combinedHalfWidth + clearance;
      record.minClearance = combinedHalfWidth + 0.4;
      record.length = halfLength + (obstacle.halfLength ?? 2.2);
    }
    // OVERTAKE: defend against the player closing from behind, unless another car beside this one is in the way.
    const player = frame.player;
    const block = this.options.overtakeBlock ?? 0;
    if (player !== undefined && this.options.mode === "OVERTAKE" && Math.abs(block) > 0) {
      const blockLane = overtakeBlockLane(
        block, preferredLane, laneLimit, -trackProgressDelta(track.u, player.u) * this.line.length,
        halfLength + (player.halfLength ?? 2.2), player.lateralOffset, player.speed ?? 0, speed,
        halfWidth + (player.halfWidth ?? 1) + clearance,
      );
      if (blockLane !== preferredLane && this.besideClear(track.lateralOffset, blockLane)) preferredLane = blockLane;
    }
    // When pushed outside the normal lane boundary (e.g. rubbing a barrier), aim back toward track center.
    if (laneLimit > 0 && Math.abs(track.lateralOffset) > laneLimit) {
      const recovery = clamp((Math.abs(track.lateralOffset) - laneLimit) / Math.max(1, halfWidth * 2), 0, 1);
      preferredLane = lerp(preferredLane, 0, recovery);
    }
    const plan = this.plan;
    plan.horizon = horizon;
    plan.speed = speed;
    plan.lookahead = lookahead;
    plan.deceleration = deceleration;
    plan.targetSpeed = targetSpeed;
    let targetLane = preferredLane;
    let passingLeader = false;
    // The nearest (smallest gap) car worth passing in the preferred lane; on a tie the first, as the stable sort this
    // replaces picked.
    let leader: ObstacleRecord | undefined;
    for (let i = 0; i < obstacleCount; i++) {
      const other = obstacles[i]!;
      if (!(other.distance > -other.length * 0.5 && this.worthPassing(other)
        && Math.abs(other.lateralOffset - preferredLane) < other.clearance)) continue;
      if (leader === undefined || other.distance - other.length - (leader.distance - leader.length) < 0) leader = other;
    }
    if (leader) {
      plan.passHorizon = Math.max(leader.distance + leader.length + 12, lookahead);
      // The two passing lanes, nearest the car's current offset first (a two-element stable sort swaps them only when
      // the second is strictly nearer); the first clear one wins, then the same with tighter lanes and clearances.
      const offset = track.lateralOffset;
      let first = leader.lateralOffset - leader.clearance, second = leader.lateralOffset + leader.clearance;
      if (Math.abs(second - offset) - Math.abs(first - offset) < 0) {
        const swap = first;
        first = second;
        second = swap;
      }
      let found = false, pass = 0;
      if (Math.abs(first) <= laneLimit && this.isClear(first, false)) {
        found = true;
        pass = first;
      } else if (Math.abs(second) <= laneLimit && this.isClear(second, false)) {
        found = true;
        pass = second;
      } else {
        first = clamp(leader.lateralOffset - leader.clearance, -laneLimit, laneLimit);
        second = clamp(leader.lateralOffset + leader.clearance, -laneLimit, laneLimit);
        if (Math.abs(second - offset) - Math.abs(first - offset) < 0) {
          const swap = first;
          first = second;
          second = swap;
        }
        if (Math.abs(first) <= laneLimit && this.isClear(first, true)) {
          found = true;
          pass = first;
        } else if (Math.abs(second) <= laneLimit && this.isClear(second, true)) {
          found = true;
          pass = second;
        }
      }
      if (found) {
        targetLane = pass;
        passingLeader = true;
      }
    }

    // Brake for traffic in the lane we occupy or cross while changing lanes.
    let pinnedBehindStopped = false;
    for (let i = 0; i < obstacleCount; i++) {
      const other = obstacles[i]!;
      if (other.distance <= other.length * 0.4 || other.distance > horizon + other.length) continue;
      const passingCleanly = Math.abs(targetLane - other.lateralOffset) >= other.minClearance;
      if (passingCleanly) {
        if (Math.abs(track.lateralOffset - other.lateralOffset) >= other.minClearance) continue;
        const safeDistance = Math.max(0, other.distance - other.length - 1.5 - speed * 0.2);
        const braked = Math.sqrt(Math.max(0, other.speed) ** 2 + 2 * deceleration * safeDistance);
        // Keep enough maneuvering speed to steer out of the blocked lane instead of deadlocking at 0 m/s.
        const floor = other.distance > other.length + 0.5 ? Math.min(targetSpeed, 5) : 0;
        targetSpeed = Math.min(targetSpeed, Math.max(braked, floor));
      } else {
        const laneMin = Math.min(track.lateralOffset, targetLane);
        const laneMax = Math.max(track.lateralOffset, targetLane);
        if (Math.abs(clamp(other.lateralOffset, laneMin, laneMax) - other.lateralOffset) >= other.clearance) continue;
        const safeDistance = Math.max(0, other.distance - other.length - 3 - speed * 0.3);
        targetSpeed = Math.min(targetSpeed, Math.sqrt(Math.max(0, other.speed) ** 2 + 2 * deceleration * safeDistance));
      }
      if (other.distance < other.length + 2.5 && Math.abs(track.lateralOffset - other.lateralOffset) < other.minClearance
        && other.speed < 1.5) {
        pinnedBehindStopped = true;
      }
    }

    const laneRate = leader ? 8 : 4;
    // Follow the authored racing line as it is drawn, but move off it (to pass, or to the pack spread) and back no faster
    // sideways than a car can follow at racing speed: snapping the lane across the road to pass swings the steering hard
    // enough to start a weave that ends in a spin. Capping the whole lane instead left the car on the centerline wherever
    // the authored offset swings across the road, e.g. ALASCR's kinked junction, which it then took far too fast.
    const authoredLane = clamp(look.offset, -laneLimit, laneLimit);
    const deviationStep = lerp(this.laneDeviation, targetLane - authoredLane, -Math.expm1(-laneRate * elapsed)) - this.laneDeviation;
    const maxLaneStep = laneChangeSpeed * elapsed;
    this.laneDeviation += clamp(deviationStep, -maxLaneStep, maxLaneStep);
    this.laneOffset = clamp(authoredLane + this.laneDeviation, -laneLimit, laneLimit);
    const steerLookahead = passingLeader && leader && leader.distance > 0
      ? Math.min(lookahead, Math.max(6, leader.distance * 0.75))
      : lookahead;
    sampleRacingLineInto(this.line, track.u + steerLookahead / this.line.length, this.laneOffset, false, this.aim);
    const target = this.aim.position;
    const dx = target[0] - car.position[0];
    const dz = target[2] - car.position[2];
    const heading = Math.atan2(car.forward[0], car.forward[2]);
    const error = hypot2(dx, dz) > 1e-6 ? wrapAngle(Math.atan2(dx, dz) - heading) : 0;
    const derivative = this.previousError === undefined || elapsed <= 0
      ? 0 : clamp(wrapAngle(error - this.previousError) / elapsed, -4, 4);
    this.previousError = error;
    // The same heading error asks for far more yaw at top speed than in a hairpin, so ease the gain off above
    // `steerGainFadeSpeed`; catch a slide by steering the wheels further toward the direction of travel.
    const steerGain = 1.6 * steerGainFadeSpeed / Math.max(speed, steerGainFadeSpeed);
    const slip = this.slipAngle(car);
    // Pursue with the direction of travel, not the nose: a car crabbing a few degrees outward (light over a crest, or
    // understeering) must turn further in than its nose suggests. The counter-steer on top still catches slides.
    const courseError = error - slip;
    let trafficNear = false;
    for (let i = 0; i < obstacleCount && !trafficNear; i++) trafficNear = Math.abs(obstacles[i]!.distance) < edgeGuardTrafficRange;
    let steerCommand = steerGain * courseError + 0.08 * derivative + slideCounterSteer * slip
      + this.edgeSteer(car, track, look, laneLimit, elapsed, trafficNear);
    const slipRate = this.updateSlipRate(slip, elapsed);
    if ((this.options.powerMultiplier ?? 1) > 1) {
      steerCommand += boostedSlipDamping * slipRate
        * clamp((Math.abs(slip) - slipDampingFrom) / (slipDampingFull - slipDampingFrom), 0, 1);
    }
    this.steer = lerp(this.steer, clamp(steerCommand, -1, 1), -Math.expm1(-10 * elapsed));

    const alignedSpeed = targetSpeed * lerp(1, 0.32, clamp(Math.abs(error) / 1.3, 0, 1));
    const speedError = alignedSpeed - speed;
    // Uphill gravity feed-forward: holding a low crawl speed behind traffic or while turning in on a steep grade needs
    // throttle just to stay put, so a pure speed-error pedal would stall the car and roll it back down the hill.
    const grade = Math.max(0, car.forward[1]);
    const holdPedal = alignedSpeed > 0.5 ? clamp(grade * uphillPedalGain, 0, uphillPedalMax) : 0;
    const requestedPedal = clamp(speedError / (speedError < 0 ? 6 : 10) + (speedError > -2 ? holdPedal : 0), -1, 1);
    const progressMeters = this.lastU === undefined
      ? speed * elapsed
      : trackProgressDelta(this.lastU, track.u) * this.line.length;
    this.lastU = track.u;

    if (this.reverseTime > 0) {
      this.reverseTime = Math.max(0, this.reverseTime - elapsed);
      if (this.reverseTime > 0) return this.reverseControl(powerMultiplier);
      this.blockedTime = 0;
      this.stallTime = 0;
    } else {
      // A slow car that is still gaining ground (e.g. a heavy car clawing up a steep or loose grid) is not stuck:
      // backing it up would only roll it down the hill. Low-speed "blocked" flags from the host are timer-based, so
      // they cannot tell crawling from pinning; forward track progress can.
      const advancing = elapsed > 0 && progressMeters > stallProgressRate * elapsed;
      // Facing uphill inside the lane (clear of the barriers) with nothing stopped just ahead: keep driving.
      const climbing = car.forward[1] > climbingSlope && !pinnedBehindStopped
        && Math.abs(track.lateralOffset) <= Math.max(laneLimit, 0.5);
      const holdBlocked = (car.blocked || pinnedBehindStopped) && speed < 1.5 && !advancing;
      this.blockedTime = holdBlocked ? this.blockedTime + elapsed : advancing ? 0 : Math.max(0, this.blockedTime - elapsed);
      const wantsForward = requestedPedal > 0.15 && targetSpeed > 2.5;
      const stalled = wantsForward && !advancing && (
        speed < 1.8 || (speed < 3.5 && elapsed > 0 && progressMeters < 0.45 * elapsed)
      );
      if (stalled) {
        this.stallTime += elapsed;
      } else if (speed > 4 || (elapsed > 0 && progressMeters > elapsed)) {
        this.stallTime = 0;
        this.reverseAttempts = 0;
      } else {
        this.stallTime = Math.max(0, this.stallTime - elapsed * 0.5);
      }
      const patience = climbing ? climbingStallSeconds : 2;
      if (this.blockedTime > patience || this.stallTime > patience) {
        this.blockedTime = 0;
        this.stallTime = 0;
        this.reverseTime = Math.min(1.8, 1.1 + this.reverseAttempts * 0.25);
        this.reverseAttempts++;
        if (Math.abs(error) > 0.15) {
          this.reverseSteer = error >= 0 ? -0.75 : 0.75;
        } else if (Math.abs(track.lateralOffset) > 0.5) {
          this.reverseSteer = track.lateralOffset >= 0 ? 0.7 : -0.7;
        } else {
          this.reverseSteer = this.reverseAttempts % 2 === 1 ? -0.65 : 0.65;
        }
        this.pedal = 0;
        return this.reverseControl(powerMultiplier);
      }
    }

    // Lift off as the tail steps out (power keeps a sliding rear axle sliding), but never below the uphill hold
    // pedal: a heavy car crabbing up a steep loose grid needs that throttle just to keep climbing.
    const lift = clamp(1 - (Math.abs(slip) - slideLiftStart) / slideLiftRange, 0, 1);
    const slidePedal = requestedPedal > 0 ? Math.max(requestedPedal * lift, Math.min(requestedPedal, holdPedal)) : requestedPedal;
    this.pedal = lerp(this.pedal, slidePedal, -Math.expm1(-(slidePedal < this.pedal ? 12 : 5) * elapsed));
    const boost = this.options.mode === "RACING_BOOST" && (frame.boostCharges ?? 0) > 0 && !frame.boostActive
      && speed > 14 && alignedSpeed > speed + 6 && this.pedal > 0.65 && Math.abs(this.steer) < 0.2 && !leader;
    return {
      throttle: Math.max(0, this.pedal), brake: Math.max(0, -this.pedal), steer: this.steer,
      handbrake: false, boost, powerMultiplier, driveDirection: 1,
    };
  }

  /**
   * A car ahead is only worth pulling out for once this car closes on it (within the distance it needs to slow to the
   * other car's speed, plus `passClosingSeconds` of closing, or within its own lookahead), or once following it would
   * hold this car well under the speed the road allows. Reads this update's `plan`.
   */
  private worthPassing(other: ObstacleRecord): boolean {
    const { horizon, speed, lookahead, deceleration, targetSpeed } = this.plan;
    const gap = other.distance - other.length;
    if (gap > horizon) return false;
    const otherSpeed = Math.max(0, other.speed);
    const closing = Math.max(0, speed - otherSpeed);
    if (gap <= Math.max(lookahead,
      (speed * speed - otherSpeed * otherSpeed) / (2 * deceleration) + closing * passClosingSeconds)) return true;
    // The speed the traffic braking below would allow behind it: a proportional pedal settles there far back, at the
    // other car's speed, and never closes in, so a car it is not yet closing on can still be holding it up.
    const following = Math.sqrt(otherSpeed ** 2 + 2 * deceleration * Math.max(0, gap - 3 - speed * 0.3));
    return following < heldUpShare * targetSpeed;
  }

  /**
   * OVERTAKE blocking: whether moving from `from` to `to` keeps clear of every car beside this one (overlapping it, or
   * within `overtakeBlockSideGap` of overlapping, along the track): none of them may lie within its `minClearance` of
   * the lateral span between the two. The player a rival blocks is further back than that while it blocks.
   */
  private besideClear(from: number, to: number): boolean {
    const low = Math.min(from, to), high = Math.max(from, to);
    const obstacles = this.obstacleRecords;
    for (let i = 0; i < this.obstacleCount; i++) {
      const other = obstacles[i]!;
      if (Math.abs(other.distance) < other.length + overtakeBlockSideGap
        && Math.abs(clamp(other.lateralOffset, low, high) - other.lateralOffset) < other.minClearance) return false;
    }
    return true;
  }

  /** Whether `lane` passes clear of every obstacle within this update's pass horizon. */
  private isClear(lane: number, useMin: boolean): boolean {
    const { speed, passHorizon } = this.plan;
    const obstacles = this.obstacleRecords;
    for (let i = 0; i < this.obstacleCount; i++) {
      const other = obstacles[i]!;
      if (!(other.distance < -other.length - speed * 0.4 || other.distance > passHorizon + other.length
        || Math.abs(lane - other.lateralOffset) >= (useMin ? other.minClearance : other.clearance))) return false;
    }
    return true;
  }

  /**
   * The signed angle from the car's nose to its direction of travel, in the same sense as the heading error (a positive
   * slip is caught by a positive steer). 0 without a velocity, below `slideMinSpeed` along the nose, when rolling
   * backwards, or when facing up a steep grade (a slow car crabbing up a loose grid such as ICECR's needs its throttle
   * and line, not a lift and counter-steer): none of those is a slide to catch.
   */
  private slipAngle(car: CarTelemetryView): number {
    const v = car.velocity;
    if (!v || car.forward[1] > climbingSlope) return 0;
    const length = hypot2(car.forward[0], car.forward[2]);
    if (!(length > 1e-6)) return 0;
    const fx = car.forward[0] / length, fz = car.forward[2] / length;
    const along = v[0] * fx + v[2] * fz;
    return along > slideMinSpeed ? Math.atan2(v[0] * fz - v[2] * fx, along) : 0;
  }

  /** Track how fast the slip angle changes (rad/s), low-passed at `slipRateResponse`, and return it. */
  private updateSlipRate(slip: number, elapsed: number): number {
    const raw = this.lastSlip === undefined || !(elapsed > 0) ? 0 : clamp((slip - this.lastSlip) / elapsed, -4, 4);
    this.lastSlip = slip;
    this.slipRate = lerp(this.slipRate, raw, -Math.expm1(-slipRateResponse * elapsed));
    return this.slipRate;
  }

  /**
   * The speed a corner of `radius` allows with `grip`. Over a crest of curvature `crest` the car is lighter by
   * `v² · crest / g` of its weight, and has that much less grip: v² = grip · r · (1 − v² · crest / g), so
   * v² = grip · r / (1 + grip · r · crest / g). On a long radius this tends to the speed at which the car leaves the ground.
   */
  private cornerSpeed(radius: number, grip: number, topSpeed: number, crest = 0): number {
    if (!(radius > 0)) return topSpeed;
    const gripRadius = grip * radius;
    return Math.min(topSpeed, Math.sqrt(gripRadius / (1 + gripRadius * Math.max(0, crest) / gravity)));
  }

  /**
   * Steering back toward the road's centre while the car drifts outward toward the edge: `edgeSteerPerMetre` for each
   * metre its lateral offset, `edgePreviewSeconds` ahead at its current outward rate, lies past `laneLimit`, faded in
   * between `edgeGuardFromSpeed` and `steerGainFadeSpeed`. Nothing with another car within `edgeGuardTrafficRange`,
   * nothing inside the lane the AI aims for, and nothing while the car holds its line or already moves back in, so a car
   * parked past the limit (a wide grid slot, a car rubbing a wall on ice) is left to the lane recovery instead of being
   * yanked across.
   */
  private edgeSteer(
    car: CarTelemetryView, track: TrackProgressSample, look: LineSample, laneLimit: number, elapsed: number,
    trafficNear: boolean,
  ): number {
    const previous = this.lastLateralOffset;
    this.lastLateralOffset = track.lateralOffset;
    if (previous === undefined || !(elapsed > 0) || trafficNear) return 0;
    const side = Math.sign(track.lateralOffset);
    const outwardRate = (track.lateralOffset - previous) / elapsed * side;
    // Inside the lane it aims for, the car is where the AI put it: moving out to a passing lane at the limit is a lane
    // change, not a drift.
    if (!(outwardRate > 0) || !((track.lateralOffset - this.laneOffset) * side > 0)) return 0;
    const excess = Math.abs(track.lateralOffset) + outwardRate * edgePreviewSeconds - laneLimit;
    if (!(excess > 0)) return 0;
    // Positive steer turns the nose toward (forward.z, −forward.x); the road's centre lies along −side · lateral.
    const turn = Math.sign(car.forward[2] * look.lateral[0] - car.forward[0] * look.lateral[2]);
    const fade = clamp((car.speed - edgeGuardFromSpeed) / (steerGainFadeSpeed - edgeGuardFromSpeed), 0, 1);
    return -side * turn * edgeSteerPerMetre * excess * fade;
  }

  private reverseControl(powerMultiplier: number): CarControlOutput {
    return {
      throttle: 0.65, brake: 0, steer: this.reverseSteer, handbrake: false, boost: false, powerMultiplier, driveDirection: -1,
    };
  }
}
