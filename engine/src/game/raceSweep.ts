// Headless AI race sweep: races a fixed lineup of AI cars from the grid on installed tracks (or, in solo mode, each car
// alone), through the same race-step functions as `FordRacing3App.stepRace`, and measures how stable the AI is. The CLI is
// engine/scripts/race-sweep.ts; engine/tests/raceSweep.test.ts runs this core on a few tracks. Not part of the
// browser bundle (nothing under src/main.ts imports it).

import {
  loadDraftingTables, loadOvertakeTables, loadVehicleDatabases, parseGameData, parseRacingLine, parseSurfaceDatabase, parseTrackDatabase,
  resolveCarConfig, type DifficultyLevel, type DraftingTables, type GameSettings, type OvertakeTables, type RacingLine, type SurfaceRecord,
  type TrackRecord, type VehicleDatabases,
} from "../formats/databases";
import { parse3dObjDb, parseBinInfo, parseXbx } from "../formats/xbx";
import type { DrivingInput } from "../input/inputManager";
import { TrackSpatial } from "../physics/trackSpatial";
import { VehiclePhysics } from "../physics/vehiclePhysics";
import { COUNTDOWN_RACE_START_TIME } from "../ui/hudModel";
import type { VirtualFileSystem } from "../vfs/types";
import { measureAiCarLimits } from "./aiCarLimits";
import { AiDriver, trackProgressDelta } from "./aiDriver";
import {
  aiPowerMultiplier, DRAFTING_CARS, DRAFTING_LAPS, draftingRules, OVERTAKE_LAPS, overtakeRules, RaceManager, type DraftingRules,
  type OvertakeRules, type RaceObservation, type RacePhase,
} from "./raceManager";
import {
  AI_GRID_HOLD_THROTTLE, aiControlToDrivingInput, applyOvertakeRecycle, driveAiRacer, overtakeTopSpeed, gridHoldInput, holdOnGrid, lineLateralOffset,
  resolveRacerCollisions, resolveTrackDifficultyScales, sampleRacers, updateAiRecovery, type RaceStepRacer,
} from "./raceStep";
import { hypot2 } from "../math/hypot";

export const SWEEP_LINEUP = ["SHELBY_GR1", "FORD_GT", "MODEL_T", "RS200", "F150", "CHAMP_CAR"] as const;
export const SWEEP_SECONDS = 45;
export const SWEEP_DT = 1 / 60;

/** A spin-out: heading more than this far off the velocity direction... */
export const SPIN_ANGLE_RAD = 60 * Math.PI / 180;
/** ...at more than this speed, while the AI drives forward. */
export const SPIN_SPEED_MPS = 5;
/** A spin-out ends once the heading is back within this angle of the velocity, or the car has slowed below SPIN_END_SPEED_MPS. */
export const SPIN_END_ANGLE_RAD = 30 * Math.PI / 180;
export const SPIN_END_SPEED_MPS = 2;
/** An impact (wall/ground `lastImpactImpulse`, or a car-to-car impulse) above this counts as contact... */
export const CONTACT_IMPULSE = 50;
/** ...when it came at most this long before a spin-out started. */
export const CONTACT_WINDOW_SECONDS = 1.5;
/** A car-track pair counts as facing the wrong way when it spends more than this facing against the line. */
export const WRONG_WAY_PAIR_SECONDS = 2;

const ascii = "DATA/ASCII/";

export interface SweepTables {
  readonly vehicles: VehicleDatabases;
  readonly tracks: ReadonlyMap<string, TrackRecord>;
  readonly surfaces: ReadonlyMap<string, SurfaceRecord>;
  readonly game: GameSettings;
  readonly overtake: OvertakeTables;
  readonly drafting: DraftingTables;
}

export async function loadSweepTables(vfs: VirtualFileSystem): Promise<SweepTables> {
  const [vehicles, tracks, surfaces, game, overtake, drafting] = await Promise.all([
    loadVehicleDatabases(vfs),
    vfs.readText(ascii + "TRACKS.DAT").then(parseTrackDatabase),
    vfs.readText(ascii + "SURFACE.DAT").then(parseSurfaceDatabase),
    vfs.readText(ascii + "GAMEDATA.DAT").then(parseGameData),
    loadOvertakeTables(vfs),
    loadDraftingTables(vfs),
  ]);
  return { vehicles, tracks, surfaces, game, overtake, drafting };
}

/** Installed track ids, filtered exactly as DemoAssets lists them for the track menu. */
export function installedSweepTracks(vfs: VirtualFileSystem, tables: SweepTables): string[] {
  return [...tables.tracks.values()]
    .filter(track => vfs.has(`3DDATA/TRACKS/${track.id}/3dobjs.xbx`) && vfs.has(`${ascii}TRACKS/${track.id}.DAT`))
    .map(track => track.id.toUpperCase());
}

/** Installed car ids, filtered exactly as DemoAssets lists them for the car menu. */
export function installedSweepCars(vfs: VirtualFileSystem, tables: SweepTables): string[] {
  return [...tables.vehicles.cars.values()]
    .filter(car => vfs.has(`${resolveCarConfig(tables.vehicles, car.id).shapeFolder}/3dobjs.xbx`))
    .map(car => car.id.toUpperCase());
}

export interface SweepTrack {
  readonly id: string;
  readonly line: RacingLine;
  readonly spatial: TrackSpatial;
  readonly record?: TrackRecord;
}

/** The racing line and collision world of one track, built as `FordRacing3App.loadRace` builds them. */
export async function loadSweepTrack(vfs: VirtualFileSystem, tables: SweepTables, trackId: string): Promise<SweepTrack> {
  const dir = `3DDATA/TRACKS/${trackId}`;
  const [objects, vertices, info, scene, lineText] = await Promise.all([
    vfs.readUnpacked(`${dir}/3dobjs.xbx`), vfs.readUnpacked(`${dir}/3dobjsp.xbx`),
    vfs.readUnpacked(`${dir}/bininfo.bin`), vfs.readUnpacked(`${dir}/3dobjdb.bin`),
    vfs.readText(`${ascii}TRACKS/${trackId}.DAT`),
  ]);
  const line = parseRacingLine(lineText);
  const record = tables.tracks.get(trackId.toLowerCase());
  const spatial = new TrackSpatial(parseXbx(objects, vertices), parse3dObjDb(scene, parseBinInfo(info)), line, {
    surfaces: tables.surfaces, defaultSurfaceName: record?.DEFAULT_TRACK_SURFACE,
  });
  return { id: trackId, line, spatial, record };
}

export interface SweepOptions {
  readonly lineup?: readonly string[];
  /** Seconds of racing after GO. OVERTAKE races until its result (target or time limit) unless this is shorter. */
  readonly seconds?: number;
  readonly difficulty?: DifficultyLevel;
  /**
   * RACELINE gives every car its AI power boost (`aiPowerMultiplier`); OVERTAKE starts the first car (the stand-in
   * player) behind the others, counts its passes and recycles the cars it passed; DRAFTING starts it at the back of the
   * grid at full power, the rivals at the race's DRMOD power, and removes each rival it catches. They need a six-car
   * lineup.
   */
  readonly mode?: "RACING" | "RACING_BOOST" | "RACELINE" | "OVERTAKE" | "DRAFTING";
  /**
   * The race's laps (default 99, so the race never finishes inside the sweep); OVERTAKE and DRAFTING always run their
   * one lap.
   */
  readonly laps?: number;
  /**
   * Called after every frame, once the race has updated and any recycles are placed: the Rust port's parity oracle
   * (engine/scripts/rust-oracle-ai.ts) digests the race and every racer here.
   */
  readonly onFrame?: (frame: number, race: RaceManager, racers: readonly SweepFrameRacer[], carImpulse: readonly number[]) => void;
}

/** A sweep racer as `SweepOptions.onFrame` sees it. */
export type SweepFrameRacer = RaceStepRacer & { readonly ai: AiDriver };

/**
 * The contact that came at most `CONTACT_WINDOW_SECONDS` before a spin-out: a car-to-car impulse, a wall or ground impact
 * (`lastImpactImpulse`), both, or none.
 */
export type SweepContact = "car" | "wall" | "both" | null;

export interface SweepSpinOut {
  /** Race seconds after GO. */
  readonly time: number;
  /** Whether any contact (`contact` is not null) preceded the spin-out. */
  readonly afterContact: boolean;
  readonly contact: SweepContact;
}

/** Which kind of contact a spin-out at `time` followed, from the race time of each kind's last contact. */
export function spinOutContact(time: number, lastCarContact: number, lastWallContact: number): SweepContact {
  const car = time - lastCarContact <= CONTACT_WINDOW_SECONDS;
  const wall = time - lastWallContact <= CONTACT_WINDOW_SECONDS;
  return car && wall ? "both" : car ? "car" : wall ? "wall" : null;
}

export interface SweepCarResult {
  readonly car: string;
  /** Meters along the racing line from the grid, net of any backwards travel. */
  readonly distance: number;
  readonly spinOuts: readonly SweepSpinOut[];
  readonly wrongWaySeconds: number;
  readonly reversingSeconds: number;
  readonly flipResets: number;
  readonly nan: boolean;
}

/** DRAFTING: how the stand-in player's race went. */
export interface SweepDraftingResult {
  /** `DRTIME` for the track, the first car's group and the difficulty (s): the clock at GO and each catch's extension. */
  readonly timeLimit: number;
  /** The rivals' power multiplier (`DRMOD`, else `AI_DRAFTING_POWER_MODIFIER`). */
  readonly aiPower: number;
  readonly caught: number;
  readonly rivals: number;
  /** Whether every rival was caught before the clock ran out. */
  readonly won: boolean;
  /** Race seconds when the race ended. */
  readonly raceTime: number;
  /** Seconds left on the clock when the race ended (0 on a loss). */
  readonly timeLeft: number;
}

/** OVERTAKE: how the stand-in player's race went. */
export interface SweepOvertakeResult {
  /** `OT_TIME` for the track, the first car's group and the difficulty (s). */
  readonly timeLimit: number;
  readonly required: number;
  readonly overtakes: number;
  /** Whether the overtakes reached `required` before the time ran out. */
  readonly reached: boolean;
  /** Seconds left on the clock when the race ended (0 unless the target was reached). */
  readonly timeLeft: number;
  /** Passed rivals moved ahead of the field. */
  readonly recycles: number;
}

export interface SweepTrackResult {
  readonly track: string;
  readonly cars: readonly SweepCarResult[];
  /** OVERTAKE only. */
  readonly overtake?: SweepOvertakeResult;
  /** DRAFTING only. */
  readonly drafting?: SweepDraftingResult;
}

interface SweepRacer extends RaceStepRacer {
  readonly id: string;
  readonly car: string;
  readonly ai: AiDriver;
  lastU: number;
  distance: number;
  spinOuts: SweepSpinOut[];
  spinning: boolean;
  lastCarContact: number;
  lastWallContact: number;
  wrongWaySeconds: number;
  reversingSeconds: number;
  flipResets: number;
  nan: boolean;
}

const round = (value: number, digits = 3) => {
  const scale = 10 ** digits;
  return Math.round(value * scale) / scale;
};

const finite = (v: readonly number[]) => v.every(Number.isFinite);

/** Horizontal angle between two vectors, in [0, π], or 0 when either has no horizontal length. */
function horizontalAngle(a: readonly number[], b: readonly number[]): number {
  const la = hypot2(a[0]!, a[2]!), lb = hypot2(b[0]!, b[2]!);
  if (!(la > 1e-9 && lb > 1e-9)) return 0;
  return Math.acos(Math.max(-1, Math.min(1, (a[0]! * b[0]! + a[2]! * b[2]!) / (la * lb))));
}

/**
 * Run AI upright recovery, compute the frame's driving input, and step physics for one mobile racer.
 * Returns how many upright resets occurred on this frame, counting both AI 2 s resets and physics 1 s auto-rights.
 */
export function stepMobileSweepRacer(
  racer: RaceStepRacer, dt: number, phase: RacePhase, phaseElapsed: number, drive: () => DrivingInput,
): number {
  let resets = updateAiRecovery(racer, dt, phase, phaseElapsed) ? 1 : 0;
  const rolloversBefore = racer.physics.rolloverResets;
  racer.physics.step(dt, drive());
  return resets + (racer.physics.rolloverResets - rolloversBefore);
}

/** Race the lineup from the grid on one track for a fixed time after GO, at a fixed 60 Hz frame step. */
export function runSweepTrack(track: SweepTrack, tables: SweepTables, options: SweepOptions = {}): SweepTrackResult {
  const lineup = options.lineup ?? SWEEP_LINEUP;
  const seconds = options.seconds ?? SWEEP_SECONDS;
  const difficultyLevel = options.difficulty ?? "MEDIUM";
  const mode = options.mode ?? "RACING";
  const { line, spatial } = track;
  const overtake: OvertakeRules | undefined = mode === "OVERTAKE"
    ? overtakeRules(tables.overtake, track.id, resolveCarConfig(tables.vehicles, lineup[0]!).car.fields.TIME_CAR_GROUP_TYPE,
      difficultyLevel)
    : undefined;
  const drafting: DraftingRules | undefined = mode === "DRAFTING"
    ? draftingRules(tables.drafting, track.id, resolveCarConfig(tables.vehicles, lineup[0]!).car.fields.TIME_CAR_GROUP_TYPE,
      difficultyLevel, tables.game.difficulty[difficultyLevel])
    : undefined;
  if (drafting && lineup.length !== DRAFTING_CARS) throw new RangeError(`A drafting sweep races ${DRAFTING_CARS} cars`);
  // OVERTAKE races until its result, which comes at the time limit at the latest; DRAFTING by the time its clock can
  // hold at most (the limit at GO plus one extension per catch but the last).
  const raceSeconds = overtake ? Math.min(seconds, overtake.timeLimit)
    : drafting ? Math.min(seconds, drafting.timeLimit * (lineup.length - 1)) : seconds;
  const ground = (x: number, z: number) => {
    const p = spatial.queryProgress(x, z);
    const h = spatial.queryGround(x, p.point[1] + 4, z);
    return h.hit ? h.height : p.point[1];
  };
  // The first car stands in for the player: RaceManager needs one, and catch-up measures every gap against it. It
  // never finishes inside the sweep (99 laps), so the race stays in RACING and every car stays AI-driven. OVERTAKE
  // has no catch-up and ends on its result; the loop stops there.
  const race = new RaceManager({
    line, ground, laps: overtake ? OVERTAKE_LAPS : drafting ? DRAFTING_LAPS : options.laps ?? 99, mode, startU: 0.02,
    introSeconds: 1.4,
    countdownStepSeconds: COUNTDOWN_RACE_START_TIME / 3,
    entrants: lineup.map((carId, index) => ({
      id: `car-${index}`, carId, isPlayer: index === 0,
      ...(overtake ? { topSpeed: overtakeTopSpeed(resolveCarConfig(tables.vehicles, carId)) } : {}),
    })),
    ...(overtake ? { overtake } : {}),
    ...(drafting ? { drafting } : {}),
  });
  const difficulty = tables.game.difficulty[difficultyLevel];
  const trackScales = resolveTrackDifficultyScales(track.record?.difficulty[difficultyLevel]);
  const lineHeights = spatial.lineHeights();
  const powerMultiplier = aiPowerMultiplier(mode, difficulty);
  const racers: SweepRacer[] = lineup.map((carId, index) => {
    const slot = race.grid[index]!;
    const config = resolveCarConfig(tables.vehicles, carId);
    const physics = new VehiclePhysics(config, spatial, {
      position: [slot.position[0], slot.position[1] + 0.05, slot.position[2]],
      yaw: Math.atan2(slot.forward[0], slot.forward[2]),
      automatic: true,
      // DRAFTING: the stand-in player drives at full power, as the player does; the rivals at the race's power.
      powerMultiplier: drafting ? (index === 0 ? 1 : drafting.aiPower) : powerMultiplier,
    });
    return {
      id: `car-${index}`, car: carId, physics, lowSpeedTimer: 0, flippedTimer: 0,
      ai: new AiDriver(line, {
        difficulty, trackScales, mode, packSlot: lineup.length > 1 ? (index / (lineup.length - 1)) * 2 - 1 : 0,
        carLimits: measureAiCarLimits(config), lineHeights,
        powerMultiplier: drafting ? (index === 0 ? 1 : drafting.aiPower) : powerMultiplier,
        // The first car stands in for the player: the rivals block it with the track's OTMOD strength.
        ...(overtake && index !== 0 ? { overtakeBlock: overtake.aiMod } : {}),
      }),
      lastU: slot.track.u, distance: 0, spinOuts: [], spinning: false, lastCarContact: -Infinity, lastWallContact: -Infinity,
      wrongWaySeconds: 0, reversingSeconds: 0, flipResets: 0, nan: false,
    };
  });

  const dt = SWEEP_DT;
  const forward = new Array<boolean>(racers.length).fill(false);
  const carImpulse = new Array<number>(racers.length).fill(0);
  for (let frame = 0; race.elapsedRaceTime < raceSeconds && race.phase !== "FINISHED" && frame < (raceSeconds + 30) / dt; frame++) {
    const mobile = race.canMove;
    // One standings snapshot per step, as the app's race step takes (progress only changes in `race.update`).
    const stepStandings = race.standings;
    const playerProgress = stepStandings.find(s => s.isPlayer)?.progress ?? 0;
    // DRAFTING: a caught rival leaves the race, as in the app (`racersStillRacing`); every other mode races them all.
    const racing = drafting ? racers.filter((r, index) => index === 0 || !race.isEliminated(r.id)) : racers;
    // `carImpulse` is indexed like `racers` (what `onFrame` sees), so map an index into `racing` back to it.
    const impulseIndex = racing === racers ? (i: number) => i : (i: number) => racers.indexOf(racing[i]!);
    const samples = sampleRacers(spatial, line, racing);
    const observations: RaceObservation[] = [];
    for (let i = 0; i < racing.length; i++) {
      const r = racing[i]!;
      if (!mobile) {
        forward[i] = false;
        r.physics.step(dt, gridHoldInput(AI_GRID_HOLD_THROTTLE));
        holdOnGrid(r.physics, race.grid[racers.indexOf(r)]!);
      } else {
        r.flipResets += stepMobileSweepRacer(r, dt, race.phase, race.phaseElapsed, () => {
          const standing = stepStandings.find(s => s.id === r.id);
          const gap = ((standing?.progress ?? 0) - playerProgress) * line.length;
          const control = driveAiRacer(r.ai, r, dt, samples, i, overtake ? undefined : gap, 0);
          forward[i] = control.driveDirection > 0;
          if (control.driveDirection < 0) r.reversingSeconds += dt;
          return aiControlToDrivingInput(control, r.physics.state);
        });
      }
      const after = r.physics.state;
      const progress = spatial.queryProgress(after.position[0], after.position[2]);
      observations.push({
        id: r.id,
        car: { position: after.position, forward: after.forward, rotation: after.orientation, speed: after.speedMps },
        track: { u: progress.interpolant, lateralOffset: lineLateralOffset(line, progress) },
      });
    }
    carImpulse.fill(0);
    if (mobile) {
      resolveRacerCollisions(racing, (a, b, impulse) => {
        carImpulse[impulseIndex(a)] = Math.max(carImpulse[impulseIndex(a)]!, impulse);
        carImpulse[impulseIndex(b)] = Math.max(carImpulse[impulseIndex(b)]!, impulse);
        // DRAFTING: a hit refills the rival's bar (the manager ignores it in other modes).
        race.reportContact(racing[a]!.id, racing[b]!.id, impulse);
      });
    }
    race.update(dt, observations);
    // OVERTAKE: move each recycled rival's body where the manager put it; the jump is not distance driven.
    for (const recycle of race.takeRecycles()) {
      const r = racers.find(racer => racer.id === recycle.id);
      if (!r) continue;
      applyOvertakeRecycle(r, recycle);
      r.lastU = recycle.u;
      r.spinning = false;
    }
    options.onFrame?.(frame, race, racers, carImpulse);
    if (!mobile) continue;

    const time = race.elapsedRaceTime;
    for (let i = 0; i < racing.length; i++) {
      const r = racing[i]!;
      const state = r.physics.state;
      if (!finite(state.position) || !finite(state.linearVelocity) || !finite(state.angularVelocity)) r.nan = true;
      if (state.lastImpactImpulse > CONTACT_IMPULSE) r.lastWallContact = time;
      if (carImpulse[impulseIndex(i)]! > CONTACT_IMPULSE) r.lastCarContact = time;
      const progress = spatial.queryProgress(state.position[0], state.position[2]);
      r.distance += trackProgressDelta(r.lastU, progress.interpolant) * line.length;
      r.lastU = progress.interpolant;

      const speed = hypot2(state.linearVelocity[0], state.linearVelocity[2]);
      const slip = horizontalAngle(state.forward, state.linearVelocity);
      if (r.spinning) {
        if (slip < SPIN_END_ANGLE_RAD || speed < SPIN_END_SPEED_MPS) r.spinning = false;
      } else if (forward[i] && speed > SPIN_SPEED_MPS && slip > SPIN_ANGLE_RAD) {
        r.spinning = true;
        const contact = spinOutContact(time, r.lastCarContact, r.lastWallContact);
        r.spinOuts.push({ time: round(time), afterContact: contact !== null, contact });
      }
      if (forward[i] && horizontalAngle(state.forward, progress.forward) > Math.PI / 2) r.wrongWaySeconds += dt;
    }
  }

  const status = race.overtake;
  const draft = race.drafting;
  return {
    track: track.id,
    ...(draft ? {
      drafting: {
        timeLimit: draft.timeLimit, aiPower: round(drafting!.aiPower, 4), caught: draft.caught, rivals: draft.rivals,
        won: draft.result === "WON", raceTime: round(race.elapsedRaceTime, 2),
        timeLeft: draft.result === "WON" ? round(draft.timeLeft, 2) : 0,
      },
    } : {}),
    ...(status ? {
      overtake: {
        timeLimit: status.timeLimit, required: status.required, overtakes: status.overtakes,
        reached: status.result === "WON", timeLeft: status.result === "WON" ? round(status.timeLeft, 2) : 0,
        recycles: status.recycles,
      },
    } : {}),
    cars: racers.map(r => ({
      car: r.car,
      distance: round(r.distance, 1),
      spinOuts: r.spinOuts,
      wrongWaySeconds: round(r.wrongWaySeconds, 2),
      reversingSeconds: round(r.reversingSeconds, 2),
      flipResets: r.flipResets,
      nan: r.nan,
    })),
  };
}

/**
 * Race every car of `cars` alone on one track (a one-car `lineup` each, otherwise the same race as `runSweepTrack`), and
 * report them together as one track result, in `cars` order.
 */
export function runSoloSweepTrack(
  track: SweepTrack, tables: SweepTables, cars: readonly string[], options: Omit<SweepOptions, "lineup"> = {},
): SweepTrackResult {
  return { track: track.id, cars: cars.map(car => runSweepTrack(track, tables, { ...options, lineup: [car] }).cars[0]!) };
}

export interface SweepTotals {
  readonly tracks: number;
  readonly errors: number;
  readonly pairs: number;
  readonly tracksWithSpinOut: number;
  readonly pairsWithSpinOut: number;
  readonly spinOuts: number;
  readonly spinOutsAfterContact: number;
  readonly spinOutsByContact: SweepContactCounts;
  readonly wrongWayPairs: number;
  readonly wrongWaySeconds: number;
  readonly reversingSeconds: number;
  readonly flipResets: number;
  readonly nanPairs: number;
  readonly distance: number;
  /** OVERTAKE sweeps only: tracks raced, tracks where the target was reached, and overtakes against the targets. */
  readonly overtake?: { readonly tracks: number; readonly reached: number; readonly overtakes: number; readonly required: number };
  /** DRAFTING sweeps only: tracks raced, tracks won (every rival caught), and rivals caught against the rivals raced. */
  readonly drafting?: { readonly tracks: number; readonly won: number; readonly caught: number; readonly rivals: number };
}

/**
 * Spin-outs by the contact that preceded them: `car` only, `wall` only, `both`, or `none`. `afterCar` (car or both) and
 * `afterWall` (wall or both) count each kind whether or not the other came too.
 */
export interface SweepContactCounts {
  readonly car: number;
  readonly wall: number;
  readonly both: number;
  readonly none: number;
  readonly afterCar: number;
  readonly afterWall: number;
}

function countContacts(spinOuts: Iterable<SweepSpinOut>): SweepContactCounts {
  let car = 0, wall = 0, both = 0, none = 0;
  for (const spin of spinOuts) {
    if (spin.contact === "car") car++;
    else if (spin.contact === "wall") wall++;
    else if (spin.contact === "both") both++;
    else none++;
  }
  return { car, wall, both, none, afterCar: car + both, afterWall: wall + both };
}

export function summarizeSweep(results: readonly (SweepTrackResult | { readonly track: string; readonly error: string })[]): SweepTotals {
  let errors = 0, pairs = 0, tracksWithSpinOut = 0, pairsWithSpinOut = 0, spinOuts = 0, spinOutsAfterContact = 0;
  let wrongWayPairs = 0, wrongWaySeconds = 0, reversingSeconds = 0, flipResets = 0, nanPairs = 0, distance = 0;
  const allSpinOuts: SweepSpinOut[] = [];
  let overtake: { tracks: number; reached: number; overtakes: number; required: number } | undefined;
  let drafting: { tracks: number; won: number; caught: number; rivals: number } | undefined;
  for (const result of results) {
    if ("error" in result) {
      errors++;
      continue;
    }
    if (result.overtake) {
      overtake ??= { tracks: 0, reached: 0, overtakes: 0, required: 0 };
      overtake.tracks++;
      if (result.overtake.reached) overtake.reached++;
      overtake.overtakes += result.overtake.overtakes;
      overtake.required += result.overtake.required;
    }
    if (result.drafting) {
      drafting ??= { tracks: 0, won: 0, caught: 0, rivals: 0 };
      drafting.tracks++;
      if (result.drafting.won) drafting.won++;
      drafting.caught += result.drafting.caught;
      drafting.rivals += result.drafting.rivals;
    }
    if (result.cars.some(car => car.spinOuts.length > 0)) tracksWithSpinOut++;
    for (const car of result.cars) {
      pairs++;
      if (car.spinOuts.length) pairsWithSpinOut++;
      spinOuts += car.spinOuts.length;
      spinOutsAfterContact += car.spinOuts.filter(spin => spin.afterContact).length;
      allSpinOuts.push(...car.spinOuts);
      if (car.wrongWaySeconds > WRONG_WAY_PAIR_SECONDS) wrongWayPairs++;
      wrongWaySeconds += car.wrongWaySeconds;
      reversingSeconds += car.reversingSeconds;
      flipResets += car.flipResets;
      if (car.nan) nanPairs++;
      distance += car.distance;
    }
  }
  return {
    tracks: results.length, errors, pairs, tracksWithSpinOut, pairsWithSpinOut, spinOuts, spinOutsAfterContact,
    spinOutsByContact: countContacts(allSpinOuts), wrongWayPairs, wrongWaySeconds: round(wrongWaySeconds, 2), reversingSeconds: round(reversingSeconds, 2), flipResets,
    nanPairs, distance: round(distance, 1), ...(overtake ? { overtake } : {}), ...(drafting ? { drafting } : {}),
  };
}

export interface SweepCarTotals {
  readonly car: string;
  readonly pairs: number;
  readonly spinOuts: number;
  readonly spinOutsAfterContact: number;
  readonly spinOutsByContact: SweepContactCounts;
  readonly flipResets: number;
  readonly wrongWayPairs: number;
  readonly nanPairs: number;
  readonly distance: number;
}

/** Per-car totals over every track that raced, in order of each car's first appearance. */
export function summarizeSweepCars(
  results: readonly (SweepTrackResult | { readonly track: string; readonly error: string })[],
): SweepCarTotals[] {
  const byCar = new Map<string, {
    pairs: number; spinOuts: number; spinOutsAfterContact: number; contacts: SweepSpinOut[]; flipResets: number;
    wrongWayPairs: number; nanPairs: number; distance: number;
  }>();
  for (const result of results) {
    if ("error" in result) continue;
    for (const car of result.cars) {
      let entry = byCar.get(car.car);
      if (!entry) {
        entry = {
          pairs: 0, spinOuts: 0, spinOutsAfterContact: 0, contacts: [], flipResets: 0, wrongWayPairs: 0, nanPairs: 0,
          distance: 0,
        };
        byCar.set(car.car, entry);
      }
      entry.pairs++;
      entry.spinOuts += car.spinOuts.length;
      entry.spinOutsAfterContact += car.spinOuts.filter(spin => spin.afterContact).length;
      entry.contacts.push(...car.spinOuts);
      entry.flipResets += car.flipResets;
      if (car.wrongWaySeconds > WRONG_WAY_PAIR_SECONDS) entry.wrongWayPairs++;
      if (car.nan) entry.nanPairs++;
      entry.distance += car.distance;
    }
  }
  return [...byCar].map(([car, { contacts, ...entry }]) => ({
    car, pairs: entry.pairs, spinOuts: entry.spinOuts, spinOutsAfterContact: entry.spinOutsAfterContact,
    spinOutsByContact: countContacts(contacts), flipResets: entry.flipResets, wrongWayPairs: entry.wrongWayPairs,
    nanPairs: entry.nanPairs, distance: round(entry.distance, 1),
  }));
}
