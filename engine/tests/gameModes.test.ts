// ELIMINATION (issue #176): the race manager's cuts, ties and locked places, the player knocked out or winning, cars
// leaving collisions and AI traffic once knocked out, and no boost in the mode.

import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { buildRaceHudInput, buildRaceResultRows, playerDrivingInput, type RaceHudSource } from "../src/app";
import type { RacingLine } from "../src/formats/databases";
import { AiDriver, sampleRacingLine, wrapTrackProgress, type GameDataDifficulty } from "../src/game/aiDriver";
import {
  ELIMINATION_CARS, ELIMINATION_LAPS, RaceManager, type RaceEntrant, type RaceObservation,
} from "../src/game/raceManager";
import {
  aiObstaclesFor, racersStillRacing, resolveRacerCollisions, sampleRacers, type RaceStepRacer,
} from "../src/game/raceStep";
import { loadSweepTables, loadSweepTrack } from "../src/game/raceSweep";
import { resolveCarConfig } from "../src/formats/databases";
import { VehiclePhysics } from "../src/physics/vehiclePhysics";
import { buildHudDrawList, eliminationNoticeText, formatResultsRowTimes } from "../src/ui/hudModel";
import { NodeVfs } from "../src/vfs/nodeVfs";

function circuit(radius = 100): RacingLine {
  return {
    version: 1, creationDate: "synthetic", timestamp: 0, sceneName: "Practice", tolerance: 0,
    reverse: false, length: 2 * Math.PI * radius, edgeModifier: 0, flyingLapStartInterpolant: 0, metadata: {},
    points: Array.from({ length: 80 }, (_, i) => {
      const a = i * 2 * Math.PI / 80;
      return {
        position: [radius * (1 - Math.cos(a)), 0, radius * Math.sin(a)],
        forward: [Math.sin(a), 0, Math.cos(a)], lateral: [Math.cos(a), 0, -Math.sin(a)],
        width: 16, offset: 0, curvatureRadius: radius,
      };
    }),
  };
}

const line = circuit();
const ids = ["p", "a1", "a2", "a3", "a4", "a5"] as const;
type Id = (typeof ids)[number];
const entrants: RaceEntrant[] = ids.map((id, slot) => ({ id, carId: `car-${slot}`, isPlayer: id === "p" }));

function observation(id: string, u: number): RaceObservation {
  const { position, forward } = sampleRacingLine(line, wrapTrackProgress(u));
  return { id, car: { position, forward, speed: 20 }, track: { u: wrapTrackProgress(u), lateralOffset: 0 } };
}

function eliminationRace(): RaceManager {
  const race = new RaceManager({ line, entrants, laps: ELIMINATION_LAPS, mode: "ELIMINATION", introSeconds: 0 });
  race.update(3, []); // countdown to GO
  assert.equal(race.phase, "RACING");
  return race;
}

/**
 * Drive every car still racing at its own constant speed (laps per second) in 0.1 s frames, from its grid slot,
 * until `until` holds or the race ends. Returns the race time it stopped at.
 */
function drive(race: RaceManager, speeds: Readonly<Record<Id, number>>, until: () => boolean, maxSeconds = 120): void {
  const start = new Map(race.grid.map(slot => [slot.id, slot.track.u]));
  const dt = 0.1;
  for (let t = dt; t <= maxSeconds && !until() && race.phase === "RACING"; t += dt) {
    race.update(dt, ids.filter(id => !race.isEliminated(id))
      .map(id => observation(id, start.get(id)! + speeds[id] * (race.elapsedRaceTime + dt))));
  }
}

const places = (race: RaceManager) => race.standings.map(row => [row.id, row.place, row.eliminatedOnLap ?? null]);

test("elimination cuts the last two cars on laps 1 and 2 and decides 1st and 2nd on lap 3", () => {
  const race = eliminationRace();
  assert.equal(race.racingCount, 6);
  const speeds = { p: 0.1, a1: 0.095, a2: 0.09, a3: 0.085, a4: 0.08, a5: 0.075 };
  const row = (id: Id) => race.standings.find(s => s.id === id)!;

  // Lap 1: the cut falls in the frame the fourth car completes the lap, before a4 and a5 reach the line.
  drive(race, speeds, () => row("a2").completedLaps >= 1);
  assert.equal(race.racingCount, 6);
  drive(race, speeds, () => row("a3").completedLaps >= 1);
  assert.equal(race.racingCount, 4);
  assert.equal(row("a4").completedLaps, 0);
  assert.deepEqual(race.eliminations, [
    { id: "a4", lap: 1, place: 5, isPlayer: false }, { id: "a5", lap: 1, place: 6, isPlayer: false },
  ]);
  assert.deepEqual(places(race).slice(4), [["a4", 5, 1], ["a5", 6, 1]]);

  // A knocked-out car's observations no longer move it.
  const frozen = row("a4").progress;
  race.update(0.1, [observation("a4", 0.9)]);
  assert.equal(row("a4").progress, frozen);

  // Lap 2: the next two at the back are out, locked in 3rd and 4th.
  drive(race, speeds, () => race.racingCount === 2);
  assert.equal(row("a1").completedLaps, 2);
  assert.deepEqual(race.eliminations.slice(2).map(({ id, lap, place }) => [id, lap, place]), [["a2", 2, 3], ["a3", 2, 4]]);

  // Lap 3 is one against one: the player crosses first and wins.
  drive(race, speeds, () => false);
  assert.equal(race.phase, "FINISHED");
  assert.deepEqual(places(race), [["p", 1, null], ["a1", 2, null], ["a2", 3, 2], ["a3", 4, 2], ["a4", 5, 1], ["a5", 6, 1]]);
  assert.equal(race.finalStandings![0]!.finishTime !== null, true);
  // The player won: the runner-up still on lap 3 gets the usual estimated gap, the knocked-out cars read ELIMINATED.
  const rows = buildRaceResultRows(race.finalStandings!, ELIMINATION_LAPS, carId => carId);
  assert.ok(!rows.some(r => r.stillRacing));
  assert.ok(rows[1]!.gapSeconds !== null && rows[1]!.gapSeconds > 0);
  assert.deepEqual(rows.slice(2).map(r => formatResultsRowTimes(r).time), ["ELIMINATED", "ELIMINATED", "ELIMINATED", "ELIMINATED"]);
});

test("a fast player who finishes lap 3 before pending cuts resolves both cuts before freezing results", () => {
  // Case 1: lap 1 cut happened normally, then player finishes lap 3 before any AI completes lap 2.
  const beforeCut2 = eliminationRace();
  drive(beforeCut2, { p: 0.12, a1: 0.062, a2: 0.055, a3: 0.05, a4: 0.035, a5: 0.03 }, () => false);
  assert.equal(beforeCut2.phase, "FINISHED");
  assert.equal(beforeCut2.racingCount, 2);
  assert.equal(beforeCut2.eliminations.length, 4);
  assert.deepEqual(places(beforeCut2), [
    ["p", 1, null], ["a1", 2, null], ["a2", 3, 2], ["a3", 4, 2], ["a4", 5, 1], ["a5", 6, 1],
  ]);

  // Case 2: player laps the entire field and finishes lap 3 before either cut has fired.
  const beforeCut1 = eliminationRace();
  drive(beforeCut1, { p: 0.15, a1: 0.04, a2: 0.035, a3: 0.03, a4: 0.025, a5: 0.02 }, () => false);
  assert.equal(beforeCut1.phase, "FINISHED");
  assert.equal(beforeCut1.racingCount, 2);
  assert.equal(beforeCut1.eliminations.length, 4);
  assert.deepEqual(places(beforeCut1), [
    ["p", 1, null], ["a1", 2, null], ["a2", 3, 2], ["a3", 4, 2], ["a4", 5, 1], ["a5", 6, 1],
  ]);
});

test("when an AI leader finishes lap 3 before lap 2's cut knocks out the player, the unfinished survivor stays stillRacing", () => {
  const race = eliminationRace();
  // a1 finishes lap 3 while a2 is still completing lap 2; when a2 completes lap 2, the cut knocks out p and a3.
  drive(race, { p: 0.06, a1: 0.15, a2: 0.09, a3: 0.055, a4: 0.04, a5: 0.035 }, () => false);
  assert.equal(race.phase, "FINISHED");
  const final = race.finalStandings!;
  assert.equal(final[0]!.id, "a1");
  assert.notEqual(final[0]!.finishTime, null);
  assert.equal(final[1]!.id, "a2");
  assert.equal(final[1]!.finishTime, null);
  assert.equal(final.find(s => s.isPlayer)!.eliminatedOnLap, 2);
  const rows = buildRaceResultRows(final, ELIMINATION_LAPS, carId => carId);
  assert.equal(rows[0]!.finished, true);
  assert.equal(rows[1]!.stillRacing, true);
  assert.equal(rows[1]!.gapSeconds, null);
  assert.equal(rows[1]!.lapsDown, 0);
  assert.equal(formatResultsRowTimes(rows[1]!).time, "--:--.--");
  assert.deepEqual(rows.slice(2).map(r => formatResultsRowTimes(r).time), ["ELIMINATED", "ELIMINATED", "ELIMINATED", "ELIMINATED"]);
});

test("elimination orders a same-frame crossing by progress along the lap, then grid slot, the same way every time", () => {
  const run = (aheadOfA3: number) => {
    const race = eliminationRace();
    // Three cars complete lap 1 first.
    for (const u of [0.1, 0.32, 0.69, 0.98]) race.update(1, ids.map(id => observation(id, u)));
    race.update(1, ["p", "a1", "a2"].map(id => observation(id, 0.03)));
    assert.equal(race.racingCount, 6);
    // a3, a4 and a5 all cross in one frame, so the fourth place in the crossing order is the last one through the cut.
    race.update(1, [observation("a3", 0.02), observation("a4", 0.02 + aheadOfA3), observation("a5", 0.01)]);
    return race;
  };
  const a4Ahead = run(0.01);
  assert.deepEqual(a4Ahead.eliminations.map(({ id, place }) => [id, place]), [["a3", 5], ["a5", 6]]);
  assert.deepEqual(run(0.01).eliminations, a4Ahead.eliminations);
  const a4Behind = run(-0.005);
  assert.deepEqual(a4Behind.eliminations.map(({ id, place }) => [id, place]), [["a4", 5], ["a5", 6]]);
  // An exact tie goes to the earlier grid slot (a3 starts ahead of a4).
  const tied = run(0);
  assert.deepEqual(tied.eliminations.map(({ id, place }) => [id, place]), [["a4", 5], ["a5", 6]]);
});

test("a player knocked out on lap 1 or lap 2 ends the race and opens results marked ELIMINATED", () => {
  for (const [lap, speeds, place] of [
    [1, { p: 0.06, a1: 0.1, a2: 0.095, a3: 0.09, a4: 0.085, a5: 0.08 }, 6],
    [2, { p: 0.085, a1: 0.1, a2: 0.095, a3: 0.09, a4: 0.08, a5: 0.075 }, 4],
  ] as const) {
    const race = eliminationRace();
    drive(race, speeds, () => false);
    assert.equal(race.phase, "FINISHED", `lap ${lap}`);
    const final = race.finalStandings!;
    const player = final.find(row => row.isPlayer)!;
    assert.deepEqual([player.place, player.eliminatedOnLap], [place, lap]);
    assert.ok(race.eliminations.some(out => out.isPlayer && out.lap === lap));
    // Results: eliminated rows carry their lap, sit below the cars still racing, and read ELIMINATED, not a time.
    const rows = buildRaceResultRows(final, ELIMINATION_LAPS, carId => carId);
    assert.deepEqual(rows.map(r => r.eliminatedOnLap ?? null), final.map(s => s.eliminatedOnLap ?? null));
    const out = rows.filter(r => r.eliminatedOnLap !== undefined);
    assert.deepEqual(out.map(r => r.eliminatedOnLap), [...out.map(r => r.eliminatedOnLap!)].sort((a, b) => b - a));
    assert.ok(out.every(r => r.gapSeconds === null && r.lapsDown === 0));
    assert.equal(formatResultsRowTimes(rows[place - 1]!, "ELIMINATED").time, "ELIMINATED");
    // Nobody had finished: the cars still racing read no time rather than laps down.
    const racing = rows.filter(r => r.eliminatedOnLap === undefined);
    assert.ok(racing.length > 0 && racing.every(r => r.stillRacing && r.lapsDown === 0 && r.gapSeconds === null));
    assert.ok(racing.every(r => formatResultsRowTimes(r).time === "--:--.--"));
    // Standings freeze at the knock-out.
    race.update(1, ids.map(id => observation(id, 0.5)));
    assert.equal(race.standings, final);
  }
});

test("an elimination race runs exactly six cars over three laps", () => {
  assert.equal(ELIMINATION_CARS, 6);
  assert.throws(() => new RaceManager({ line, entrants, laps: 2, mode: "ELIMINATION" }), /6 cars over 3 laps/);
  assert.throws(() => new RaceManager({ line, entrants: entrants.slice(0, 5), laps: 3, mode: "ELIMINATION" }), /6 cars/);
  // RACING keeps every car in the race whatever the order.
  const racing = new RaceManager({ line, entrants, laps: 3, mode: "RACING", introSeconds: 0 });
  racing.update(3, []);
  const start = new Map(racing.grid.map(slot => [slot.id, slot.track.u]));
  for (let t = 0.1; t < 25; t += 0.1) {
    racing.update(0.1, ids.map((id, i) => observation(id, start.get(id)! + (0.1 - i * 0.005) * t)));
  }
  assert.equal(racing.racingCount, 6);
  assert.deepEqual(racing.eliminations, []);
  assert.ok(racing.standings.every(row => !("eliminatedOnLap" in row)));
});

test("elimination has no boost: no charges, no player or AI boost, no boost bar", () => {
  const race = eliminationRace();
  assert.equal(race.tryBoost("p"), false);
  assert.ok(race.standings.every(row => row.boostCharges === 0 && !row.boostActive));
  const driving = {
    throttle: 1, brake: 0, steer: 0, handbrake: false, boost: true, gearUpPressed: false, gearDownPressed: false,
    cameraNextPressed: false, lookBack: false, pausePressed: false, resetPressed: false, isAnalogSteer: false,
  };
  assert.equal(playerDrivingInput("ELIMINATION", driving).boost, false);
  const difficulty = { DIFFICULTY_LINE_VARIATION: 0, DIFFICULTY_OVERTAKE_CLEARANCE: 0.75 } as GameDataDifficulty;
  const ai = new AiDriver(line, { difficulty, mode: "ELIMINATION" });
  const { position, forward } = sampleRacingLine(line, 0.1);
  const out = ai.update(0.1, {
    car: { position, forward, speed: 30 }, track: { u: 0.1, lateralOffset: 0 }, boostCharges: 2, boostActive: false,
  });
  assert.equal(out.boost, false);
  const source: RaceHudSource = {
    speedMps: 30, rpm: 4000, maxRpm: 7000, gear: 3, units: "MPH", approxTopSpeedMph: 150,
    cameraMode: "CHASE_FAR", forwardCameraMode: "CHASE_FAR", position: 1, participants: 4, lap: 2, laps: 3,
    currentLapSeconds: 10, mode: "ELIMINATION", boostActive: true, boostTimer: 3, boostCharges: 2, wrongWay: false,
    phase: "RACING", phaseElapsed: 30, mapEnabled: false, course: [], cars: [],
  };
  const hud = buildRaceHudInput(source);
  assert.equal(hud.boost, undefined);
  assert.ok(!buildHudDrawList(hud).some(op => op.kind === "sprite" && op.key.startsWith("PANEL/boost")));
});

test("the HUD reads position against the cars still racing and shows the knock-out notice", () => {
  const source: RaceHudSource = {
    speedMps: 30, rpm: 4000, maxRpm: 7000, gear: 3, units: "MPH", approxTopSpeedMph: 150,
    cameraMode: "CHASE_FAR", forwardCameraMode: "CHASE_FAR", position: 3, participants: 4, lap: 2, laps: 3,
    currentLapSeconds: 10, mode: "ELIMINATION", boostActive: false, boostTimer: 0, boostCharges: 0, wrongWay: false,
    phase: "RACING", phaseElapsed: 30, mapEnabled: false, course: [], cars: [],
    eliminationNotice: { player: false, names: ["FORD GT", "MODEL T"], time: 0.5 },
    labels: { ELIMINATED: "ELIMINATED", PLAYER_ELIMINATED: "ELIMINATED!" },
  };
  const ops = buildHudDrawList(buildRaceHudInput(source));
  assert.ok(ops.some(op => op.kind === "numerals" && op.text === ">3<D/4"));
  assert.ok(ops.some(op => op.kind === "text" && op.text === "FORD GT & MODEL T ELIMINATED"));
  const mine = buildHudDrawList(buildRaceHudInput({ ...source, eliminationNotice: { player: true, time: 0.5 } }));
  assert.ok(mine.some(op => op.kind === "text" && op.text === "ELIMINATED!"));
  // The notice runs the banner timeline and is gone after 2 s.
  const late = buildHudDrawList(buildRaceHudInput({ ...source, eliminationNotice: { player: true, time: 2.5 } }));
  assert.ok(!late.some(op => op.kind === "text" && op.text === "ELIMINATED!"));
  assert.equal(eliminationNoticeText({ player: true }), "ELIMINATED!");
  assert.equal(eliminationNoticeText({ player: false, names: [] }), "ELIMINATED");
});

const gameRoot = fileURLToPath(new URL("../../game", import.meta.url));

test("knocked-out cars leave collisions and AI traffic", { skip: !existsSync(gameRoot) }, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  const track = await loadSweepTrack(vfs, tables, "BAYAF");
  const race = new RaceManager({ line: track.line, entrants, laps: 3, mode: "ELIMINATION", introSeconds: 0 });
  race.update(3, []);
  // Knock a4 and a5 out on lap 1: the other four complete the lap first.
  const start = new Map(race.grid.map(slot => [slot.id, slot.track.u]));
  for (const step of [0.3, 0.65, 0.98, 1.01]) {
    race.update(1, ["p", "a1", "a2", "a3"].map(id => ({
      ...observation(id, 0), track: { u: wrapTrackProgress(start.get(id)! + step + 0.02), lateralOffset: 0 },
    })));
  }
  assert.deepEqual(race.eliminations.map(out => out.id), ["a4", "a5"]);

  const config = resolveCarConfig(tables.vehicles, "FORD_GT");
  const slot = race.grid[0]!;
  const racers = ids.map(id => ({
    id, isPlayer: id === "p", lowSpeedTimer: 0, flippedTimer: 0,
    physics: new VehiclePhysics(config, track.spatial, {
      // a4 sits right on top of the player; the others spread out along the grid.
      position: id === "a4" ? [...slot.position] : [...race.grid[ids.indexOf(id)]!.position],
      yaw: Math.atan2(slot.forward[0], slot.forward[2]),
    }),
  })) satisfies (RaceStepRacer & { id: string; isPlayer: boolean })[];

  const racing = racersStillRacing(racers, race);
  assert.deepEqual(racing.map(r => r.id), ["p", "a1", "a2", "a3"]);

  // Traffic: the AI sees only the cars still racing.
  const samples = sampleRacers(track.spatial, track.line, racing);
  const all = sampleRacers(track.spatial, track.line, racers);
  assert.equal(aiObstaclesFor(samples, 1).length, 3);
  assert.equal(aiObstaclesFor(all, 1).length, 5);
  assert.ok(!aiObstaclesFor(samples, 0).some(o => o.u === all[4]!.u && o.lateralOffset === all[4]!.lateralOffset));

  // Collisions: a4 overlapping the player would be pushed apart, but it is no longer in the race.
  const before = [...racers[4]!.physics.state.position];
  const pairs: [string, string][] = [];
  resolveRacerCollisions(racing, (a, b, impulse) => { if (impulse > 0) pairs.push([racing[a]!.id, racing[b]!.id]); });
  assert.ok(!pairs.flat().includes("a4"));
  assert.deepEqual(racers[4]!.physics.state.position, before);
  // While both race, the same overlap pushes the two cars apart.
  resolveRacerCollisions([racers[0]!, racers[4]!]);
  assert.notDeepEqual(racers[4]!.physics.state.position, before, "the same two cars collide while both are racing");
});
