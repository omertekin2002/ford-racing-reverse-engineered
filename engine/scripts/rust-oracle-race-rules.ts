// Runs the TypeScript engine's race rules (RaceManager, engine/src/game/raceManager.ts) on every installed track, for
// the Rust fr3-physics race oracle (rust/crates/fr3-physics/tests/race_oracle.rs) to repeat and compare bit for bit,
// one JSON line per scenario.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-race-rules.ts [game-dir] [--scenarios N] [--races] [track ...] > oracle-race-rules.jsonl
//
// Run it with Node 24 or later, as rust-oracle-drive.ts: the vehicle physics uses `**`.
//
// Lines:
// - {kind: "error", track, options, error}: a setup the constructor must reject (invalid laps, players, ids, mode
//   fields, OVERTAKE and DRAFTING rules, checkpoints, durations, too short a line), with the RangeError's message.
// - {kind: "rules", track, seed, options, grid, digests, dumps}: N scenarios per track (default 3), cycling through the
//   six modes with random options (field size, player slot, laps, checkpoints, intro and countdown lengths, start
//   progress, boost charges and duration, OVERTAKE rules and top speeds, DRAFTING rules, RULES.DAT limits, a ground
//   function). The
//   cars are synthetic: `seed` drives a mulberry32 generator that, frame by frame, picks the step length (including 0,
//   negative and NaN, and lengths that sum exactly to the wrong-way delay), each car's speed and progress (forwards,
//   sometimes backwards, sometimes jumping, sometimes exactly onto the finish line or a checkpoint), its lateral
//   offset and skewed heading, exact threshold speeds, dropped and duplicated observations and NaN values, boost requests and the controls
//   finishControl blends. In DRAFTING the player now and then chases a rival (snapped a drifting 3-23 m behind it and
//   up to 1.7 m to its side, so in and out of the slipstream window) and the player and a rival collide in bursts
//   (reportContact with impulses around the contact threshold, NaN, swapped and unknown ids, frames without a hit
//   inside and past the contact hold). The Rust test runs the same generator (scenarioFrame below) and must reach the
//   same state.
// - {kind: "race", track, options, digests, dumps} with --races: on every tenth track, a real race in the next mode:
//   VehiclePhysics cars on TrackSpatial held on their grid slots through the countdown, then each driven by a pure-
//   pursuit driver (only +, -, *, /, atan2 and hypot, so Rust computes the same inputs), observed through
//   queryProgress, recycled where OVERTAKE says, the player's controls blended by finishControl once it finishes,
//   until two seconds after the race finished. DRAFTING races run the track's DRTIME/DRMOD rules for the first car's
//   group at MEDIUM, and a caught rival stops being stepped and observed.
//
// Each frame's status (statusVector) is digested (32-bit FNV-1a over the little-endian IEEE 754 words); dumps hold
// the whole vector as hex bits every 200 frames and at the end. Options are written with numbers as hex bits too.

import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { resolveCarConfig, type RacingLine } from "../src/formats/databases.js";
import { sampleRacingLine, wrapTrackProgress, type CarControlOutput } from "../src/game/aiDriver.js";
import {
  DRAFTING_LAPS, OVERTAKE_LAPS, RaceManager, draftingRules, overtakeRules, type DraftingStatus, type GroundSampleFn,
  type RaceManagerOptions, type RaceMode, type RaceObservation, type RaceStanding,
} from "../src/game/raceManager.js";
import { installedSweepTracks, loadSweepTables, loadSweepTrack, SWEEP_LINEUP } from "../src/game/raceSweep.js";
import { gridHoldInput, holdOnGrid, lineLateralOffset, overtakeTopSpeed } from "../src/game/raceStep.js";
import type { DrivingInput } from "../src/input/inputManager.js";
import type { TrackSpatial } from "../src/physics/trackSpatial.js";
import { VehiclePhysics } from "../src/physics/vehiclePhysics.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const nodeMajor = Number(process.versions.node.split(".")[0]);
if (nodeMajor < 24) throw new Error(`rust-oracle-race-rules.ts needs Node 24 or later, not ${process.versions.node}`);

const args = process.argv.slice(2);
const races = args.includes("--races");
const scenariosAt = args.indexOf("--scenarios");
const scenarioCount = scenariosAt >= 0 ? Number(args[scenariosAt + 1]) : 3;
const positional = args.filter((arg, i) => !arg.startsWith("--") && !(scenariosAt >= 0 && i === scenariosAt + 1));
const root = positional[0] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const only = new Set(positional.slice(1).map(id => id.toUpperCase()));
const vfs = await NodeVfs.open(root);

const f64Bits = (value: number): string => {
  const view = new DataView(new ArrayBuffer(8));
  view.setFloat64(0, value, true);
  return view.getBigUint64(0, true).toString(16).padStart(16, "0");
};
const optBits = (value: number | undefined) => (value === undefined ? null : f64Bits(value));

async function write(line: object): Promise<void> {
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}

/** mulberry32, as in rust-oracle-track.ts; the Rust test has the same generator. */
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

const MODES: readonly RaceMode[] = ["RACING", "RACING_BOOST", "ELIMINATION", "RACELINE", "OVERTAKE", "DRAFTING"];
const PHASES = ["INTRO", "COUNTDOWN", "RACING", "FINISHED"];
const LABELS = ["3", "2", "1", "GO!"];
const opt = (value: number | null | undefined) => (value === null || value === undefined ? [0, 0] : [1, value]);

/** The synthetic ground: a height, nothing, or a non-finite height, depending on where. */
const syntheticGround: GroundSampleFn = (x, z) => {
  const h = (x * 0.37 - z * 0.11) % 7;
  if (h > 5) return undefined;
  if (h < -5) return { height: NaN };
  return h < 0 ? { height: h } : h;
};

/**
 * DRAFTING's status as numbers: the clock, the catches and the result, the followed rival (its slot, bar and whether
 * it is followed, or -1) and every catch (slot and race time). rust-oracle-ai.ts writes the same.
 */
function draftingVector(d: DraftingStatus, slot: (id: string) => number): number[] {
  return [
    d.timeLimit, d.timeLeft, d.caught, d.rivals, d.result === null ? 0 : d.result === "WON" ? 1 : 2,
    ...(d.target ? [slot(d.target.id), d.target.power, Number(d.target.following)] : [-1, 0, 0]),
    ...d.catches.flatMap(c => [slot(c.id), c.time]),
  ];
}

/** The race's whole visible state, as numbers: what every frame's digest covers. */
function statusVector(race: RaceManager, ids: readonly string[]): number[] {
  const slot = (id: string) => ids.indexOf(id);
  const label = race.countdownLabel;
  const values = [PHASES.indexOf(race.phase), race.phaseElapsed, label === null ? -1 : LABELS.indexOf(label),
    Number(race.canMove), race.elapsedRaceTime, race.racingCount, Number(race.finalStandings !== undefined)];
  for (const s of race.standings as readonly RaceStanding[]) {
    values.push(slot(s.id), s.place, s.progress, s.lap, s.completedLaps, s.lapTime, ...opt(s.bestLapTime),
      s.totalRaceTime, ...opt(s.finishTime), Number(s.wrongWay), s.boostCharges, Number(s.boostActive),
      ...opt(s.eliminatedOnLap));
  }
  values.push(race.eliminations.length);
  for (const e of race.eliminations) values.push(slot(e.id), e.lap, e.place, Number(e.isPlayer));
  const overtake = race.overtake;
  if (overtake) {
    values.push(1, overtake.timeLimit, overtake.timeLeft, overtake.overtakes, overtake.required,
      overtake.result === null ? 0 : overtake.result === "WON" ? 1 : 2, overtake.recycles);
  } else {
    values.push(0);
  }
  // DRAFTING only, so the other modes' vectors (and digests) stay as they were.
  const drafting = race.drafting;
  if (drafting) values.push(...draftingVector(drafting, slot));
  for (const id of ids) {
    values.push(Number(race.isEliminated(id)), Number(race.canStartBoost(id)));
    const raceline = race.raceline(id);
    if (raceline) values.push(1, raceline.energy, Number(raceline.onLine), raceline.lapShare, ...opt(raceline.lastLapShare));
    else values.push(0);
  }
  return values;
}

function gridVector(race: RaceManager): number[] {
  const values: number[] = [];
  for (const g of race.grid) values.push(...g.position, ...g.forward, ...g.rotation, g.track.u, g.track.lateralOffset, g.progress);
  const rules = race.overtakeRules;
  if (rules) values.push(rules.timeLimit, rules.required, rules.startSpacing, rules.raceSpacing, rules.aiMod);
  const drafting = race.draftingRules;
  if (drafting) values.push(drafting.timeLimit, drafting.aiPower);
  return values;
}

const controlValues = (c: CarControlOutput) =>
  [c.throttle, c.brake, c.steer, Number(c.handbrake), Number(c.boost), c.powerMultiplier, c.driveDirection];

/** The options as the Rust test rebuilds them; ground 0 is none, 1 the synthetic ground, 2 the track's. */
function encodeOptions(options: RaceManagerOptions, ground: number): object {
  return {
    mode: options.mode,
    laps: f64Bits(options.laps),
    entrants: options.entrants.map(e => [e.id, e.carId, Number(e.isPlayer === true), optBits(e.topSpeed)]),
    rule: options.rule ? [optBits(options.rule.MIN_CARS), optBits(options.rule.MAX_CARS), optBits(options.rule.MAX_LAPS)] : null,
    startU: optBits(options.startU),
    checkpoints: options.checkpoints ? options.checkpoints.map(f64Bits) : null,
    intro: optBits(options.introSeconds),
    countdown: optBits(options.countdownStepSeconds),
    boostCharges: optBits(options.boostChargesPerLap),
    boostDuration: optBits(options.boostDuration),
    overtake: options.overtake
      ? [options.overtake.timeLimit, options.overtake.required, options.overtake.startSpacing, options.overtake.raceSpacing,
        options.overtake.aiMod].map(f64Bits)
      : null,
    drafting: options.drafting ? [options.drafting.timeLimit, options.drafting.aiPower].map(f64Bits) : null,
    ground,
  };
}

const pick = <T>(next: () => number, values: readonly T[]): T => values[Math.floor(next() * values.length)]!;

/** Random options for a scenario in `mode`. */
function scenarioOptions(line: RacingLine, mode: RaceMode, next: () => number): { options: RaceManagerOptions; ground: number } {
  const fixed = mode === "ELIMINATION" || mode === "RACELINE" || mode === "OVERTAKE" || mode === "DRAFTING";
  const count = fixed ? 6 : 2 + Math.floor(next() * 7);
  const player = Math.floor(next() * count);
  const laps = mode === "ELIMINATION" ? 3 : mode === "OVERTAKE" ? OVERTAKE_LAPS : 1 + Math.floor(next() * 4);
  const entrants = Array.from({ length: count }, (_, i) => {
    const topSpeed = next() < 0.3 ? undefined : 20 + next() * 60;
    return { id: `car-${i}`, carId: `CAR_${i}`, isPlayer: i === player, ...(topSpeed === undefined ? {} : { topSpeed }) };
  });
  const checkpoints = pick(next, [undefined, [0.5], [0.25, 0.5, 0.75, 0.5], [], [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9], [0.65, 0.3]]);
  const introSeconds = pick(next, [undefined, 0, 1.4, 0.3]);
  const countdownStepSeconds = pick(next, [undefined, 2.9 / 3, 0.25]);
  const startU = pick(next, [undefined, 0.02, 0.97, 0.5, -0.3, 1.7]);
  const boostChargesPerLap = pick(next, [undefined, 2, 0, 1.7, -1]);
  const boostDuration = pick(next, [undefined, 0, 2.5, 6]);
  const ground = next() < 0.5 ? 0 : 1;
  const rule = next() < 0.3 ? { MIN_CARS: 2, MAX_CARS: 8, MAX_LAPS: 99 } : undefined;
  const overtake = mode === "OVERTAKE" ? {
    timeLimit: 30 + next() * 90,
    required: pick(next, [1, 3, 4.5, 8, 2.4]),
    startSpacing: pick(next, [5, 30, 120, 1e4]),
    raceSpacing: pick(next, [2, 20, 60]),
    aiMod: 1,
  } : undefined;
  // DRAFTING: clocks from too short for one catch to plenty for five; the power only rides along.
  const drafting = mode === "DRAFTING" ? { timeLimit: pick(next, [4, 9.5, 15, 30]), aiPower: next() * 1.2 } : undefined;
  const options: RaceManagerOptions = {
    line, entrants, laps, mode,
    ...(rule ? { rule } : {}),
    ...(ground === 1 ? { ground: syntheticGround } : {}),
    ...(startU === undefined ? {} : { startU }),
    ...(checkpoints === undefined ? {} : { checkpoints }),
    ...(introSeconds === undefined ? {} : { introSeconds }),
    ...(countdownStepSeconds === undefined ? {} : { countdownStepSeconds }),
    ...(boostChargesPerLap === undefined ? {} : { boostChargesPerLap }),
    ...(boostDuration === undefined ? {} : { boostDuration }),
    ...(overtake ? { overtake } : {}),
    ...(drafting ? { drafting } : {}),
  };
  return { options, ground };
}

interface SyntheticCar { u: number; lat: number; speed: number; reverse: number; pace: number }

/**
 * DRAFTING's synthetic driving: the player's slot, the rival it chases (frames left, the gap behind it in metres and
 * the lateral offset from its line) and the contact burst under way (frames left and the rival hit).
 */
interface Chase { player: number; target: number; left: number; gap: number; lat: number; contactLeft: number; contactWith: number }

const IMPULSES = [50, 50.000001, 49.99, 120, 0, NaN, 300, 75];

/**
 * DRAFTING, before the cars move: maybe start or drift a chase, and maybe start a contact burst. Returns the contacts
 * to report this frame, as [a, b, impulse] with ids (unknown ones too).
 */
function chaseFrame(chase: Chase, race: RaceManager, ids: readonly string[], next: () => number): [string, string, number][] {
  const a = next(), b = next(), c = next(), d = next(), e = next();
  const rivals = ids.flatMap((id, i) => (i !== chase.player && !race.isEliminated(id) ? [i] : []));
  if (chase.left > 0) {
    chase.left--;
    chase.gap += (b - 0.5) * 0.4;
    chase.lat += (c - 0.5) * 0.1;
    if (race.isEliminated(ids[chase.target]!)) chase.left = 0;
  } else if (a < 0.05 && rivals.length > 0) {
    chase.target = rivals[Math.floor(b * rivals.length)]!;
    chase.gap = 3 + c * 20;
    chase.lat = (a * 20 - 0.5) * 3.4;
    chase.left = 120 + Math.floor(c * 400);
  }
  const contacts: [string, string, number][] = [];
  if (chase.contactLeft > 0) {
    chase.contactLeft--;
    // Most frames of a burst hit; the others leave a gap the hold must cover (or not, when the burst is long).
    if (d < 0.8) {
      const impulse = IMPULSES[Math.floor(e * IMPULSES.length)]!;
      const pair: [string, string] = [ids[chase.player]!, ids[chase.contactWith]!];
      contacts.push(e < 0.5 ? [pair[0], pair[1], impulse] : [pair[1], pair[0], impulse]);
    }
  } else if (d < 0.04 && rivals.length > 0) {
    chase.contactLeft = 1 + Math.floor(e * 40);
    chase.contactWith = chase.left > 0 && e < 0.5 ? chase.target : rivals[Math.floor(e * rivals.length)]!;
  }
  // Now and then a hit between two rivals, or with a car that is not in the race: both do nothing.
  if (d > 0.99) contacts.push([ids[Math.floor(e * ids.length)]!, e < 0.3 ? "nobody" : ids[(Math.floor(e * ids.length) + 1) % ids.length]!, 500]);
  return contacts;
}

/**
 * One synthetic frame: the step length, the observations, a boost request and the controls finishControl blends, then
 * the update and the recycles. Returns the frame's values. The Rust test's `scenario_frame` mirrors it call for call.
 */
/** Exact progress values a synthetic car can jump to (from the start line), and exact speeds it can report. */
const SNAPS = [0, 0.3, 0.65, 0.5, 0.25, 0.75];
const SPEEDS = [1, 5, 0, 1.0000001];

function scenarioFrame(
  race: RaceManager, line: RacingLine, ids: readonly string[], cars: SyntheticCar[], next: () => number, replenished: number[],
  start: number, chase: Chase | undefined,
): number[] {
  const r = next();
  const dt = r < 0.005 ? NaN : r < 0.01 ? -1 / 60 : r < 0.02 ? 0 : r < 0.04 ? 0.5 : r < 0.05 ? 0.225 : r < 0.055 ? 0.45
    : r < 0.3 ? 1 / 30 : 1 / 60;
  const contacts = chase ? chaseFrame(chase, race, ids, next) : [];
  const moving = race.canMove;
  const step = Number.isFinite(dt) ? Math.max(0, dt) : 0;
  const observations: RaceObservation[] = [];
  cars.forEach((car, i) => {
    const a = next(), b = next(), c = next(), d = next(), e = next(), f = next();
    car.speed = moving ? Math.min(car.pace * 1.3, Math.max(0, car.speed + (car.pace - car.speed) * 0.05 + (a - 0.5) * 3)) : 0;
    if (car.reverse > 0) car.reverse--;
    else if (b < 0.002) car.reverse = 30 + Math.floor(c * 90);
    if (moving) {
      const direction = car.reverse > 0 ? -1 : 1;
      car.u = wrapTrackProgress(car.u + direction * car.speed * step / line.length);
      if (b > 0.9985) car.u = wrapTrackProgress(car.u + (c - 0.5) * 0.1);
      // Now and then exactly onto the finish line or a common checkpoint, measured from the start.
      if (f < 0.004) car.u = wrapTrackProgress(start + SNAPS[Math.floor(f * 1500)]!);
    }
    car.lat = Math.max(-14, Math.min(14, car.lat + (d - 0.5) * 0.8));
    // Now and then exactly RACELINE_TOLERANCE off the racing line.
    if (e < 0.01) {
      const sample = sampleRacingLine(line, car.u, 0, true);
      car.lat = Math.max(-sample.halfWidth, Math.min(sample.halfWidth, sample.offset)) + (e < 0.005 ? 2.5 : -2.5);
    }
    // DRAFTING: the chasing player sits behind its target (where the target is now: moved already if it comes first).
    if (chase && chase.left > 0 && i === chase.player) {
      const target = cars[chase.target]!;
      car.u = wrapTrackProgress(target.u - chase.gap / line.length);
      car.lat = target.lat + chase.lat;
    }
    if (c < 0.01) return;
    const { forward } = sampleRacingLine(line, car.u, 0, false);
    const sign = car.reverse > 0 && d < 0.8 ? -1 : 1;
    // The heading, skewed up to about 70 degrees off the line's.
    const skew = (e - 0.5) * 6;
    const speed = d < 0.003 ? NaN : d < 0.01 ? SPEEDS[Math.floor(d * 1000) % SPEEDS.length]! : car.speed;
    observations.push({
      id: ids[i]!,
      car: {
        position: [0, 0, 0], forward: [forward[0] * sign + skew * forward[2], forward[1], forward[2] * sign - skew * forward[0]], speed,
      },
      track: { u: c > 0.996 ? NaN : car.u, lateralOffset: d > 0.997 ? NaN : car.lat },
    });
  });
  if (next() < 0.02 && observations.length > 0) {
    const first = observations[0]!;
    observations.push({ ...first, track: { u: wrapTrackProgress(first.track.u + 0.01), lateralOffset: first.track.lateralOffset } });
  }
  const values: number[] = [];
  if (next() < 0.08) {
    const target = Math.floor(next() * (ids.length + 1));
    values.push(target, Number(race.tryBoost(ids[target] ?? "nobody")));
  }
  const player: CarControlOutput = {
    throttle: next(), brake: next(), steer: next() * 2 - 1, handbrake: next() < 0.5, boost: true, powerMultiplier: 1, driveDirection: 1,
  };
  const ai: CarControlOutput = {
    throttle: next(), brake: next(), steer: next() * 2 - 1, handbrake: next() < 0.5, boost: false, powerMultiplier: 1.2,
    driveDirection: next() < 0.3 ? -1 : 1,
  };
  replenished.length = 0;
  for (const [a, b, impulse] of contacts) race.reportContact(a, b, impulse);
  race.update(dt, observations);
  for (const recycle of race.takeRecycles()) {
    const slot = ids.indexOf(recycle.id);
    const car = cars[slot]!;
    car.u = recycle.u;
    car.speed = recycle.speed;
    car.reverse = 0;
    values.push(slot, recycle.u, recycle.progress, ...recycle.position, ...recycle.forward, recycle.yaw, recycle.speed);
  }
  values.push(replenished.length, ...replenished);
  values.push(...controlValues(race.finishControl(player, ai)));
  values.push(...statusVector(race, ids));
  return values;
}

const maxScenarioFrames = 9000;

async function runScenario(track: string, line: RacingLine, seed: number, mode: RaceMode): Promise<void> {
  const next = random(seed);
  const scenario = scenarioOptions(line, mode, next);
  const { ground } = scenario;
  const ids = scenario.options.entrants.map(e => e.id);
  const replenished: number[] = [];
  const options: RaceManagerOptions = {
    ...scenario.options, onBoostReplenished: (id, charges) => replenished.push(ids.indexOf(id), charges),
  };
  let race: RaceManager;
  try {
    race = new RaceManager(options);
  } catch (error) {
    await write({ kind: "error", track, options: encodeOptions(options, ground), error: (error as Error).message });
    return;
  }
  const lapSeconds = 20 + 10 * next();
  const cars: SyntheticCar[] = race.grid.map((g, i) => ({
    u: g.track.u, lat: g.track.lateralOffset, speed: 0, reverse: 0,
    pace: line.length / lapSeconds * (options.entrants[i]!.isPlayer ? 1.08 : 0.9 + 0.2 * next()),
  }));
  const chase: Chase | undefined = mode === "DRAFTING"
    ? { player: options.entrants.findIndex(e => e.isPlayer), target: 0, left: 0, gap: 0, lat: 0, contactLeft: 0, contactWith: 0 }
    : undefined;
  const digests: string[] = [];
  const dumps: [number, string[]][] = [];
  let values: number[] = [];
  for (let frame = 0; frame < maxScenarioFrames; frame++) {
    values = scenarioFrame(race, line, ids, cars, next, replenished, options.startU ?? 0, chase);
    digests.push(digest(values));
    if (frame % 200 === 0) dumps.push([frame, values.map(f64Bits)]);
    if (race.phase === "FINISHED" && race.phaseElapsed > 1) break;
  }
  dumps.push([digests.length - 1, values.map(f64Bits)]);
  await write({
    kind: "rules", track, seed, options: encodeOptions(options, ground), grid: gridVector(race).map(f64Bits),
    phase: race.phase, raceTime: race.elapsedRaceTime, overtake: race.overtake ?? null, drafting: race.drafting ?? null,
    digests, dumps,
  });
}

/** Setups the constructor must reject, built from a valid six-car race on `line`. */
function invalidSetups(line: RacingLine): RaceManagerOptions[] {
  const entrants = Array.from({ length: 6 }, (_, i) => ({ id: `car-${i}`, carId: `CAR_${i}`, isPlayer: i === 0 }));
  const rules = { timeLimit: 60, required: 3, startSpacing: 30, raceSpacing: 20, aiMod: 1 };
  const draft = { timeLimit: 30, aiPower: 0.95 };
  const base: RaceManagerOptions = { line, entrants, laps: 3, mode: "RACING" };
  return [
    { ...base, laps: 0 }, { ...base, laps: 2.5 }, { ...base, laps: NaN }, { ...base, laps: Infinity },
    { ...base, laps: 5, rule: { MIN_CARS: 1, MAX_CARS: 8, MAX_LAPS: 4 } },
    { ...base, rule: { MIN_CARS: 7, MAX_CARS: 8, MAX_LAPS: 99 } },
    { ...base, rule: { MIN_CARS: 1, MAX_CARS: 5, MAX_LAPS: 99 } },
    { ...base, entrants: entrants.map(e => ({ ...e, isPlayer: true })) },
    { ...base, entrants: entrants.map(e => ({ ...e, isPlayer: false })) },
    { ...base, entrants: entrants.map((e, i) => ({ ...e, id: i === 3 ? "car-1" : e.id })) },
    { ...base, entrants: [] },
    { ...base, mode: "ELIMINATION", entrants: entrants.slice(0, 5) },
    { ...base, mode: "ELIMINATION", laps: 2 },
    { ...base, mode: "RACELINE", entrants: entrants.slice(0, 5) },
    { ...base, mode: "OVERTAKE", laps: 1, entrants: entrants.slice(0, 5), overtake: rules },
    { ...base, mode: "OVERTAKE", laps: 1 },
    { ...base, mode: "OVERTAKE", laps: 1, overtake: { ...rules, timeLimit: 0 } },
    { ...base, mode: "OVERTAKE", laps: 1, overtake: { ...rules, timeLimit: NaN } },
    { ...base, mode: "OVERTAKE", laps: 1, overtake: { ...rules, required: 0.5 } },
    { ...base, mode: "OVERTAKE", laps: 1, overtake: { ...rules, startSpacing: NaN } },
    { ...base, mode: "OVERTAKE", laps: 1, overtake: { ...rules, raceSpacing: Infinity } },
    { ...base, checkpoints: [0] }, { ...base, checkpoints: [1] }, { ...base, checkpoints: [0.5, NaN] },
    { ...base, checkpoints: [-0, 0.5] }, { ...base, checkpoints: [0.4, 1.2] },
    { ...base, introSeconds: NaN }, { ...base, introSeconds: Infinity }, { ...base, countdownStepSeconds: 0 },
    { ...base, countdownStepSeconds: -1 }, { ...base, countdownStepSeconds: Infinity },
    { ...base, line: { ...line, points: line.points.slice(0, 2) } },
    { ...base, line: { ...line, length: -1 } },
    { ...base, line: { ...line, length: NaN } },
    // Valid, for contrast: negative intro is clamped, and a large rule passes.
    { ...base, introSeconds: -3, rule: { MIN_CARS: 6, MAX_CARS: 6, MAX_LAPS: 3 } },
    { ...base, mode: "DRAFTING", laps: 1, entrants: entrants.slice(0, 5), drafting: draft },
    { ...base, mode: "DRAFTING", laps: 1 },
    { ...base, mode: "DRAFTING", laps: 1, drafting: { ...draft, timeLimit: 0 } },
    { ...base, mode: "DRAFTING", laps: 1, drafting: { ...draft, timeLimit: -30 } },
    { ...base, mode: "DRAFTING", laps: 1, drafting: { ...draft, timeLimit: NaN } },
    { ...base, mode: "DRAFTING", laps: 1, drafting: { ...draft, timeLimit: Infinity } },
    // Valid: the power is not checked, and laps are free.
    { ...base, mode: "DRAFTING", laps: 2, drafting: { timeLimit: 0.5, aiPower: NaN } },
  ];
}

// ---- Real races (--races) ----

const raceDt = 1 / 60;

/** The pure-pursuit driver: steer at a point ahead on the racing line, slow for the turn further ahead. */
function pursuit(line: RacingLine, segment: number, car: VehiclePhysics, lane: number): { throttle: number; brake: number; steer: number } {
  const s = car.state;
  const points = line.points;
  const count = points.length;
  const spacing = line.length / count;
  const speed = s.speedMps;
  const target = points[(segment + Math.floor((12 + speed * 0.7) / spacing) + 1) % count]!;
  const here = points[segment % count]!;
  const corner = points[(segment + Math.floor((30 + speed * 1.6) / spacing) + 1) % count]!;
  const lateralLength = Math.hypot(target.lateral[0], target.lateral[2]) || 1;
  const tx = target.position[0] + target.lateral[0] / lateralLength * lane - s.position[0];
  const tz = target.position[2] + target.lateral[2] / lateralLength * lane - s.position[2];
  let error = Math.atan2(tx, tz) - Math.atan2(s.forward[0], s.forward[2]);
  while (error > Math.PI) error -= 2 * Math.PI;
  while (error < -Math.PI) error += 2 * Math.PI;
  const norm = Math.hypot(here.forward[0], here.forward[2]) * Math.hypot(corner.forward[0], corner.forward[2]) || 1;
  const dot = Math.max(0, (here.forward[0] * corner.forward[0] + here.forward[2] * corner.forward[2]) / norm);
  const dot2 = dot * dot;
  const targetSpeed = 14 + 62 * dot2 * dot2;
  return {
    throttle: speed < targetSpeed ? 1 : 0.2,
    brake: speed > targetSpeed + 6 ? 1 : 0,
    steer: Math.max(-1, Math.min(1, 1.8 * error)),
  };
}

const driving = (c: { throttle: number; brake: number; steer: number; handbrake?: boolean }): DrivingInput => ({
  throttle: c.throttle, brake: c.brake, steer: c.steer, handbrake: c.handbrake ?? false, boost: false,
  gearUpPressed: false, gearDownPressed: false, cameraNextPressed: false, lookBack: false, pausePressed: false,
  resetPressed: false, isAnalogSteer: true,
});
const toControl = (c: { throttle: number; brake: number; steer: number }): CarControlOutput =>
  ({ ...c, handbrake: false, boost: false, powerMultiplier: 1, driveDirection: 1 });

async function runRace(
  track: string, spatial: TrackSpatial, line: RacingLine, mode: RaceMode, tables: Awaited<ReturnType<typeof loadSweepTables>>,
): Promise<void> {
  const configs = SWEEP_LINEUP.map(id => resolveCarConfig(tables.vehicles, id));
  const ground: GroundSampleFn = (x, z) => {
    const p = spatial.queryProgress(x, z);
    const h = spatial.queryGround(x, p.point[1] + 4, z);
    return h.hit ? h.height : p.point[1];
  };
  let overtake;
  if (mode === "OVERTAKE") {
    try {
      overtake = overtakeRules(tables.overtake, track, configs[0]!.car.fields.TIME_CAR_GROUP_TYPE, "MEDIUM");
    } catch {
      overtake = { timeLimit: 90, required: 4, startSpacing: 30, raceSpacing: 25, aiMod: 1 };
    }
  }
  const drafting = mode === "DRAFTING"
    ? draftingRules(tables.drafting, track, configs[0]!.car.fields.TIME_CAR_GROUP_TYPE, "MEDIUM", tables.game.difficulty.MEDIUM)
    : undefined;
  const options: RaceManagerOptions = {
    line, mode, ground, startU: 0.02, introSeconds: 1.4, countdownStepSeconds: 2.9 / 3,
    laps: mode === "ELIMINATION" ? 3 : mode === "OVERTAKE" ? OVERTAKE_LAPS : mode === "DRAFTING" ? DRAFTING_LAPS : 2,
    entrants: configs.map((config, i) => {
      const topSpeed = mode === "OVERTAKE" ? overtakeTopSpeed(config) : undefined;
      return { id: i === 0 ? "player" : `ai-${i}`, carId: config.car.id, isPlayer: i === 0, ...(topSpeed === undefined ? {} : { topSpeed }) };
    }),
    ...(overtake ? { overtake } : {}),
    ...(drafting ? { drafting } : {}),
  };
  const race = new RaceManager(options);
  const ids = options.entrants.map(e => e.id);
  const cars = configs.map(config => new VehiclePhysics(config, spatial, {}));
  cars.forEach((car, i) => holdOnGrid(car, race.grid[i]!));
  const lanes = ids.map((_, i) => (i % 3 - 1) * 1.5);
  const stuck = ids.map(() => 0);
  const digests: string[] = [];
  const dumps: [number, string[]][] = [];
  let values: number[] = [];
  let progress = cars.map(car => spatial.queryProgress(car.state.position[0], car.state.position[2]));
  for (let frame = 0; frame < 60 * 600; frame++) {
    const boostAsk: number[] = [];
    cars.forEach((car, i) => {
      if (i > 0 && race.isEliminated(ids[i]!)) return;
      if (!race.canMove) {
        car.step(raceDt, gridHoldInput(i === 0 ? 0.8 : 0.45));
        holdOnGrid(car, race.grid[i]!);
        return;
      }
      const segment = progress[i]!.segmentIndex;
      let control = toControl(pursuit(line, segment, car, lanes[i]!));
      if (i === 0) {
        const ai = pursuit(line, segment, car, 0);
        control = race.finishControl(control, toControl({ ...ai, throttle: ai.throttle * 0.6 }));
      }
      stuck[i] = car.state.speedMps < 1.5 ? stuck[i]! + raceDt : 0;
      if (stuck[i]! > 3) {
        car.resetToTrack();
        stuck[i] = 0;
      }
      car.step(raceDt, driving(control));
      if ((mode === "RACING_BOOST" || mode === "RACELINE") && (frame + i * 37) % 240 === 0) boostAsk.push(i, Number(race.tryBoost(ids[i]!)));
    });
    progress = cars.map(car => spatial.queryProgress(car.state.position[0], car.state.position[2]));
    const observations: RaceObservation[] = cars.flatMap((car, i) => (i > 0 && race.isEliminated(ids[i]!) ? [] : [{
      id: ids[i]!,
      car: { position: car.state.position, forward: car.state.forward, speed: car.state.speedMps },
      track: { u: progress[i]!.interpolant, lateralOffset: lineLateralOffset(line, progress[i]!) },
    }]));
    race.update(raceDt, observations);
    values = [...boostAsk];
    for (const recycle of race.takeRecycles()) {
      const i = ids.indexOf(recycle.id);
      const [x, y, z] = recycle.position;
      cars[i]!.placeRolling([x, y + 0.05, z], recycle.yaw, recycle.speed);
      values.push(i, recycle.u, recycle.progress, ...recycle.position, recycle.yaw, recycle.speed);
    }
    values.push(...statusVector(race, ids));
    for (const car of cars) values.push(...car.state.position, car.state.speedMps);
    digests.push(digest(values));
    if (frame % 200 === 0) dumps.push([frame, values.map(f64Bits)]);
    if (race.phase === "FINISHED" && race.phaseElapsed >= 2) break;
  }
  dumps.push([digests.length - 1, values.map(f64Bits)]);
  const standings = race.standings.map(s => [s.id, s.carId, s.place, s.completedLaps, s.finishTime, s.bestLapTime, s.eliminatedOnLap ?? null]);
  await write({
    kind: "race", track, options: encodeOptions(options, 2), grid: gridVector(race).map(f64Bits), phase: race.phase,
    raceTime: race.elapsedRaceTime, overtake: race.overtake ?? null, drafting: race.drafting ?? null, standings, digests, dumps,
  });
}

const tables = await loadSweepTables(vfs);
const tracks = installedSweepTracks(vfs, tables).filter(id => only.size === 0 || only.has(id));
for (const [trackIndex, id] of tracks.entries()) {
  const loaded = await loadSweepTrack(vfs, tables, id);
  const line = loaded.line;
  if (trackIndex < 3) {
    for (const options of invalidSetups(line)) {
      try {
        new RaceManager(options);
        await write({ kind: "error", track: id, options: encodeOptions(options, 0), error: null, line: options.line === line ? null : [options.line.points.length, f64Bits(options.line.length)] });
      } catch (error) {
        await write({ kind: "error", track: id, options: encodeOptions(options, 0), error: (error as Error).message, line: options.line === line ? null : [options.line.points.length, f64Bits(options.line.length)] });
      }
    }
  }
  for (let s = 0; s < scenarioCount; s++) {
    await runScenario(id, line, (0x5bd1e995 ^ (trackIndex * 977 + s * 131)) >>> 0, MODES[(trackIndex + 2 * s) % MODES.length]!);
  }
  if (races && trackIndex % 10 === 0) await runRace(id, loaded.spatial, line, MODES[(trackIndex / 10) % MODES.length]!, tables);
}
