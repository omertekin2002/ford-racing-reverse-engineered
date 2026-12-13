// DRAFTING (issue #257): the DRTIME / DRMOD tables (and DRTIME's repeated tracks), the start grid, following a rival in
// its slipstream, contact refills, catches and their time extensions, the win, the loss, the HUD, RCRES, the cups that
// stay locked and the race sweep.

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  aiReferenceGap, buildRaceHudInput, cupRoundDetail, draftingResultRows, draftingSnapshot, playerDrivingInput,
  type RaceHudSource,
} from "../src/app";
import {
  loadDraftingTables, parseGameData, parseTrackGroupValues, resolveCarConfig, type DraftingTables, type RacingLine,
} from "../src/formats/databases";
import type { TranslationTable } from "../src/formats/tlate";
import { cupDefinitions, CupSession, isCupPlayable, unsupportedCupModes } from "../src/game/cupSession";
import { sampleRacingLine, wrapTrackProgress } from "../src/game/aiDriver";
import {
  aiPowerMultiplier, DRAFTING_CARS, DRAFTING_CONTACT_HOLD, DRAFTING_CONTACT_IMPULSE, DRAFTING_CONTACT_REFILL,
  DRAFTING_DEFAULT_TIME, DRAFTING_DRAIN_SECONDS, DRAFTING_LAPS, DRAFTING_LATERAL, DRAFTING_MAX_GAP, DRAFTING_MIN_GAP,
  draftingRules, isSupportedRaceMode, RaceManager, type DraftingRules, type RaceEntrant,
  type RaceObservation,
} from "../src/game/raceManager";
import { EMPTY_DRIVING } from "../src/game/raceStep";
import { installedSweepCars, installedSweepTracks, loadSweepTables, loadSweepTrack, runSweepTrack, summarizeSweep } from "../src/game/raceSweep";
import { buildHudDrawList, draftingBarInput, draftingCaughtText } from "../src/ui/hudModel";
import { NodeVfs } from "../src/vfs/nodeVfs";

const gameRoot = fileURLToPath(new URL("../../game", import.meta.url));
const realData = { skip: !existsSync(gameRoot) };
const tuning = (file: string) => readFileSync(`${gameRoot}/DATA/ASCII/TUNING/${file}`, "latin1");

/** A flat circle of radius `radius` m. */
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

const ids = ["p", "a1", "a2", "a3", "a4", "a5"] as const;
const entrants: RaceEntrant[] = ids.map((id, slot) => ({ id, carId: `car-${slot}`, isPlayer: id === "p" }));
const rules: DraftingRules = { timeLimit: 30, aiPower: 0.88 };

function draftingRace(line = circuit(), patch: Partial<DraftingRules> = {}): RaceManager {
  const race = new RaceManager({ line, entrants, laps: DRAFTING_LAPS, mode: "DRAFTING", introSeconds: 0, drafting: { ...rules, ...patch } });
  race.update(3, []); // countdown to GO
  assert.equal(race.phase, "RACING");
  return race;
}

/**
 * Every car's observation: each at race distance `metres[id]` along the line (the grid's when unset) and lateral offset
 * `lateral[id]` (0 when unset), facing along the line at `speed`.
 */
class Field {
  readonly metres = new Map<string, number>();
  readonly lateral = new Map<string, number>();

  constructor(readonly line: RacingLine, readonly race: RaceManager) {
    for (const slot of race.grid) this.metres.set(slot.id, slot.progress * line.length);
  }

  observations(speed = 20): RaceObservation[] {
    const start = this.race.grid[0]!.track.u - this.race.grid[0]!.progress;
    return [...this.metres].map(([id, metres]) => {
      const u = wrapTrackProgress(start + metres / this.line.length);
      const { position, forward } = sampleRacingLine(this.line, u, 0, true);
      return { id, car: { position, forward, speed }, track: { u, lateralOffset: this.lateral.get(id) ?? 0 } };
    });
  }

  /** Put `id` `gap` metres ahead of the player, `lateral` metres off its line. */
  place(id: string, gap: number, lateral = 0): void {
    this.metres.set(id, this.metres.get("p")! + gap);
    this.lateral.set(id, lateral);
  }

  /** Every car moves forward `metres` per frame (at `speed`), `frames` frames of `dt`; `contact` hits are reported first. */
  run(frames: number, dt = 0.1, { metres = 2, speed = 20, contact = [] as readonly string[] } = {}): void {
    for (let i = 0; i < frames; i++) {
      for (const [id, value] of this.metres) this.metres.set(id, value + metres);
      for (const id of contact) this.race.reportContact("p", id, DRAFTING_CONTACT_IMPULSE + 1);
      this.race.update(dt, this.observations(speed));
    }
  }
}

/** Move every rival out of the slipstream window (60-120 m ahead, less than half of the smallest test lap) but those listed. */
function spread(field: Field, except: readonly string[] = []): void {
  ids.slice(1).forEach((id, i) => {
    if (!except.includes(id)) field.place(id, 60 + 15 * i);
  });
}

const power = (race: RaceManager, id: string) => {
  const target = race.drafting!.target;
  assert.equal(target?.id, id);
  return target!.power;
};

test("DRAFTING is a playable six-car mode with no boost, raced from CMODE and in cups", () => {
  assert.ok(isSupportedRaceMode("DRAFTING"));
  assert.equal(DRAFTING_CARS, 6);
  const line = circuit();
  assert.throws(() => new RaceManager({ line, entrants: entrants.slice(0, 5), laps: 1, mode: "DRAFTING", drafting: rules }),
    /6 cars/);
  assert.throws(() => new RaceManager({ line, entrants, laps: 1, mode: "DRAFTING" }), /time limit/);
  assert.throws(() => new RaceManager({ line, entrants, laps: 1, mode: "DRAFTING", drafting: { ...rules, timeLimit: 0 } }),
    /time limit/);
  assert.equal(playerDrivingInput("DRAFTING", { ...EMPTY_DRIVING, boost: true }).boost, false);
  // Catch-up stays the ROPT choice, as in a standard race.
  assert.equal(aiReferenceGap({ catchUp: true, mode: "DRAFTING" }, 25), 25);
  assert.equal(aiReferenceGap({ catchUp: false, mode: "DRAFTING" }, 25), undefined);
  // Cups race DRAFTING rounds, as the Rust port's do (COMPETITION10 is unlocked in both builds).
  const cup = {
    id: "C", number: 1, titleKey: "T", icon: "I", cup: "C", difficulty: "MEDIUM" as const, playerCarId: "a",
    opponentCarIds: ["b", "c", "d", "e", "f"], rounds: [{ trackId: "engaf", laps: 2, gameplayId: "DRAFTING" }],
  };
  assert.deepEqual(unsupportedCupModes(cup), []);
  assert.equal(isCupPlayable(cup), true);
  // Its round races the cup's listed field, which must fill the six-car grid.
  assert.equal(isCupPlayable({ ...cup, opponentCarIds: ["b"] }), false);
  assert.equal(new CupSession(cup).currentRound?.mode, "DRAFTING");
  // CMPDS's next round shows no laps for a timed round (it never ends on them).
  assert.equal(cupRoundDetail("ENGLAND", "DRAFTING", "DRAFTING", "3 LAPS"), "ENGLAND, DRAFTING");
  assert.equal(cupRoundDetail("ENGLAND", "OVERTAKE", "OVERTAKE", "3 LAPS"), "ENGLAND, OVERTAKE");
  assert.equal(cupRoundDetail("ENGLAND", "STANDARD RACE", "RACING", "3 LAPS"), "ENGLAND, STANDARD RACE, 3 LAPS");
  // Other modes carry no drafting state, and a contact report changes nothing in them.
  const racing = new RaceManager({ line, entrants, laps: 3, mode: "RACING" });
  racing.reportContact("p", "a1", 1e6);
  assert.equal(racing.drafting, undefined);
  assert.equal(racing.draftingRules, undefined);
});

test("COMPETITION10's DRAFTING rounds play: no COMP.DAT cup needs a mode the engine does not play", realData, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const { parseCompetitions } = await import("../src/formats/databases");
  const cups = cupDefinitions(parseCompetitions(await vfs.readText("DATA/ASCII/COMP.DAT")));
  const locked = cups.filter(cup => unsupportedCupModes(cup).length).map(cup => [cup.id, unsupportedCupModes(cup)]);
  assert.deepEqual(locked, []);
});

test("DRTIME's repeated tracks load only through the DRAFTING loader, and only when identical", realData, async () => {
  const drtime = tuning("DRTIME.DAT");
  // The strict shared parser still rejects the file (as fr3-formats' corpus test records), so no other file changes.
  assert.throws(() => parseTrackGroupValues(drtime), /duplicate track "ENGAR"/);
  const table = parseTrackGroupValues(drtime, { identicalDuplicateTracks: true });
  // 141 :TRACK blocks, 14 of them (the reverse tracks, ENGAR first) repeated row for row.
  assert.equal((drtime.match(/^:TRACK /gm) ?? []).length, 141);
  assert.equal(table.size, 127);
  assert.deepEqual(table.get("engar")?.carGroups.get("OFFROAD"), [25, 22.5, 20]);
  // A repeat with any different row still fails, with or without the option.
  const twice = (second: string) => `:TRACK ENGAR\n:CAR_GROUP_TYPE CLASSIC 20.0f 17.5f 15.0f\n`
    + `:TRACK ENGAR\n:CAR_GROUP_TYPE ${second}\n`;
  assert.throws(() => parseTrackGroupValues(twice("CLASSIC 20.0f 17.5f 15.0f")), /duplicate track/);
  assert.equal(parseTrackGroupValues(twice("CLASSIC 20.0f 17.5f 15.0f"), { identicalDuplicateTracks: true }).size, 1);
  assert.throws(() => parseTrackGroupValues(twice("CLASSIC 20.0f 17.5f 15.5f"), { identicalDuplicateTracks: true }),
    /different rows/);
  assert.throws(() => parseTrackGroupValues(twice("MODERN 20.0f 17.5f 15.0f"), { identicalDuplicateTracks: true }),
    /different rows/);
  // DRMOD has no repeats; it parses either way.
  assert.equal(parseTrackGroupValues(tuning("DRMOD.DAT")).size, 125);
});

test("the tables give the clock (0 reads 90 s) and the rivals' power (-0.1 reads GAMEDATA) per track, group and level", realData, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  const game = (level: "EASY" | "MEDIUM" | "HARD") => tables.game.difficulty[level];
  // GAMEDATA's default: -0.05 on every level, so 0.95 power.
  for (const level of ["EASY", "MEDIUM", "HARD"] as const) assert.equal(game(level).AI_DRAFTING_POWER_MODIFIER, -0.05);
  assert.equal(aiPowerMultiplier("DRAFTING", game("MEDIUM")), 0.95);
  // ENGAF CLASSIC: 20 / 17.5 / 15 s, and DRMOD -0.16 overrides (0.84 power).
  assert.deepEqual(draftingRules(tables.drafting, "ENGAF", "CLASSIC", "EASY", game("EASY")), { timeLimit: 20, aiPower: 0.84 });
  assert.deepEqual(draftingRules(tables.drafting, "engaf", "CLASSIC", "MEDIUM", game("MEDIUM")).timeLimit, 17.5);
  assert.deepEqual(draftingRules(tables.drafting, "ENGAF", "CLASSIC", "HARD", game("HARD")).timeLimit, 15);
  // ENGAF VINTAGE: DRTIME 0 reads the 90 s default, and DRMOD -0.1 reads GAMEDATA's -0.05.
  assert.deepEqual(draftingRules(tables.drafting, "ENGAF", "VINTAGE", "MEDIUM", game("MEDIUM")),
    { timeLimit: DRAFTING_DEFAULT_TIME, aiPower: 0.95 });
  // ENGBF MODERN: 30 s, DRMOD -0.06.
  assert.deepEqual(draftingRules(tables.drafting, "ENGBF", "MODERN", "MEDIUM", game("MEDIUM")), { timeLimit: 30, aiPower: 0.94 });
  // HIGH_PERFORMANCE reads PERFORMANCE, as OVERTAKE does.
  assert.deepEqual(draftingRules(tables.drafting, "ENGAF", "HIGH_PERFORMANCE", "MEDIUM", game("MEDIUM")),
    draftingRules(tables.drafting, "ENGAF", "PERFORMANCE", "MEDIUM", game("MEDIUM")));
  // No row at all (an unknown track or group): both defaults.
  assert.deepEqual(draftingRules(tables.drafting, "NOWHERE", "CLASSIC", "MEDIUM", game("MEDIUM")), { timeLimit: 90, aiPower: 0.95 });
  // Every installed track and every installed car's group has a clock and a sane power on every level.
  const groups = new Set(installedSweepCars(vfs, tables)
    .map(id => resolveCarConfig(tables.vehicles, id).car.fields.TIME_CAR_GROUP_TYPE));
  for (const track of installedSweepTracks(vfs, tables)) {
    assert.ok(tables.drafting.time.has(track.toLowerCase()), `DRTIME has ${track}`);
    for (const group of groups) {
      for (const level of ["EASY", "MEDIUM", "HARD"] as const) {
        const { timeLimit, aiPower } = draftingRules(tables.drafting, track, group, level, game(level));
        assert.ok(timeLimit >= 15 && timeLimit <= 90 && aiPower > 0 && aiPower <= 1.1, `${track} ${group} ${level}`);
      }
    }
  }
});

test("a game tree without the DRAFTING tables still loads, and DRAFTING then reads the defaults", async () => {
  const empty: DraftingTables = await loadDraftingTables({ has: () => false, readText: async () => "" });
  assert.deepEqual([empty.time.size, empty.aiMod.size], [0, 0]);
  const game = parseGameData(readFileSync(`${gameRoot}/DATA/ASCII/GAMEDATA.DAT`, "latin1"));
  assert.deepEqual(draftingRules(empty, "ENGAF", "CLASSIC", "MEDIUM", game.difficulty.MEDIUM), { timeLimit: 90, aiPower: 0.95 });
});

test("the player starts at the back of the usual grid, every rival ahead to be caught", () => {
  const line = circuit();
  const race = new RaceManager({ line, entrants, laps: DRAFTING_LAPS, mode: "DRAFTING", drafting: rules });
  const racing = new RaceManager({ line, entrants, laps: 1, mode: "RACING" });
  const player = race.grid.find(slot => slot.id === "p")!;
  // The six slots of a standard grid; the player takes the last, the rivals the first five in order.
  assert.deepEqual(race.grid.map(slot => slot.progress).sort((a, b) => a - b),
    racing.grid.map(slot => slot.progress).sort((a, b) => a - b));
  assert.equal(player.progress, racing.grid[5]!.progress);
  assert.deepEqual(race.grid.filter(slot => slot.id !== "p").map(slot => slot.progress), racing.grid.slice(0, 5).map(slot => slot.progress));
  assert.ok(race.grid.every(slot => slot === player || slot.progress > player.progress));
  const status = race.drafting!;
  assert.deepEqual([status.timeLimit, status.timeLeft, status.caught, status.rivals, status.result, status.target],
    [30, 30, 0, 5, null, null]);
});

test("following a rival inside the slipstream window drains its bar; outside it, nothing drains", () => {
  const race = draftingRace();
  const field = new Field(circuit(), race);
  spread(field, ["a1"]);
  field.place("a1", 10);
  field.run(10); // 1 s
  assert.ok(Math.abs(power(race, "a1") - (1 - 1 / DRAFTING_DRAIN_SECONDS)) < 1e-9);
  assert.equal(race.drafting!.target!.following, true);
  // Out of the window: too far back, too close, too far to the side, or crawling. The bar holds.
  for (const [gap, lateral, speed] of [
    [DRAFTING_MAX_GAP + 1, 0, 20], [DRAFTING_MIN_GAP - 1, 0, 20], [10, DRAFTING_LATERAL + 0.1, 20], [10, 0, 2],
  ] as const) {
    field.place("a1", gap, lateral);
    const before = power(race, "a1");
    field.run(5, 0.1, { speed });
    // The last rival followed stays on the HUD, its bar unchanged and no longer followed.
    assert.equal(power(race, "a1"), before, `gap ${gap} lateral ${lateral} speed ${speed}`);
    assert.equal(race.drafting!.target!.following, false);
  }
  // Back inside the window (edges included), it drains again; a rival behind the player never drains.
  field.place("a1", DRAFTING_MAX_GAP - 0.01, -(DRAFTING_LATERAL - 0.01));
  field.run(1);
  assert.ok(power(race, "a1") < 2 / 3);
  field.place("a1", -10);
  const before = power(race, "a1");
  field.run(5);
  assert.equal(power(race, "a1"), before);
});

test("the nearest rival in the window is the one followed", () => {
  const race = draftingRace();
  const field = new Field(circuit(), race);
  spread(field, ["a1", "a2"]);
  field.place("a1", 15);
  field.place("a2", 8);
  field.run(5);
  assert.equal(race.drafting!.target!.id, "a2");
});

test("contact refills the rival's bar once per hit, and the bar never drains while they touch", () => {
  const race = draftingRace();
  const field = new Field(circuit(), race);
  spread(field, ["a1"]);
  field.place("a1", 10);
  field.run(15); // 1.5 s: half the bar
  assert.ok(Math.abs(power(race, "a1") - 0.5) < 1e-9);
  // A new hit gives back DRAFTING_CONTACT_REFILL; staying in contact gives nothing more and drains nothing.
  field.run(5, 0.1, { contact: ["a1"] });
  assert.ok(Math.abs(power(race, "a1") - (0.5 + DRAFTING_CONTACT_REFILL)) < 1e-9);
  assert.equal(race.drafting!.target!.following, false);
  // Frames without an impulse inside DRAFTING_CONTACT_HOLD (cars pressed together) are the same contact: a hit after
  // them refills nothing, and nothing drains meanwhile.
  field.run(2);
  assert.ok(Math.abs(power(race, "a1") - 0.75) < 1e-9);
  assert.equal(race.drafting!.target!.following, false);
  field.run(1, 0.1, { contact: ["a1"] });
  assert.ok(Math.abs(power(race, "a1") - 0.75) < 1e-9);
  // Separating for the whole hold (the hold ends on the third frame, which drains) and hitting again refills again
  // (capped at a full bar).
  assert.equal(DRAFTING_CONTACT_HOLD, 0.3);
  field.run(3);
  assert.equal(race.drafting!.target!.following, true);
  field.run(1, 0.1, { contact: ["a1"] });
  assert.ok(Math.abs(power(race, "a1") - Math.min(1, 0.75 - 0.1 / DRAFTING_DRAIN_SECONDS + DRAFTING_CONTACT_REFILL)) < 1e-9);
  // Light touches, and hits between two rivals, are not contact.
  const level = power(race, "a1");
  race.reportContact("p", "a1", DRAFTING_CONTACT_IMPULSE);
  race.reportContact("a2", "a1", 1e6);
  race.reportContact("p", "nobody", 1e6);
  field.place("a1", 50);
  field.run(1);
  assert.equal(power(race, "a1"), level);
});

test("an empty bar catches the rival: it leaves the race, takes the last place open, and the clock gains its limit", () => {
  const race = draftingRace();
  const field = new Field(circuit(), race);
  spread(field, ["a3"]);
  field.place("a3", 10);
  field.run(29, 0.1); // 2.9 s: still in
  assert.equal(race.isEliminated("a3"), false);
  field.run(2, 0.1);
  const status = race.drafting!;
  assert.equal(race.isEliminated("a3"), true);
  assert.equal(status.caught, 1);
  assert.deepEqual(status.catches.map(c => c.id), ["a3"]);
  assert.ok(Math.abs(status.catches[0]!.time - 3) < 1e-9);
  // 30 s - 3.1 s + 30 s.
  assert.ok(Math.abs(status.timeLeft - (60 - 3.1)) < 1e-9, `${status.timeLeft}`);
  assert.equal(status.target, null, "a caught rival leaves the HUD");
  assert.equal(race.racingCount, 5);
  assert.equal(race.phase, "RACING");
  assert.equal(race.standings.find(s => s.id === "a3")!.place, 6);
  // A caught car's observations are ignored from now on.
  const progress = race.standings.find(s => s.id === "a3")!.progress;
  field.run(5);
  assert.equal(race.standings.find(s => s.id === "a3")!.progress, progress);
});

test("catching all five wins at once; laps never end the race", () => {
  const line = circuit(50); // 314 m: the player completes laps on the way
  const race = draftingRace(line);
  const field = new Field(line, race);
  for (const [index, id] of ids.slice(1).entries()) {
    spread(field, [id]);
    field.place(id, 10);
    field.run(31, 0.1, { metres: 4 });
    assert.equal(race.drafting!.caught, index + 1, id);
    // Park the caught car far away (its observations no longer count anyway).
    field.place(id, 1000);
  }
  const status = race.drafting!;
  assert.equal(status.result, "WON");
  assert.equal(race.phase, "FINISHED");
  assert.ok(race.standings.find(s => s.isPlayer)!.completedLaps >= 1, "laps completed without finishing");
  assert.equal(race.standings.find(s => s.isPlayer)!.place, 1);
  // The last catch (at 15.4 s) adds no time: the clock keeps what was left, 30 s plus four extensions minus 15.4 s.
  const timeLeft = status.timeLeft;
  assert.ok(Math.abs(timeLeft - (30 + 4 * 30 - 15.4)) < 1e-9, `${timeLeft}`);
  field.run(10);
  assert.equal(race.drafting!.timeLeft, timeLeft);
  assert.deepEqual(draftingSnapshot(race.drafting!), {
    timeLeft, timeLimit: 30, caught: 5, rivals: 5, result: "WON", target: null,
  });
});

test("the clock runs out at 0: the race is lost, the step cut short there", () => {
  const race = draftingRace(circuit(), { timeLimit: 2 });
  const field = new Field(circuit(), race);
  spread(field);
  field.run(15, 0.15); // 2.25 s of frames
  const status = race.drafting!;
  assert.equal(status.result, "LOST");
  assert.equal(status.timeLeft, 0);
  assert.equal(race.phase, "FINISHED");
  assert.ok(Math.abs(race.elapsedRaceTime - 2) < 1e-9, `${race.elapsedRaceTime}`);
  assert.equal(status.caught, 0);
});

test("the HUD shows the clock, the cars left, the followed rival's bar and the catch callouts", () => {
  const source: RaceHudSource = {
    speedMps: 30, rpm: 4000, maxRpm: 7000, gear: 3, units: "MPH", approxTopSpeedMph: 150,
    cameraMode: "CHASE_FAR", forwardCameraMode: "CHASE_FAR", position: 2, participants: 6, lap: 1, laps: 1,
    currentLapSeconds: 10, lastLapSeconds: 50, bestLapSeconds: 50, mode: "DRAFTING", boostActive: false, boostTimer: 0,
    boostCharges: 2, wrongWay: false, phase: "RACING", phaseElapsed: 30, mapEnabled: false, course: [], cars: [],
    drafting: { timeLeft: 42.2, caught: 2, rivals: 5, target: { id: "ai-3", power: 0.5, following: true } },
    carNames: new Map([["ai-3", "FOCUS"]]),
    draftingNotice: { name: "PUMA", time: 1, extension: true },
    labels: { TIME: "TIME", CARS_LEFT: "VEHICLES LEFT", CAUGHT: "CAUGHT", TIME_EXTENSION: "TIME EXTENSION!", POSITION: "POSITION", LAP: "LAP" },
  };
  const input = buildRaceHudInput(source);
  assert.deepEqual(input.drafting, {
    timeLeft: 42.2, left: 3, rivals: 5, target: { name: "FOCUS", power: 0.5, following: true },
    notice: { name: "PUMA", time: 1, extension: true },
  });
  assert.equal(input.boost, undefined, "no boost bar of the player's own");
  const ops = buildHudDrawList(input);
  const texts = ops.flatMap(op => (op.kind === "text" || op.kind === "numerals" ? [op.text] : []));
  for (const text of ["TIME", ">0:43", "VEHICLES LEFT", ">3<D/5", "FOCUS", "PUMA CAUGHT", "TIME EXTENSION!"]) {
    assert.ok(texts.includes(text), `${text} in ${texts.join("|")}`);
  }
  assert.ok(!texts.includes("POSITION") && !texts.includes("LAP"), texts.join("|"));
  assert.ok(!ops.some(op => op.kind === "sprite" && op.key === "PANEL/pantimer"), "no lap timer rows");
  // The bar: the boost panel's ten lower segments, about half lit; the name in the focus gold while following.
  assert.ok(ops.some(op => op.kind === "sprite" && op.key === "PANEL/panbst"));
  assert.equal(ops.filter(op => op.kind === "sprite" && op.key === "PANEL/boostbit").length, 20);
  const name = ops.find(op => op.kind === "text" && op.text === "FOCUS");
  assert.deepEqual(name?.kind === "text" ? name.colour : undefined, [255, 249, 135, 255]);
  assert.deepEqual(draftingBarInput(0.5), { active: false, energy: 3.5, charges: 0 });
  assert.deepEqual(draftingBarInput(Number.NaN), { active: false, energy: 0, charges: 0 });
  assert.equal(draftingCaughtText("PUMA", { CAUGHT: "EINGEHOLT" }), "PUMA EINGEHOLT");
  assert.equal(draftingCaughtText(undefined), "CAUGHT");
  // German's VEHICLES LEFT label moves left to end at the screen edge, as OVERTAKE's count label does.
  const label = (width: number) => buildHudDrawList({ ...input, measureText: () => width })
    .flatMap(op => (op.kind === "text" && op.text === "VEHICLES LEFT" ? [op] : []))[0];
  assert.deepEqual([label(120)?.x, label(234)?.x], [473, 406]);
  // Before any rival is followed there is no bar; the last catch shows no TIME EXTENSION!.
  const plain = buildHudDrawList(buildRaceHudInput({
    ...source, drafting: { ...source.drafting!, target: null }, draftingNotice: { name: "PUMA", time: 1, extension: false },
  }));
  assert.ok(!plain.some(op => op.kind === "sprite" && op.key === "PANEL/panbst"));
  assert.ok(!plain.some(op => op.kind === "text" && op.text === "TIME EXTENSION!"));
  // Other modes ignore the drafting fields.
  const racing = buildRaceHudInput({ ...source, mode: "RACING" });
  assert.equal(racing.drafting, undefined);
});

test("RCRES shows YOU WIN or YOU LOSE, the rivals drafted and, on a win, the time remaining", () => {
  const empty: TranslationTable = { entries: new Map(), lowerIndex: new Map(), lineCount: 0, commentLines: 0, blankLines: 0 };
  assert.deepEqual(draftingResultRows(empty, { caught: 5, rivals: 5, result: "WON", timeLeft: 12.345 }), {
    title: "YOU WIN", rows: [["OPPONENTS DRAFTED", "5/5"], ["TIME REMAINING", "00:12.34"]],
  });
  assert.deepEqual(draftingResultRows(empty, { caught: 2, rivals: 5, result: "LOST", timeLeft: 0 }), {
    title: "YOU LOSE", rows: [["OPPONENTS DRAFTED", "2/5"]],
  });
});

test("race-sweep --mode DRAFTING races to a result, removes caught rivals and reports the catches", realData, async () => {
  const vfs = await NodeVfs.open(gameRoot);
  const tables = await loadSweepTables(vfs);
  const track = await loadSweepTrack(vfs, tables, "ENGBF");
  const result = runSweepTrack(track, tables, { mode: "DRAFTING", seconds: Infinity });
  // SHELBY_GR1 (the stand-in player) is PERFORMANCE: ENGBF gives it 30 s a catch, and DRMOD -0.1 reads GAMEDATA.
  assert.equal(resolveCarConfig(tables.vehicles, "SHELBY_GR1").car.fields.TIME_CAR_GROUP_TYPE, "PERFORMANCE");
  const drafting = result.drafting!;
  assert.deepEqual([drafting.timeLimit, drafting.aiPower, drafting.rivals], [30, 0.95, 5]);
  assert.ok(drafting.caught >= 1, `caught ${drafting.caught}`);
  // The race ends on its result: lost at 30 s plus 30 s per catch, or won with time left.
  if (drafting.won) assert.ok(drafting.caught === 5 && drafting.timeLeft > 0);
  else assert.ok(Math.abs(drafting.raceTime - 30 * (1 + drafting.caught)) < 0.05, `${drafting.raceTime}`);
  assert.ok(result.cars.every(car => !car.nan));
  const totals = summarizeSweep([result]);
  assert.deepEqual(totals.drafting, { tracks: 1, won: drafting.won ? 1 : 0, caught: drafting.caught, rivals: 5 });
  assert.throws(() => runSweepTrack(track, tables, { mode: "DRAFTING", lineup: ["SHELBY_GR1"] }), /6 cars/);
  const racing = runSweepTrack(track, tables, { seconds: 1 });
  assert.equal(racing.drafting, undefined);
  assert.equal(summarizeSweep([racing]).drafting, undefined);
});
