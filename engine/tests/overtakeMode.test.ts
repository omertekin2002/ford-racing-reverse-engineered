// OVERTAKE (issue #204): the tuning tables' time limit, target and spacings, the start grid, counting passes, recycling
// passed rivals ahead, the win and the loss, the HUD, RCRES and the race sweep.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  aiReferenceGap, buildRaceHudInput, overtakeResultRows, overtakeSnapshot, playerDrivingInput, type RaceHudSource,
} from "../src/app";
import { loadOvertakeTables, resolveCarConfig, type RacingLine } from "../src/formats/databases";
import type { TranslationTable } from "../src/formats/tlate";
import { sampleRacingLine, wrapTrackProgress } from "../src/game/aiDriver";
import {
  aiPowerMultiplier, isSupportedRaceMode, OVERTAKE_CARS, OVERTAKE_LAPS, OVERTAKE_MAX_AHEAD, OVERTAKE_MIN_SPACING, OVERTAKE_RECYCLE_HEADWAY,
  OVERTAKE_RECYCLE_BEHIND, overtakeCarGroup, overtakeRules, RaceManager, type OvertakeRules, type RaceEntrant,
  type RaceObservation,
} from "../src/game/raceManager";
import { applyOvertakeRecycle, EMPTY_DRIVING, overtakeTopSpeed } from "../src/game/raceStep";
import { installedSweepTracks, loadSweepTables, loadSweepTrack, runSweepTrack, summarizeSweep } from "../src/game/raceSweep";
import { VehiclePhysics } from "../src/physics/vehiclePhysics";
import { buildHudDrawList, overtakeCountText, overtakeTimeText } from "../src/ui/hudModel";
import { NodeVfs } from "../src/vfs/nodeVfs";

const gameRoot = fileURLToPath(new URL("../../game", import.meta.url));
const realData = { skip: !existsSync(gameRoot) };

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
const rules: OvertakeRules = { timeLimit: 90, required: 23, startSpacing: 20, raceSpacing: 60, aiMod: 1 };

function overtakeRace(line: RacingLine, patch: Partial<OvertakeRules> = {}): RaceManager {
  const race = new RaceManager({
    line, entrants, laps: OVERTAKE_LAPS, mode: "OVERTAKE", introSeconds: 0, overtake: { ...rules, ...patch },
  });
  race.update(3, []); // countdown to GO
  assert.equal(race.phase, "RACING");
  return race;
}

/**
 * Every car's observation, each at race progress `progress[id]` metres (the grid's progress when left out), facing along
 * the line, or against it for the ids in `backwards`.
 */
class Field {
  readonly metres = new Map<string, number>();

  constructor(readonly line: RacingLine, readonly race: RaceManager) {
    for (const slot of race.grid) this.metres.set(slot.id, slot.progress * line.length);
  }

  observations(speed = 20, backwards: readonly string[] = []): RaceObservation[] {
    const start = this.race.grid[0]!.track.u - this.race.grid[0]!.progress;
    return [...this.metres].map(([id, metres]) => {
      const u = wrapTrackProgress(start + metres / this.line.length);
      const { position, forward } = sampleRacingLine(this.line, u, 0, true);
      const facing: typeof forward = backwards.includes(id) ? [-forward[0], -forward[1], -forward[2]] : forward;
      return { id, car: { position, forward: facing, speed }, track: { u, lateralOffset: 0 } };
    });
  }

  /** Move `id` by `metres` in `frames` equal frames of `dt` (the others stand still unless `others` moves them too). */
  drive(id: string, metres: number, frames = 10, dt = 0.1, others: Readonly<Record<string, number>> = {},
    backwards: readonly string[] = []): void {
    for (let i = 0; i < frames; i++) {
      this.metres.set(id, this.metres.get(id)! + metres / frames);
      for (const [other, step] of Object.entries(others)) this.metres.set(other, this.metres.get(other)! + step / frames);
      this.race.update(dt, this.observations(20, backwards));
      // Recycled rivals jump where the manager put them, as the app and the sweep move their bodies.
      for (const recycle of this.race.takeRecycles()) this.metres.set(recycle.id, recycle.progress * this.line.length);
    }
  }

  progressOf(id: string): number {
    return this.race.standings.find(s => s.id === id)!.progress * this.line.length;
  }
}

test("OVERTAKE is a playable six-car mode that never boosts, with catch-up off", () => {
  assert.ok(isSupportedRaceMode("OVERTAKE"));
  assert.equal(OVERTAKE_CARS, 6);
  const line = circuit();
  assert.throws(() => new RaceManager({ line, entrants: entrants.slice(0, 5), laps: 1, mode: "OVERTAKE", overtake: rules }),
    /6 cars/);
  assert.throws(() => new RaceManager({ line, entrants, laps: 1, mode: "OVERTAKE" }), /time limit/);
  assert.equal(playerDrivingInput("OVERTAKE", { ...EMPTY_DRIVING, boost: true }).boost, false);
  assert.equal(aiReferenceGap({ catchUp: true, mode: "OVERTAKE" }, 25), undefined);
  assert.equal(aiReferenceGap({ catchUp: true, mode: "RACING" }, 25), 25);
  // Other modes carry no overtake state.
  assert.equal(new RaceManager({ line, entrants, laps: 3, mode: "RACING" }).overtake, undefined);
});

test("the tables give the time limit, target and spacings per track, car group and difficulty", realData, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  // ENGBF: MODERN has its own time (125 s), targets (18/23/30) and spacings; PERFORMANCE differs.
  assert.deepEqual(overtakeRules(tables.overtake, "ENGBF", "MODERN", "EASY"),
    { timeLimit: 125, required: 18, startSpacing: 30, raceSpacing: 62, aiMod: 0.7 });
  assert.equal(overtakeRules(tables.overtake, "engbf", "MODERN", "MEDIUM").required, 23);
  assert.equal(overtakeRules(tables.overtake, "ENGBF", "MODERN", "HARD").required, 30);
  assert.deepEqual(overtakeRules(tables.overtake, "ENGBF", "PERFORMANCE", "MEDIUM"),
    { timeLimit: 100, required: 23, startSpacing: 25, raceSpacing: 75, aiMod: 0.7 });
  // ENGAF: 90 s for every group, VINTAGE packed tightest.
  assert.deepEqual(overtakeRules(tables.overtake, "ENGAF", "VINTAGE", "MEDIUM"),
    { timeLimit: 90, required: 23, startSpacing: 10, raceSpacing: 20, aiMod: 1 });
  // HIGH_PERFORMANCE (SHELBY_SUPERSNAKE, RS200_EVOLUTION) has no rows of its own: it reads PERFORMANCE.
  assert.equal(overtakeCarGroup("HIGH_PERFORMANCE"), "PERFORMANCE");
  assert.equal(overtakeCarGroup("modern"), "MODERN");
  const high = [...tables.vehicles.cars.values()]
    .filter(car => car.fields.TIME_CAR_GROUP_TYPE?.toUpperCase() === "HIGH_PERFORMANCE").map(car => car.id).sort();
  assert.deepEqual(high, ["RS200_EVOLUTION", "SHELBY_SUPERSNAKE"]);
  assert.deepEqual(overtakeRules(tables.overtake, "ENGBF", "HIGH_PERFORMANCE", "MEDIUM"),
    overtakeRules(tables.overtake, "ENGBF", "PERFORMANCE", "MEDIUM"));
  // Every installed track and every car's group has a value in all five tables, on every difficulty.
  const groups = new Set([...tables.vehicles.cars.values()].map(car => car.fields.TIME_CAR_GROUP_TYPE));
  for (const track of installedSweepTracks(vfs, tables)) {
    for (const group of groups) {
      for (const difficulty of ["EASY", "MEDIUM", "HARD"] as const) {
        const value = overtakeRules(tables.overtake, track, group, difficulty);
        assert.ok(value.timeLimit >= 75 && value.timeLimit <= 180, `${track} ${group}`);
        assert.ok(value.required >= 5, `${track} ${group}`);
      }
    }
  }
  assert.throws(() => overtakeRules(tables.overtake, "NOWHERE", "MODERN", "EASY"), /No OVERTAKE time value for track NOWHERE/);
  // AI_OVERTAKE_POWER_MODIFIER is 1.0 everywhere: the AI keeps its normal power.
  const { EASY, MEDIUM, HARD } = tables.game.difficulty;
  assert.deepEqual([EASY, MEDIUM, HARD].map(d => d.AI_OVERTAKE_POWER_MODIFIER), [1, 1, 1]);
  assert.deepEqual([EASY, MEDIUM, HARD].map(d => aiPowerMultiplier("OVERTAKE", d)), [1, 1, 1]);
});

test("a game tree without the OVERTAKE tables still loads; OVERTAKE then has no rules to race", async () => {
  const tables = await loadOvertakeTables({ has: () => false, readText: () => Promise.reject(new Error("missing")) });
  assert.deepEqual(Object.values(tables).map(table => table.size), [0, 0, 0, 0, 0]);
  assert.throws(() => overtakeRules(tables, "ENGAF", "MODERN", "MEDIUM"), RangeError);
});

test("the rivals start ahead of the player in single file on the racing line, startSpacing apart", () => {
  const line = circuit(100, 3);
  const race = new RaceManager({ line, entrants, laps: OVERTAKE_LAPS, mode: "OVERTAKE", overtake: rules, startU: 0.02 });
  const metres = race.grid.map(slot => slot.progress * line.length);
  assert.equal(race.grid[0]!.id, "p");
  assert.ok(metres[0]! < 0, "the player starts behind the line");
  for (let k = 1; k < 6; k++) {
    assert.ok(Math.abs(metres[k]! - metres[0]! - k * rules.startSpacing) < 1e-9, `rival ${k} at ${metres[k]}`);
    // On the authored racing line (offset 3 m), facing along it.
    assert.equal(race.grid[k]!.track.lateralOffset, 3);
    const { position, forward } = sampleRacingLine(line, race.grid[k]!.track.u, 0, true);
    assert.ok(Math.hypot(position[0] - race.grid[k]!.position[0], position[2] - race.grid[k]!.position[2]) < 1e-9);
    assert.ok(forward[0] * race.grid[k]!.forward[0] + forward[2] * race.grid[k]!.forward[2] > 0.99);
  }
  // Spacing is clamped: never below OVERTAKE_MIN_SPACING, and the grid stays within 40% of a short lap.
  assert.equal(new RaceManager({ line, entrants, laps: 1, mode: "OVERTAKE", overtake: { ...rules, startSpacing: 5 } })
    .overtakeRules!.startSpacing, OVERTAKE_MIN_SPACING);
  const wide = new RaceManager({ line, entrants, laps: 1, mode: "OVERTAKE", overtake: { ...rules, startSpacing: 150 } });
  assert.ok(Math.abs(wide.overtakeRules!.startSpacing - 0.4 * line.length / 5) < 1e-9);
  assert.equal(new RaceManager({ line, entrants, laps: 1, mode: "OVERTAKE", overtake: { ...rules, raceSpacing: 2 } })
    .overtakeRules!.raceSpacing, OVERTAKE_MIN_SPACING);
});

test("a pass counts once per rival until it is recycled; passes going the wrong way do not count", () => {
  const line = circuit();
  const race = overtakeRace(line);
  const field = new Field(line, race);
  assert.deepEqual(race.overtake, { timeLimit: 90, timeLeft: 90, overtakes: 0, required: 23, result: null, recycles: 0 });
  // The rivals stand at 11, 31, 51, 71 and 91 m, the player at -9 m. The player drives past a1.
  field.drive("p", 25); // p 16
  assert.equal(race.overtake!.overtakes, 1);
  // a1 re-passes the player, then the player passes it again: the same car does not count twice.
  field.drive("a1", 10); // a1 21
  assert.ok(field.progressOf("a1") > field.progressOf("p"));
  field.drive("p", 10); // p 26
  assert.ok(field.progressOf("p") > field.progressOf("a1"));
  assert.equal(race.overtake!.overtakes, 1);
  // Passing a2 while the player faces the wrong way does not count.
  field.drive("p", 10, 10, 0.1, {}, ["p"]); // p 36
  assert.ok(field.progressOf("p") > field.progressOf("a2"));
  assert.equal(race.overtake!.overtakes, 1);
  // a2 re-passes; the player passes it properly (it never counted, so it counts now) and a3, which faces the wrong way
  // (that one does not).
  field.drive("a2", 10); // a2 41
  field.drive("p", 20, 10, 0.1, {}, ["a3"]); // p 56
  assert.ok(field.progressOf("p") > field.progressOf("a3"));
  assert.equal(race.overtake!.overtakes, 2);
  // a3 re-passes and is passed going forward: now it counts.
  field.drive("a3", 10); // a3 61
  field.drive("p", 10); // p 66
  assert.equal(race.overtake!.overtakes, 3);
  assert.equal(race.overtake!.recycles, 1, "a1, 45 m back, moved ahead");
});

test("a rival OVERTAKE_RECYCLE_BEHIND metres behind the player moves raceSpacing ahead of the frontmost car", () => {
  const line = circuit(200);
  const race = overtakeRace(line);
  const field = new Field(line, race);
  // Pass a1 and keep going until it is 40 m back; a5 (the frontmost) is 100 m ahead of the player's start.
  field.drive("p", 25, 10);
  assert.equal(race.takeRecycles().length, 0);
  const frontBefore = field.progressOf("a5");
  const recycles: ReturnType<RaceManager["takeRecycles"]> = [];
  for (let i = 0; i < 40 && !recycles.length; i++) {
    field.metres.set("p", field.metres.get("p")! + 1);
    race.update(0.05, field.observations(31));
    recycles.push(...race.takeRecycles());
  }
  assert.equal(recycles.length, 1);
  const [recycle] = recycles;
  assert.equal(recycle!.id, "a1");
  assert.ok(field.progressOf("p") - (field.metres.get("a1")!) >= OVERTAKE_RECYCLE_BEHIND - 1e-9);
  // Placed raceSpacing ahead of a5, on the racing line, facing along it, at a5's speed.
  assert.ok(Math.abs(recycle!.progress * line.length - (frontBefore + rules.raceSpacing)) < 1e-6);
  assert.ok(Math.abs(field.progressOf("a1") - (frontBefore + rules.raceSpacing)) < 1e-6);
  const { position, forward } = sampleRacingLine(line, recycle!.u, 0, true);
  assert.ok(Math.hypot(position[0] - recycle!.position[0], position[2] - recycle!.position[2]) < 1e-9);
  assert.ok(Math.abs(recycle!.yaw - Math.atan2(forward[0], forward[2])) < 1e-9);
  assert.equal(recycle!.speed, 31);
  assert.equal(race.overtake!.recycles, 1);
  assert.deepEqual(race.takeRecycles(), [], "each recycle is handed out once");
  // The recycled a1 can be counted again.
  field.metres.set("a1", recycle!.progress * line.length);
  field.drive("p", 200, 40);
  assert.ok(race.overtake!.overtakes >= 6, String(race.overtake!.overtakes));
});

test("a recycled car slower than the one it lands ahead of starts at its own top speed, further ahead", () => {
  const line = circuit(200);
  const slowEntrants = entrants.map(e => (e.id === "a1" ? { ...e, topSpeed: 21 } : e));
  const race = new RaceManager({
    line, entrants: slowEntrants, laps: OVERTAKE_LAPS, mode: "OVERTAKE", introSeconds: 0, overtake: rules,
  });
  race.update(3, []);
  const field = new Field(line, race);
  field.drive("p", 25, 10);
  const frontBefore = field.progressOf("a5");
  const recycles: ReturnType<RaceManager["takeRecycles"]> = [];
  for (let i = 0; i < 40 && !recycles.length; i++) {
    field.metres.set("p", field.metres.get("p")! + 1);
    race.update(0.05, field.observations(31));
    recycles.push(...race.takeRecycles());
  }
  assert.equal(recycles[0]?.id, "a1");
  // 31 m/s capped to 21: 10 m/s of closing speed for OVERTAKE_RECYCLE_HEADWAY (2 s) adds 20 m to raceSpacing.
  assert.equal(recycles[0]!.speed, 21);
  assert.equal(OVERTAKE_RECYCLE_HEADWAY, 2);
  assert.ok(Math.abs(recycles[0]!.progress * line.length - (frontBefore + rules.raceSpacing + 20)) < 1e-6);
});

test("a rival that starts past a lap checkpoint still completes its lap", () => {
  const line = circuit(40); // 251 m: a5 starts at 91 m, past the 0.3 checkpoint (75 m)
  const race = overtakeRace(line, { startSpacing: 20 });
  const field = new Field(line, race);
  assert.ok(field.progressOf("a5") > 0.3 * line.length);
  field.drive("a5", 200, 40); // 291 m: over the line
  const a5 = race.standings.find(s => s.id === "a5")!;
  assert.equal(a5.completedLaps, 1);
  assert.equal(race.phase, "RACING", "a rival's lap never ends an OVERTAKE race");
});

test("a rival that would land too far ahead of the player waits for room", () => {
  const line = circuit(40); // 251 m: 45% of a lap is 113 m
  const race = overtakeRace(line, { startSpacing: 20, raceSpacing: 84 });
  const field = new Field(line, race);
  // The player passes a1 and a2 and drops them 40 m back; a5 leads at ~91 m, and 91 + 84 is too far ahead of the player.
  field.drive("p", 65, 20); // p 56: a1 is 45 m back, but 91 + 84 is 119 m ahead of the player
  assert.equal(race.overtake!.overtakes, 3);
  assert.equal(race.overtake!.recycles, 0);
  assert.ok(field.progressOf("p") - field.progressOf("a1") >= OVERTAKE_RECYCLE_BEHIND);
  // Once the player gets close enough to the front, the waiting rivals move ahead.
  field.drive("p", 60, 20);
  assert.ok(race.overtake!.recycles >= 1);
  for (const id of ids.slice(1)) {
    assert.ok(field.progressOf(id) - field.progressOf("p") <= OVERTAKE_MAX_AHEAD * line.length + 1e-6, id);
  }
});

test("reaching the target wins at once; laps never end the race", () => {
  const line = circuit(60); // 377 m: a 180 m drive is half a lap
  const race = overtakeRace(line, { required: 4 });
  const field = new Field(line, race);
  field.drive("p", 62, 31); // past a1, a2 and a3 (20, 40 and 60 m ahead of the player)
  assert.equal(race.overtake!.overtakes, 3);
  assert.equal(race.phase, "RACING");
  field.drive("p", 21, 10); // passes a4 (71 m) in the ninth frame
  const status = race.overtake!;
  assert.equal(status.overtakes, 4);
  assert.equal(status.result, "WON");
  assert.equal(race.phase, "FINISHED");
  assert.ok(Math.abs(status.timeLeft - (90 - 4)) < 1e-9, String(status.timeLeft));
  // Laps never finish anyone: a separate race where the player laps twice without reaching its target keeps racing.
  const long = overtakeRace(line, { required: 99 });
  const laps = new Field(line, long);
  laps.drive("p", 2.2 * line.length, 300);
  assert.equal(long.phase, "RACING");
  assert.ok(long.standings.every(s => s.finishTime === null));
});

test("the clock runs out at the time limit: the race is lost and the clock stops exactly at 0", () => {
  const line = circuit();
  const race = overtakeRace(line, { timeLimit: 10 });
  const field = new Field(line, race);
  field.drive("p", 25, 10, 0.5); // 5 s, one overtake
  assert.equal(race.overtake!.timeLeft, 5);
  field.drive("p", 3, 3, 2); // 2 s frames: the clock reaches 0 half way through the third
  const status = race.overtake!;
  assert.equal(race.phase, "FINISHED");
  assert.equal(status.result, "LOST");
  assert.equal(status.timeLeft, 0);
  assert.equal(race.elapsedRaceTime, 10);
  assert.equal(status.overtakes, 1);
  assert.deepEqual(overtakeSnapshot(status), { timeLeft: 0, overtakes: 1, required: 23, result: "LOST", recycles: 0 });
  // Nothing changes after the end.
  field.drive("p", 100, 10);
  assert.equal(race.overtake!.overtakes, 1);
});

test("the HUD shows the time left and the count against the target in place of position and lap", () => {
  const source: RaceHudSource = {
    speedMps: 30, rpm: 4000, maxRpm: 7000, gear: 3, units: "MPH", approxTopSpeedMph: 150,
    cameraMode: "CHASE_FAR", forwardCameraMode: "CHASE_FAR", position: 2, participants: 6, lap: 1, laps: 1,
    currentLapSeconds: 10, lastLapSeconds: 50, bestLapSeconds: 50, mode: "OVERTAKE", boostActive: false, boostTimer: 0,
    boostCharges: 0, wrongWay: false, phase: "RACING", phaseElapsed: 30, mapEnabled: false, course: [], cars: [],
    overtake: { timeLeft: 82.3, overtakes: 7, required: 23 },
    labels: { TIME: "TIME", OVERTAKES: "NUMBER OF OVERTAKES:", POSITION: "POSITION", LAP: "LAP" },
  };
  const input = buildRaceHudInput(source);
  assert.deepEqual(input.overtake, { timeLeft: 82.3, overtakes: 7, required: 23 });
  const ops = buildHudDrawList(input);
  const texts = ops.flatMap(op => (op.kind === "text" || op.kind === "numerals" ? [op.text] : []));
  assert.ok(texts.includes("TIME"));
  assert.ok(texts.includes(">1:23"));
  assert.ok(texts.includes("NUMBER OF OVERTAKES:"));
  assert.ok(texts.includes(">7<D/23"));
  assert.ok(!texts.includes("POSITION") && !texts.includes("LAP"), texts.join("|"));
  assert.ok(!ops.some(op => op.kind === "sprite" && op.key === "PANEL/pantimer"), "no lap timer rows");
  assert.ok(!ops.some(op => op.kind === "sprite" && op.key === "PANEL/boostbit"), "no boost bar");
  // The count label fills 473..640 in English (167 px); German's (234 px) moves left so it still ends at 640.
  const countLabel = (width: number) =>
    buildHudDrawList({ ...input, measureText: () => width })
      .flatMap(op => (op.kind === "text" && op.text === "NUMBER OF OVERTAKES:" ? [op] : []))[0];
  assert.deepEqual([countLabel(167)?.x, countLabel(234)?.x], [473, 406]);
  assert.equal(overtakeTimeText(83), "1:23");
  assert.equal(overtakeTimeText(59.01), "1:00");
  assert.equal(overtakeTimeText(0), "0:00");
  assert.equal(overtakeTimeText(Number.NaN), "0:00");
  assert.equal(overtakeCountText(30, 25), ">30<D/25");
  // Other modes keep position and lap.
  const racing = buildHudDrawList(buildRaceHudInput({ ...source, mode: "RACING" }))
    .flatMap(op => (op.kind === "text" || op.kind === "numerals" ? [op.text] : []));
  assert.ok(racing.includes("POSITION") && racing.includes(">2<D/6") && !racing.includes("TIME"));
});

test("RCRES shows YOU WIN or YOU LOSE with the count, the target and, on a win, the time remaining", () => {
  const empty: TranslationTable = { entries: new Map(), lowerIndex: new Map(), lineCount: 0, commentLines: 0, blankLines: 0 };
  assert.deepEqual(overtakeResultRows(empty, { overtakes: 23, required: 23, result: "WON", timeLeft: 12.345 }), {
    title: "YOU WIN",
    rows: [["NUMBER OF OVERTAKES:", "23"], ["REQUIRED NUMBER OF OVERTAKES:", "23"], ["TIME REMAINING", "00:12.34"]],
  });
  assert.deepEqual(overtakeResultRows(empty, { overtakes: 9, required: 23, result: "LOST", timeLeft: 0 }), {
    title: "YOU LOSE", rows: [["NUMBER OF OVERTAKES:", "9"], ["REQUIRED NUMBER OF OVERTAKES:", "23"]],
  });
});

test("a recycled body keeps rolling at the speed it was given, in a sensible gear", realData, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  const track = await loadSweepTrack(vfs, tables, "ENGAF");
  const config = resolveCarConfig(tables.vehicles, "FORD_GT");
  const ground = (x: number, z: number) => {
    const p = track.spatial.queryProgress(x, z);
    const h = track.spatial.queryGround(x, p.point[1] + 4, z);
    return h.hit ? h.height : p.point[1];
  };
  const race = new RaceManager({
    line: track.line, ground, entrants, laps: OVERTAKE_LAPS, mode: "OVERTAKE", startU: 0.02,
    overtake: overtakeRules(tables.overtake, "ENGAF", "MODERN", "MEDIUM"),
  });
  const slot = race.grid[3]!;
  const physics = new VehiclePhysics(config, track.spatial, { position: slot.position, yaw: 0 });
  let resets = 0;
  const racer = { physics, lowSpeedTimer: 3, flippedTimer: 1, ai: { reset: () => { resets++; } } };
  applyOvertakeRecycle(racer, {
    id: "a3", u: slot.track.u, progress: slot.progress, position: slot.position, forward: slot.forward,
    yaw: Math.atan2(slot.forward[0], slot.forward[2]), speed: 30,
  });
  assert.equal(resets, 1);
  assert.deepEqual([racer.lowSpeedTimer, racer.flippedTimer], [0, 0]);
  assert.ok(Math.abs(physics.state.speedMps - 30) < 1e-9);
  assert.ok(physics.state.gear > 1, `gear ${physics.state.gear}`);
  assert.ok(physics.state.rpm > 2000 && physics.state.rpm <= physics.state.maxRpm, `rpm ${physics.state.rpm}`);
  for (let i = 0; i < 60; i++) physics.step(1 / 60, { ...EMPTY_DRIVING, throttle: 0.6 });
  assert.ok(physics.state.speedMps > 25, `${physics.state.speedMps} m/s after 1 s`);
  // The cap RaceManager applies to a recycled car: its CARDATA top speed (MODEL_T: 80 mph, 35.8 m/s).
  assert.ok(Math.abs(overtakeTopSpeed(resolveCarConfig(tables.vehicles, "MODEL_T"))! - 80 * 0.44704) < 1e-9);
  assert.equal(overtakeTopSpeed({ car: { ...config.car, fields: { ...config.car.fields, CAR_APPROXIMATE_TOP_SPEED: 0 } } }),
    undefined);
  // Placed at rest, it is exactly setPose.
  const still = new VehiclePhysics(config, track.spatial, { position: slot.position, yaw: 0 });
  const posed = new VehiclePhysics(config, track.spatial, { position: slot.position, yaw: 0 });
  still.placeRolling(slot.position, 1, 0);
  posed.setPose(slot.position, 1);
  assert.deepEqual(still.state, posed.state);
});

test("race-sweep --mode OVERTAKE races to a result and reports overtakes; other modes report none", realData, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  const track = await loadSweepTrack(vfs, tables, "ENGAF");
  const result = runSweepTrack(track, tables, { mode: "OVERTAKE", seconds: 20 });
  // SHELBY_GR1 (the stand-in player) is PERFORMANCE: ENGAF gives it 90 s and 23 overtakes on MEDIUM.
  assert.equal(resolveCarConfig(tables.vehicles, "SHELBY_GR1").car.fields.TIME_CAR_GROUP_TYPE, "PERFORMANCE");
  assert.deepEqual([result.overtake?.timeLimit, result.overtake?.required, result.overtake?.reached], [90, 23, false]);
  assert.ok(result.overtake!.overtakes >= 0);
  assert.ok(result.cars.every(car => !car.nan), "no NaN after recycling");
  const totals = summarizeSweep([result]);
  assert.deepEqual(totals.overtake, { tracks: 1, reached: 0, overtakes: result.overtake!.overtakes, required: 23 });
  const racing = runSweepTrack(track, tables, { seconds: 1 });
  assert.equal(racing.overtake, undefined);
  assert.equal(summarizeSweep([racing]).overtake, undefined);
});
