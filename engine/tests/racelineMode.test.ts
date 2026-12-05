// RACELINE (issue #195): the player's boost energy charged on the racing line, spending it, the lap's on-line share,
// the AI's AI_RACELINE_POWER_BOOST, the HUD's bar and percentage, and the racing-line ribbon.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { buildRaceHudInput, playerDrivingInput, racelineSnapshot, type RaceHudSource } from "../src/app";
import { resolveCarConfig, type RacingLine } from "../src/formats/databases";
import { AiDriver, sampleRacingLine, wrapTrackProgress, type GameDataDifficulty } from "../src/game/aiDriver";
import {
  aiPowerMultiplier, RACELINE_CARS, RACELINE_CHARGE_SECONDS, RACELINE_RIBBON_END, RACELINE_RIBBON_OFF,
  RACELINE_RIBBON_ON, RACELINE_RIBBON_START, RACELINE_RIBBON_WIDTH, RACELINE_TOLERANCE, RaceManager,
  racingLineDistance, racingLineOffset, racingLineRibbon, type RaceEntrant, type RaceObservation,
} from "../src/game/raceManager";
import { EMPTY_DRIVING } from "../src/game/raceStep";
import { loadSweepTables, loadSweepTrack, runSweepTrack } from "../src/game/raceSweep";
import { VehiclePhysics } from "../src/physics/vehiclePhysics";
import { MAX_RIBBON_VERTICES } from "../src/render/sceneRenderer";
import { buildHudDrawList, racelineBoostInput, racelinePercentText } from "../src/ui/hudModel";
import { NodeVfs } from "../src/vfs/nodeVfs";

/** A flat circle whose racing line sits `offset` metres off the corridor centre. */
function circuit(radius = 100, offset = 0): RacingLine {
  return {
    version: 1, creationDate: "synthetic", timestamp: 0, sceneName: "Practice", tolerance: 0,
    reverse: false, length: 2 * Math.PI * radius, edgeModifier: 0, flyingLapStartInterpolant: 0, metadata: {},
    points: Array.from({ length: 80 }, (_, i) => {
      const a = i * 2 * Math.PI / 80;
      return {
        position: [radius * (1 - Math.cos(a)), 0, radius * Math.sin(a)],
        forward: [Math.sin(a), 0, Math.cos(a)], lateral: [Math.cos(a), 0, -Math.sin(a)],
        width: 16, offset, curvatureRadius: radius,
      };
    }),
  };
}

const ids = ["p", "a1", "a2", "a3", "a4", "a5"] as const;
const entrants: RaceEntrant[] = ids.map((id, slot) => ({ id, carId: `car-${slot}`, isPlayer: id === "p" }));

function racelineRace(line: RacingLine, laps = 3): RaceManager {
  const race = new RaceManager({ line, entrants, laps, mode: "RACELINE", introSeconds: 0, boostDuration: 7 });
  race.update(3, []); // countdown to GO
  assert.equal(race.phase, "RACING");
  return race;
}

/** The player at lap progress `progress` (laps from the start line), `lateral` metres off the corridor centre. */
function player(line: RacingLine, race: RaceManager, progress: number, lateral: number, speed = 20): RaceObservation {
  const u = wrapTrackProgress(race.grid[0]!.track.u - race.grid[0]!.progress + progress);
  const { position, forward } = sampleRacingLine(line, u, lateral, false);
  return { id: "p", car: { position, forward, speed }, track: { u, lateralOffset: lateral } };
}

/** Drive the player from `from` to `to` laps of progress in `frames` frames of `dt`, `lateral` off the centre. */
function drive(line: RacingLine, race: RaceManager, from: number, to: number, frames: number, lateral: number, dt = 0.1,
  speed = 20): void {
  for (let i = 1; i <= frames; i++) race.update(dt, [player(line, race, from + (to - from) * i / frames, lateral, speed)]);
}

test("RACELINE is a six-car race; the player alone has line energy", () => {
  const line = circuit();
  assert.equal(RACELINE_CARS, 6);
  assert.throws(() => new RaceManager({ line, entrants: entrants.slice(0, 5), laps: 3, mode: "RACELINE" }), /6 cars/);
  const race = racelineRace(line, 12);
  assert.deepEqual(race.raceline("p"), { energy: 0, onLine: false, lapShare: 0, lastLapShare: null });
  assert.equal(race.raceline("a1"), undefined, "AI cars never charge");
  assert.equal(new RaceManager({ line, entrants, laps: 3, mode: "RACING" }).raceline("p"), undefined);
});

test("energy rises only on the line, moving forward, at one bar per RACELINE_CHARGE_SECONDS", () => {
  const line = circuit();
  const race = racelineRace(line, 12);
  const energy = () => race.raceline("p")!.energy;
  drive(line, race, 0.02, 0.06, 40, 0); // 4 s on the line
  assert.ok(Math.abs(energy() - 4 / RACELINE_CHARGE_SECONDS) < 1e-9, String(energy()));
  assert.equal(race.raceline("p")!.onLine, true);
  const before = energy();
  drive(line, race, 0.06, 0.1, 20, 6); // 2 s six metres off it
  assert.equal(energy(), before);
  assert.equal(race.raceline("p")!.onLine, false);
  drive(line, race, 0.1, 0.11, 10, 0, 0.1, 2); // on the line, but crawling
  assert.equal(energy(), before, "below RACELINE_MIN_SPEED nothing charges");
  drive(line, race, 0.11, 0.1, 10, 0); // on the line, but going backwards
  assert.equal(energy(), before, "reversing charges nothing");
  drive(line, race, 0.1, 0.3, 100, 0); // 10 s more on the line: the bar fills and stops at full
  assert.equal(energy(), 1);
});

test("the tolerance is measured from the authored racing line, not the corridor centre", () => {
  const line = circuit(100, 3);
  const at = (lateralOffset: number) => racingLineDistance(line, { u: 0.25, lateralOffset });
  assert.ok(Math.abs(at(3)) < 1e-9);
  assert.equal(racingLineOffset(line, { u: 0.25, lateralOffset: 1 }), -2, "signed along the lateral axis");
  assert.ok(Math.abs(at(0) - 3) < 1e-9);
  assert.ok(at(3 + RACELINE_TOLERANCE - 0.01) <= RACELINE_TOLERANCE);
  assert.ok(at(3 - RACELINE_TOLERANCE - 0.01) > RACELINE_TOLERANCE);
  const race = racelineRace(line, 12);
  drive(line, race, 0.02, 0.04, 10, 3 + 2.4);
  assert.equal(race.raceline("p")!.onLine, true);
  assert.ok(race.raceline("p")!.energy > 0);
  drive(line, race, 0.04, 0.06, 10, 0);
  assert.equal(race.raceline("p")!.onLine, false, "the corridor centre is 3 m off this line");
});

test("a full bar buys one burn: the boost key spends it, no charging while it burns", () => {
  const line = circuit();
  const race = racelineRace(line, 12);
  assert.equal(race.canStartBoost("p"), false);
  assert.equal(race.tryBoost("p"), false, "an empty bar buys nothing");
  drive(line, race, 0.02, 0.2, 90, 0); // 9 s on the line: full
  assert.equal(race.raceline("p")!.energy, 1);
  assert.equal(race.canStartBoost("a1"), false, "AI cars never boost in RACELINE");
  assert.equal(race.tryBoost("p"), true);
  assert.equal(race.raceline("p")!.energy, 0);
  assert.equal(race.standings.find(s => s.isPlayer)!.boostActive, true);
  assert.equal(race.standings.find(s => s.isPlayer)!.boostCharges, 0, "no per-lap charges");
  drive(line, race, 0.2, 0.3, 50, 0); // 5 s into the 7 s burn, on the line
  assert.equal(race.raceline("p")!.energy, 0);
  drive(line, race, 0.3, 0.4, 50, 0); // the burn ends at 7 s; 3 s of charging follow
  assert.ok(Math.abs(race.raceline("p")!.energy - 3 / RACELINE_CHARGE_SECONDS) < 0.02, String(race.raceline("p")!.energy));
  // A lap completed does not refill anything.
  drive(line, race, 0.4, 1.1, 50, 6);
  assert.ok(race.raceline("p")!.energy < 0.5);
});

test("the lap's on-line share splits a frame that crosses the finish line between the two laps", () => {
  const line = circuit();
  const race = racelineRace(line, 3);
  drive(line, race, 0.02, 0.5, 48, 0); // the first half on the line
  assert.ok(Math.abs(race.raceline("p")!.lapShare - 1) < 1e-9);
  drive(line, race, 0.5, 0.98, 48, 6); // the second half off it
  assert.ok(Math.abs(race.raceline("p")!.lapShare - 0.5 / 0.98) < 1e-6);
  // One frame from 0.98 to 1.04 on the line: 0.02 of it closes lap 1, 0.04 opens lap 2.
  race.update(0.1, [player(line, race, 1.04, 0)]);
  const status = race.raceline("p")!;
  assert.equal(race.standings.find(s => s.isPlayer)!.completedLaps, 1);
  assert.ok(Math.abs(status.lastLapShare! - 0.52) < 1e-6, String(status.lastLapShare));
  assert.ok(Math.abs(status.lapShare - 1) < 1e-9);
  race.update(0.1, [player(line, race, 1.08, 6)]);
  assert.ok(Math.abs(race.raceline("p")!.lapShare - 0.5) < 1e-6, String(race.raceline("p")!.lapShare));
  assert.deepEqual(racelineSnapshot(race.raceline("p"), 6),
    { energy: race.raceline("p")!.energy, lapPercent: 50, onLine: false, lineOffset: 6 });
  assert.equal(racelineSnapshot(undefined), null);
});

const gameRoot = fileURLToPath(new URL("../../game", import.meta.url));

test("AI cars race with 1 + AI_RACELINE_POWER_BOOST and never boost; other modes keep 1x", { skip: !existsSync(gameRoot) }, async () => {
  const tables = await loadSweepTables(await NodeVfs.open(gameRoot));
  const { EASY, MEDIUM, HARD } = tables.game.difficulty;
  assert.deepEqual([EASY, MEDIUM, HARD].map(d => d.AI_RACELINE_POWER_BOOST), [0.15, 0.25, 0.45]);
  assert.deepEqual([EASY, MEDIUM, HARD].map(d => aiPowerMultiplier("RACELINE", d)), [1.15, 1.25, 1.45]);
  for (const mode of ["RACING", "RACING_BOOST", "ELIMINATION"] as const) {
    assert.deepEqual([EASY, MEDIUM, HARD].map(d => aiPowerMultiplier(mode, d)), [1, 1, 1], mode);
  }
  const line = circuit();
  const ai = new AiDriver(line, { difficulty: MEDIUM as GameDataDifficulty, mode: "RACELINE" });
  const { position, forward } = sampleRacingLine(line, 0.1);
  for (let i = 0; i < 20; i++) {
    const out = ai.update(0.1, {
      car: { position, forward, speed: 30 }, track: { u: 0.1, lateralOffset: 0 }, boostCharges: 2, boostActive: false,
    });
    assert.equal(out.boost, false);
  }
});

test("the AI power multiplier lifts a launch from the grid; 1 leaves the physics byte-identical", { skip: !existsSync(gameRoot) }, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  const track = await loadSweepTrack(vfs, tables, "TMONZA");
  const config = resolveCarConfig(tables.vehicles, "FORD_GT");
  const ground = (x: number, z: number) => {
    const p = track.spatial.queryProgress(x, z);
    const h = track.spatial.queryGround(x, p.point[1] + 4, z);
    return h.hit ? h.height : p.point[1];
  };
  const race = new RaceManager({ line: track.line, ground, entrants, laps: 3, mode: "RACELINE", startU: 0.02 });
  const slot = race.grid[0]!;
  const run = (powerMultiplier?: number) => {
    const physics = new VehiclePhysics(config, track.spatial, {
      position: [slot.position[0], slot.position[1] + 0.05, slot.position[2]],
      yaw: Math.atan2(slot.forward[0], slot.forward[2]),
      ...(powerMultiplier === undefined ? {} : { powerMultiplier }),
    });
    for (let i = 0; i < 240; i++) physics.step(1 / 60, { ...EMPTY_DRIVING, throttle: 1 });
    return physics.state;
  };
  const base = run();
  assert.deepEqual(run(1), base);
  const boosted = run(1.45);
  assert.ok(boosted.speedMps > base.speedMps * 1.15, `${boosted.speedMps} vs ${base.speedMps} after 4 s`);
});

test("a boosted AI damps its slides by their rate; at multiplier 1 it steers exactly as without one (#197)", () => {
  const line = circuit();
  const difficulty: GameDataDifficulty = {
    DIFFICULTY_LINE_VARIATION: 0, DIFFICULTY_OVERTAKE_CLEARANCE: 0.75,
    CATCHUP_ADDITIONAL_START_POWER: 0, CATCHUP_SUBTRACTIVE_START_POWER: 0, CATCHUP_ADDITIONAL_POWER: 0,
    CATCHUP_SUBTRACTIVE_POWER: 0, CATCHUP_RANGE_AHEAD: 40, CATCHUP_RANGE_BEHIND: 80, CATCHUP_START_FADEOUT: 50,
    CATCHUP_STOP_FADEOUT: 100, CATCHUP_PACK_SPREAD: 0, CATCHUP_PACK_SHIFT: 0, CATCHUP_PACK_RATE_OF_CHANGE_PER_LAP: 0,
    CAR_BASE_DIFFICULTY_LEVEL: 0.6, CAR_DIFFICULTY_LEVEL_SPREAD: 0, AI_OVERTAKE_POWER_MODIFIER: 0,
    AI_DRAFTING_POWER_MODIFIER: 0, AI_RACELINE_POWER_BOOST: 0.25,
  };
  // A slide that grows to 0.4 rad over a second and unwinds over the next, at 30 m/s along the line.
  const slips = Array.from({ length: 40 }, (_, i) => 0.4 * Math.sin(Math.PI * i / 40));
  const run = (powerMultiplier?: number) => {
    const ai = new AiDriver(line, {
      difficulty, mode: "RACELINE", ...(powerMultiplier === undefined ? {} : { powerMultiplier }),
    });
    return slips.map(slip => {
      const { position, forward } = sampleRacingLine(line, 0.1);
      const n: [number, number, number] = [forward[2], 0, -forward[0]];
      const velocity: [number, number, number] = [0, 1, 2].map(axis =>
        30 * (Math.cos(slip) * forward[axis]! + Math.sin(slip) * n[axis]!)) as [number, number, number];
      return ai.update(1 / 20, { car: { position, forward, speed: 30, velocity }, track: { u: 0.1, lateralOffset: 0 } });
    });
  };
  const plain = run();
  assert.deepEqual(run(1), plain, "multiplier 1 is the old driver, bit for bit");
  const boosted = run(1.25);
  // Growing slide: steer further into the counter-steer, sooner. Unwinding: let it off sooner, so the car does not
  // swing through into a slide the other way.
  assert.ok(boosted[10]!.steer > plain[10]!.steer, `growing: ${boosted[10]!.steer} vs ${plain[10]!.steer}`);
  assert.ok(boosted[32]!.steer < plain[32]!.steer, `unwinding: ${boosted[32]!.steer} vs ${plain[32]!.steer}`);
  assert.deepEqual(boosted.map(out => out.throttle), plain.map(out => out.throttle), "only the steering changes");
});

// Spins the RACELINE sweep (MEDIUM, 1.25) found before #197, on Node 22 and Node 24 alike: FORD_GT spinning out of a
// JUNGC corner with no contact at 10.5 s (and SHELBY_GR1 at 12.7–12.9 s), and SHELBY_GR1 weaving into a spin at 56 m/s on
// THOCKEN's straight at 16.4 s. A short headless race of the sweep's six cars reproduces each.
test("the RACELINE pack no longer spins out on JUNGC and THOCKEN's straight (#197)", { skip: !existsSync(gameRoot) }, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  for (const [id, seconds] of [["JUNGC", 15], ["THOCKEN", 18]] as const) {
    const result = runSweepTrack(await loadSweepTrack(vfs, tables, id), tables, { mode: "RACELINE", seconds });
    const spins = result.cars.filter(car => car.spinOuts.length).map(car => `${car.car} at ${car.spinOuts.map(s => s.time)}`);
    assert.deepEqual(spins, [], id);
    assert.deepEqual(result.cars.map(car => car.flipResets + (car.nan ? 1 : 0)), [0, 0, 0, 0, 0, 0], id);
  }
});

test("the HUD shows the line energy on the boost bar and the lap's on-line percentage", () => {
  const source: RaceHudSource = {
    speedMps: 30, rpm: 4000, maxRpm: 7000, gear: 3, units: "MPH", approxTopSpeedMph: 150,
    cameraMode: "CHASE_FAR", forwardCameraMode: "CHASE_FAR", position: 2, participants: 6, lap: 1, laps: 3,
    currentLapSeconds: 10, mode: "RACELINE", boostActive: false, boostTimer: 0, boostCharges: 0, wrongWay: false,
    phase: "RACING", phaseElapsed: 30, mapEnabled: false, course: [], cars: [],
    raceline: { energy: 0.5, onLine: true, lapShare: 0.734, lastLapShare: null },
    labels: { RACING_LINE_PERCENT: "% OF LAP ON THE LINE" },
  };
  const half = buildRaceHudInput(source);
  assert.deepEqual(half.boost, { active: false, energy: 3.5, charges: 0 });
  const ops = buildHudDrawList(half);
  assert.equal(ops.filter(op => op.kind === "sprite" && op.key === "PANEL/boostbit").length, 20);
  assert.ok(ops.some(op => op.kind === "sprite" && op.key === "PANEL/panbst"));
  const percent = ops.find(op => op.kind === "text" && op.text === "73% OF LAP ON THE LINE");
  assert.ok(percent && percent.kind === "text");
  assert.deepEqual(percent.colour, [255, 249, 135, 255], "gold while on the line");
  const off = buildHudDrawList(buildRaceHudInput({ ...source, raceline: { ...source.raceline!, onLine: false } }))
    .find(op => op.kind === "text" && op.text === "73% OF LAP ON THE LINE");
  assert.ok(off && off.kind === "text");
  assert.notDeepEqual(off.colour, percent.colour);
  // A full bar is one stored charge; a burn shows its elapsed fraction.
  assert.deepEqual(buildRaceHudInput({ ...source, raceline: { ...source.raceline!, energy: 1 } }).boost,
    { active: false, energy: 0, charges: 1 });
  assert.deepEqual(buildRaceHudInput({ ...source, boostActive: true, boostTimer: 3.5 }).boost,
    { active: true, elapsedFraction: 0.5, energy: 0, charges: 0 });
  assert.deepEqual(racelineBoostInput(Number.NaN, false, 0), { active: false, energy: 0, charges: 0 });
  assert.equal(racelinePercentText(1.2), "100% OF LAP ON THE LINE");
  assert.equal(racelinePercentText(0.004, { RACING_LINE_PERCENT: "% DU TOUR" }), "0% DU TOUR");
  // Other modes draw no percentage.
  const racing = buildHudDrawList(buildRaceHudInput({ ...source, mode: "RACING" }));
  assert.ok(!racing.some(op => op.kind === "text" && op.text.includes("ON THE LINE")));
  assert.ok(!racing.some(op => op.kind === "sprite" && op.key === "PANEL/boostbit"));
});

test("the player's boost key works in RACELINE", () => {
  const driving = { ...EMPTY_DRIVING, throttle: 1, boost: true };
  assert.equal(playerDrivingInput("RACELINE", driving).boost, true);
  assert.equal(playerDrivingInput("RACING", driving).boost, false);
});

test("the ribbon is a strip along the racing line ahead of the car, one cross-section per pair", () => {
  const line = circuit(100, 3);
  const vertices = racingLineRibbon(line, 0.1, (x, z) => 0.5 + 0 * x * z);
  assert.equal(vertices.length, MAX_RIBBON_VERTICES * 3, "48 pairs fill the renderer's uniform array exactly");
  const vertex = (i: number) => [vertices[i * 3]!, vertices[i * 3 + 1]!, vertices[i * 3 + 2]!];
  for (const [pair, distance] of [[0, RACELINE_RIBBON_START], [47, RACELINE_RIBBON_END]] as const) {
    const [left, right] = [vertex(pair * 2), vertex(pair * 2 + 1)];
    const mid = left.map((v, i) => (v + right[i]!) / 2);
    const expected = sampleRacingLine(line, 0.1 + distance / line.length, 0, true).position;
    assert.ok(Math.hypot(mid[0]! - expected[0], mid[2]! - expected[2]) < 1e-3, `pair ${pair} sits on the line`);
    assert.ok(Math.abs(Math.hypot(left[0]! - right[0]!, left[2]! - right[2]!) - RACELINE_RIBBON_WIDTH) < 1e-4);
    assert.ok(left[1]! > 0.5 && left[1]! < 0.6, "just above the ground");
  }
  const reused = racingLineRibbon(line, 0.2, undefined, 48, vertices);
  assert.equal(reused, vertices, "the buffer is reused");
  assert.notDeepEqual(RACELINE_RIBBON_ON, RACELINE_RIBBON_OFF);
});
