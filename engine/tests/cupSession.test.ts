import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { parseCompetitions } from "../src/formats/databases";
import {
  competitionNumber, CUP_PLAYER_ID, CUP_POINTS, cupDefinitions, CupSession, isCupPlayable, pointsForPlace,
  unsupportedCupModes, type CupDefinition,
} from "../src/game/cupSession";

const compPath = fileURLToPath(new URL("../../game/DATA/ASCII/COMP.DAT", import.meta.url));
const realData = { skip: !existsSync(compPath) };
const realCups = () => cupDefinitions(parseCompetitions(readFileSync(compPath, "latin1")));

const cup = (patch: Partial<CupDefinition> = {}): CupDefinition => ({
  id: "COMPETITION2", number: 2, titleKey: "TXT_COMPETITION_TITLE_2", icon: "CMP_OFF", cup: "CMP_OFF",
  difficulty: "MEDIUM", playerCarId: "P", opponentCarIds: ["A", "B", "C", "D", "E"],
  rounds: [
    { trackId: "JAPCF", laps: 3, gameplayId: "RACING_BOOST" },
    { trackId: "JAPAF", laps: 2, gameplayId: "RACING" },
    { trackId: "ENGCR", laps: 3, gameplayId: "ELIMINATION" },
  ],
  ...patch,
});
/** A finishing order as RCRES lists it: car ids, `P` is the player. */
const order = (...ids: string[]) => ids.map(carId => ({ carId, isPlayer: carId === "P" }));

test("COMP.DAT: every cup is playable with a 6-car field, COMPETITION10's DRAFTING rounds included", realData, () => {
  const cups = realCups();
  assert.deepEqual(cups.map(c => c.id), Array.from({ length: 14 }, (_, i) => `COMPETITION${i + 1}`));
  assert.deepEqual(cups.map(c => c.number), Array.from({ length: 14 }, (_, i) => i + 1));
  const playable = cups.filter(c => isCupPlayable(c)).map(c => c.id);
  assert.deepEqual(playable, cups.map(c => c.id));
  // COMPETITION10, the one cup with DRAFTING rounds (2 and 4, with OVERTAKE and ELIMINATION between), plays them.
  const drafting = cups[9]!;
  assert.deepEqual(drafting.rounds.map(round => round.gameplayId),
    ["OVERTAKE", "DRAFTING", "ELIMINATION", "DRAFTING", "OVERTAKE"]);
  assert.deepEqual(unsupportedCupModes(drafting), []);
  const session = new CupSession(drafting);
  session.recordRound(order("P", "A", "B", "C", "D", "E"));
  assert.deepEqual(session.currentRound, { ...drafting.rounds[1]!, mode: "DRAFTING" });
  // RACELINE unlocks cups 7-9 and 11-14: each has at least one RACELINE round and no other unplayed mode.
  const racelineCups = cups.filter(c => c.rounds.some(round => round.gameplayId === "RACELINE")).map(c => c.number);
  assert.deepEqual(racelineCups, [7, 8, 9, 11, 12, 13, 14]);
  for (const cup of cups.filter(c => racelineCups.includes(c.number))) {
    assert.deepEqual(unsupportedCupModes(cup), [], cup.id);
    assert.ok(new CupSession(cup).currentRound, cup.id);
  }
  // One CAR_TYPE plus five :CAR entries: exactly ELIMINATION's and RACELINE's fixed six-car grid. Cups 4-6 also list
  // the player's CAR_TYPE among the five, so one rival drives the player's model.
  for (const playableCup of cups.slice(0, 6)) {
    assert.equal(playableCup.opponentCarIds.length, 5, playableCup.id);
    assert.equal(playableCup.opponentCarIds.includes(playableCup.playerCarId), playableCup.number >= 4, playableCup.id);
  }
  for (const playableCup of cups.filter(c => racelineCups.includes(c.number))) {
    assert.equal(playableCup.opponentCarIds.length, 5, playableCup.id);
  }
  const chrome = cups[1]!;
  assert.equal(chrome.titleKey, "TXT_COMPETITION_TITLE_2");
  assert.equal(chrome.playerCarId, "THUNDERBIRD_66");
  assert.deepEqual(chrome.opponentCarIds,
    ["RANCH_1975", "46_CONVERTIBLE_CLASSIC", "49_COUPE_MOVIE_CLASSIC", "FAIRLANE_66", "THUNDERBIRD"]);
  assert.equal(chrome.difficulty, "MEDIUM");
  assert.deepEqual([chrome.icon, chrome.cup], ["CMP_OFF", "CMP_OFF"]);
  assert.deepEqual(chrome.rounds, [
    { trackId: "JAPCF", laps: 3, gameplayId: "RACING_BOOST" },
    { trackId: "JAPAF", laps: 2, gameplayId: "RACING" },
    { trackId: "ENGCR", laps: 3, gameplayId: "ELIMINATION" },
  ]);
  assert.equal(cups[0]!.difficulty, "EASY");
});

test("installed checks lock a cup whose car, rival or track is missing", () => {
  assert.equal(isCupPlayable(cup()), true);
  assert.equal(isCupPlayable(cup(), { hasCar: id => id !== "C" }), false);
  assert.equal(isCupPlayable(cup(), { hasCar: id => id !== "P" }), false);
  assert.equal(isCupPlayable(cup(), { hasTrack: id => id !== "ENGCR" }), false);
  assert.equal(isCupPlayable(cup({ rounds: [] })), false);
  assert.equal(competitionNumber("COMPETITION12"), 12);
  assert.equal(competitionNumber("CUP"), 0);
});

test("points follow the finishing place, and a round starts the next until the cup is finished", () => {
  assert.deepEqual(CUP_POINTS, [10, 8, 6, 4, 2, 1]);
  assert.equal(pointsForPlace(1), 10);
  assert.equal(pointsForPlace(7), 0);
  const session = new CupSession(cup());
  assert.deepEqual(session.entrants.map(e => e.id), [CUP_PLAYER_ID, "A", "B", "C", "D", "E"]);
  assert.equal(session.roundIndex, 0);
  assert.equal(session.roundCount, 3);
  assert.deepEqual(session.currentRound, { trackId: "JAPCF", laps: 3, gameplayId: "RACING_BOOST", mode: "RACING_BOOST" });
  assert.equal(session.finished, false);

  const first = session.recordRound(order("A", "P", "B", "C", "D", "E"));
  assert.deepEqual(first.order, ["A", CUP_PLAYER_ID, "B", "C", "D", "E"]);
  assert.equal(first.points.get(CUP_PLAYER_ID), 8);
  assert.equal(first.points.get("E"), 1);
  assert.equal(session.placeIn(0), 2);
  assert.equal(session.placeIn(1), undefined);
  assert.equal(session.roundIndex, 1);
  assert.equal(session.currentRound?.mode, "RACING");

  session.recordRound(order("P", "A", "B", "C", "D", "E"));
  assert.equal(session.pointsOf(), 18);
  assert.equal(session.pointsOf("A"), 18);
  assert.equal(session.currentRound?.mode, "ELIMINATION");
  session.recordRound(order("P", "B", "A", "C", "D", "E"));
  assert.equal(session.finished, true);
  assert.equal(session.currentRound, undefined);
  assert.throws(() => session.recordRound(order("P")), /already finished/);
  assert.deepEqual(session.standings().map(row => [row.entrant.id, row.points, row.position]), [
    [CUP_PLAYER_ID, 28, 1], ["A", 24, 2], ["B", 20, 3], ["C", 12, 4], ["D", 6, 5], ["E", 3, 6],
  ]);
  assert.equal(session.playerPosition(), 1);
});

test("an Elimination round scores knocked-out cars from their locked places", () => {
  const session = new CupSession(cup({ rounds: [{ trackId: "ENGCR", laps: 3, gameplayId: "ELIMINATION" }] }));
  // RaceManager's standings: the final pair, then the lap-2 cut (3rd-4th), then the lap-1 cut (5th-6th).
  const result = session.recordRound(order("C", "A", "P", "E", "D", "B"));
  assert.deepEqual([...result.points], [[CUP_PLAYER_ID, 6], ["A", 8], ["B", 1], ["C", 10], ["D", 2], ["E", 4]]);
  // A player knocked out on lap 1 still scores 5th-place points, ahead of the other lap-1 cut.
  const out = new CupSession(cup({ rounds: [{ trackId: "ENGCR", laps: 3, gameplayId: "ELIMINATION" }] }));
  out.recordRound(order("A", "B", "C", "D", "P", "E"));
  assert.equal(out.pointsOf(), 2);
  assert.equal(out.playerPosition(), 5);
});

test("ties break on count-back, then the latest round, then the field order", () => {
  const two = cup({ rounds: cup().rounds.slice(0, 2) });
  // P and A both score 18 (10 + 8): A won the latest round, P the first; neither has more wins, so the latest
  // round decides.
  const session = new CupSession(two);
  session.recordRound(order("P", "A", "B", "C", "D", "E"));
  session.recordRound(order("A", "P", "B", "C", "D", "E"));
  assert.deepEqual(session.standings().slice(0, 2).map(row => [row.entrant.id, row.points]), [["A", 18], [CUP_PLAYER_ID, 18]]);

  // Count-back: B 1st (10) + 5th (2) = 12 and C 3rd (6) + 3rd (6) = 12; B has a win, so B is ahead.
  const countBack = new CupSession(two);
  countBack.recordRound(order("B", "A", "C", "D", "P", "E"));
  countBack.recordRound(order("A", "P", "C", "D", "B", "E"));
  const rows = countBack.standings();
  const row = (id: string) => rows.find(r => r.entrant.id === id)!;
  assert.equal(row("B").points, 12);
  assert.equal(row("C").points, 12);
  assert.ok(row("B").position < row("C").position);

  // Nothing raced: the field order (player first, then the :CAR order).
  assert.deepEqual(new CupSession(two).standings().map(r => r.entrant.id), [CUP_PLAYER_ID, "A", "B", "C", "D", "E"]);
});

test("finishing rows map to entrants by the player flag and by car id; strangers and absentees score nothing", () => {
  // The player drives a car that is also in the field: the flagged row is the player, the other is the AI.
  const mirror = new CupSession(cup({ playerCarId: "A" }));
  const result = mirror.recordRound([
    { carId: "a" }, { carId: "A", isPlayer: true }, { carId: "ZZ" }, { carId: "B" }, { carId: "C" },
  ]);
  assert.deepEqual(result.order, ["A", CUP_PLAYER_ID, "B", "C"]);
  assert.equal(result.points.get("A"), 10);
  assert.equal(result.points.get(CUP_PLAYER_ID), 8);
  assert.equal(result.points.get("B"), 4, "the unknown car keeps 3rd place, so B is 4th");
  assert.equal(mirror.placeIn(0, "C"), 5);
  assert.equal(result.points.get("D"), 0);
  assert.equal(result.points.get("E"), 0);
  // Without a flag the first row with the player's car is the player.
  const unflagged = new CupSession(cup());
  unflagged.recordRound([{ carId: "B" }, { carId: "p" }]);
  assert.equal(unflagged.placeIn(0), 2);
  // Entrants that never raced sit behind those that did, in field order.
  assert.deepEqual(unflagged.standings().map(r => r.entrant.id), ["B", CUP_PLAYER_ID, "A", "C", "D", "E"]);
});

test("a cup without rounds, or with a mode the engine does not play, cannot start", () => {
  assert.throws(() => new CupSession(cup({ rounds: [] })), /no rounds/);
  const duel = cup({ rounds: [{ trackId: "ENGAF", laps: 4, gameplayId: "DUEL" }] });
  assert.deepEqual(unsupportedCupModes(duel), ["DUEL"]);
  assert.equal(isCupPlayable(duel), false);
  assert.throws(() => new CupSession(duel), /unsupported modes: DUEL/);
  // A DRAFTING round plays, as every mode the engine plays does.
  const drafting = cup({ rounds: [{ trackId: "ENGAF", laps: 4, gameplayId: "DRAFTING" }] });
  assert.deepEqual(unsupportedCupModes(drafting), []);
  assert.equal(isCupPlayable(drafting), true);
  // A fixed-grid round needs five rivals: the cup races its listed field, which the race would refuse.
  assert.equal(isCupPlayable(cup({ ...drafting, opponentCarIds: ["A", "B", "C", "D"] })), false);
  assert.equal(isCupPlayable(cup({
    rounds: [{ trackId: "ENGAF", laps: 2, gameplayId: "RACING" }], opponentCarIds: ["A", "B", "C", "D"],
  })), true);
  // A RACELINE round plays: its round carries the mode, with the cup's laps.
  const raceline = cup({ rounds: [{ trackId: "ENGAF", laps: 4, gameplayId: "RACELINE" }] });
  assert.deepEqual(unsupportedCupModes(raceline), []);
  assert.equal(isCupPlayable(raceline), true);
  assert.deepEqual(new CupSession(raceline).currentRound, { trackId: "ENGAF", laps: 4, gameplayId: "RACELINE", mode: "RACELINE" });
});
