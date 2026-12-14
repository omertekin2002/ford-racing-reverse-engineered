import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { parseCompetitions } from "../src/formats/databases";
import {
  clearCupProgress, CUP_PROGRESS_KEY, cupProgressOf, loadCupProgress, parseCupProgress, saveCupProgress,
  type CupProgressStorage,
} from "../src/game/cupProgress";
import { CUP_PLAYER_ID, cupDefinitions, CupSession, isCupPlayable, type CupDefinition } from "../src/game/cupSession";

const compPath = fileURLToPath(new URL("../../game/DATA/ASCII/COMP.DAT", import.meta.url));
const realData = { skip: !existsSync(compPath) };

const definition = (patch: Partial<CupDefinition> = {}): CupDefinition => ({
  id: "COMPETITION2", number: 2, titleKey: "TXT_COMPETITION_TITLE_2", difficulty: "MEDIUM", playerCarId: "P",
  opponentCarIds: ["A", "B", "C", "D", "E"],
  rounds: [
    { trackId: "JAPCF", laps: 3, gameplayId: "RACING_BOOST" },
    { trackId: "JAPAF", laps: 2, gameplayId: "RACING" },
    { trackId: "ENGCR", laps: 3, gameplayId: "ELIMINATION" },
  ],
  ...patch,
});
const cups = [
  { definition: definition(), playable: true },
  { definition: definition({ id: "COMPETITION7", rounds: [{ trackId: "ENGAF", laps: 4, gameplayId: "RACELINE" }] }), playable: false },
];
const cup3Elimination = { trackId: "ENGCR", laps: 3, gameplayId: "ELIMINATION" } as const;
const order = (...ids: string[]) => ids.map(carId => ({ carId, isPlayer: carId === "P" }));
const json = (value: unknown) => JSON.stringify(value);

/** In-memory storage with the calls it received. */
function memoryStorage(initial: Record<string, string> = {}) {
  const records = new Map(Object.entries(initial));
  const storage: CupProgressStorage = {
    getItem: key => records.get(key) ?? null,
    setItem: (key, value) => { records.set(key, value); },
    removeItem: key => { records.delete(key); },
  };
  return { storage, records };
}

/** Everything a resumed session must reproduce: per-round places and points, totals, and the standings. */
const snapshot = (session: CupSession) => ({
  roundIndex: session.roundIndex,
  rounds: session.rounds.map(round => ({ order: round.order, places: [...round.places], points: [...round.points] })),
  totals: session.entrants.map(entrant => [entrant.id, session.pointsOf(entrant.id)]),
  standings: session.standings().map(row => [row.entrant.id, row.points, row.position]),
});

test("COMP.DAT: a cup saved after each round resumes with identical places, points and standings", realData, () => {
  const all = cupDefinitions(parseCompetitions(readFileSync(compPath, "latin1")));
  const menuCups = all.map(cup => ({ definition: cup, playable: isCupPlayable(cup) }));
  const playable = all.filter(cup => isCupPlayable(cup));
  assert.equal(playable.length, 14, "every cup, COMPETITION10's DRAFTING rounds included");
  let resumedAfterElimination = 0;
  let resumedAfterRaceline = 0;
  let resumedAfterDrafting = 0;
  for (const cup of playable) {
    const live = new CupSession(cup);
    const field = live.entrants.map(entrant => ({ carId: entrant.carId, isPlayer: entrant.isPlayer }));
    for (let round = 0; round < cup.rounds.length - 1; round++) {
      // A different finishing order each round (rotated field); Elimination rows already sit in locked places,
      // and in one round a stranger holds 3rd, so the places after it are kept as raced.
      const rows = field.map((_, i) => field[(i + round * 2 + cup.number) % field.length]!);
      if (round === 1) rows.splice(2, 0, { carId: "NOT_IN_THE_FIELD", isPlayer: false });
      live.recordRound(rows.slice(0, live.entrants.length));
      const text = json({ version: 1, ...cupProgressOf(live) });
      const resumed = parseCupProgress(text, menuCups);
      assert.ok(resumed, `${cup.id} after round ${round + 1}`);
      assert.equal(resumed.cupId, cup.id);
      assert.deepEqual(snapshot(resumed.session), snapshot(live), `${cup.id} after round ${round + 1}`);
      assert.deepEqual(resumed.session.currentRound, live.currentRound);
      if (cup.rounds[round]!.gameplayId === "ELIMINATION") resumedAfterElimination++;
      if (cup.rounds[round]!.gameplayId === "RACELINE") resumedAfterRaceline++;
      if (cup.rounds[round]!.gameplayId === "DRAFTING") resumedAfterDrafting++;
    }
  }
  // Elimination rounds before the last: COMPETITION3, 4, 6, 7, 8, 10, 11 (two), 12 and 14. RACELINE rounds before the
  // last: COMPETITION7 (two), 8, 12 and 14 (two). DRAFTING rounds before the last: COMPETITION10's two.
  assert.equal(resumedAfterElimination, 10);
  assert.equal(resumedAfterRaceline, 6);
  assert.equal(resumedAfterDrafting, 2);
});

test("COMP.DAT: a RACELINE cup's save is dropped if a rollback locks the cup again", realData, () => {
  const all = cupDefinitions(parseCompetitions(readFileSync(compPath, "latin1")));
  const cup13 = all.find(cup => cup.id === "COMPETITION13")!;
  assert.ok(isCupPlayable(cup13));
  const live = new CupSession(cup13);
  live.recordRound(live.entrants.map(entrant => ({ carId: entrant.carId, isPlayer: entrant.isPlayer })));
  const text = json({ version: 1, ...cupProgressOf(live) });
  const playableNow = all.map(cup => ({ definition: cup, playable: isCupPlayable(cup) }));
  assert.ok(parseCupProgress(text, playableNow), "resumes while RACELINE plays");
  // A build without RACELINE reports the cup unplayable: the save must not resume it, and it is removed.
  const lockedAgain = playableNow.map(cup => cup.definition.id === "COMPETITION13" ? { ...cup, playable: false } : cup);
  const { storage, records } = memoryStorage({ [CUP_PROGRESS_KEY]: text });
  assert.equal(loadCupProgress(storage, lockedAgain), undefined);
  assert.equal(records.has(CUP_PROGRESS_KEY), false);
});

test("an Elimination round with the player knocked out resumes with the locked places", () => {
  const cup = definition({ rounds: [cup3Elimination, cup3Elimination, cup3Elimination] });
  const live = new CupSession(cup);
  live.recordRound(order("C", "A", "B", "E", "P", "D"));
  live.recordRound(order("P", "B", "A", "C", "D", "E"));
  const saved = cupProgressOf(live);
  assert.deepEqual(saved, { cupId: "COMPETITION2", rounds: [
    ["C", "A", "B", "E", CUP_PLAYER_ID, "D"], [CUP_PLAYER_ID, "B", "A", "C", "D", "E"],
  ] });
  const resumed = parseCupProgress(json({ version: 1, ...saved }), [{ definition: cup, playable: true }])!;
  assert.deepEqual(snapshot(resumed.session), snapshot(live));
  // Finishing the cup either way gives the same final standings.
  live.recordRound(order("E", "D", "C", "B", "A", "P"));
  resumed.session.recordRound(order("E", "D", "C", "B", "A", "P"));
  assert.deepEqual(snapshot(resumed.session), snapshot(live));
});

test("a held place with no entrant (null) and absentees round-trip", () => {
  const live = new CupSession(definition());
  live.recordRound([{ carId: "A" }, { carId: "ZZ" }, { carId: "P", isPlayer: true }]);
  const saved = cupProgressOf(live);
  assert.deepEqual(saved.rounds, [["A", null, CUP_PLAYER_ID]]);
  const resumed = parseCupProgress(json({ version: 1, ...saved }), cups)!;
  assert.deepEqual(snapshot(resumed.session), snapshot(live));
  assert.equal(resumed.session.pointsOf(), 6);
});

test("invalid saves are ignored, removed from storage, and never throw", () => {
  const good = { version: 1, cupId: "COMPETITION2", rounds: [["player", "A", "B", "C", "D", "E"]] };
  const bad: Record<string, string> = {
    "malformed JSON": "{\"version\":1,",
    "not an object": "42",
    "unknown version": json({ ...good, version: 2 }),
    "missing version": json({ cupId: good.cupId, rounds: good.rounds }),
    "unknown cup": json({ ...good, cupId: "COMPETITION99" }),
    "unplayable cup": json({ ...good, cupId: "COMPETITION7" }),
    "cup id not a string": json({ ...good, cupId: 2 }),
    "rounds not an array": json({ ...good, rounds: "player" }),
    "no rounds raced": json({ ...good, rounds: [] }),
    "nothing left to race": json({ ...good, rounds: [good.rounds[0], good.rounds[0], good.rounds[0]] }),
    "too many rounds": json({ ...good, rounds: [good.rounds[0], good.rounds[0], good.rounds[0], good.rounds[0]] }),
    "foreign entrant id": json({ ...good, rounds: [["player", "A", "B", "C", "D", "THUNDERBIRD"]] }),
    "duplicate entrant (two places)": json({ ...good, rounds: [["player", "A", "A", "C", "D", "E"]] }),
    "place out of range": json({ ...good, rounds: [["player", "A", "B", "C", "D", null, "E"]] }),
    "round not an array": json({ ...good, rounds: [{ player: 1 }] }),
    "non-string id": json({ ...good, rounds: [["player", 7]] }),
  };
  for (const [name, text] of Object.entries(bad)) {
    assert.equal(parseCupProgress(text, cups), undefined, name);
    const { storage, records } = memoryStorage({ [CUP_PROGRESS_KEY]: text, other: "kept" });
    assert.equal(loadCupProgress(storage, cups), undefined, name);
    assert.equal(records.has(CUP_PROGRESS_KEY), false, `${name}: the key is removed`);
    assert.equal(records.get("other"), "kept");
  }
  assert.ok(parseCupProgress(json(good), cups), "the untouched save is valid");
  assert.equal(parseCupProgress(null, cups), undefined);
  assert.equal(parseCupProgress("", cups), undefined);
});

test("storage that is missing or throws never throws out of load, save or clear", () => {
  const session = new CupSession(definition());
  session.recordRound(order("P", "A", "B", "C", "D", "E"));
  const throwing: CupProgressStorage = {
    getItem: () => { throw new Error("SecurityError"); },
    setItem: () => { throw new Error("QuotaExceededError"); },
    removeItem: () => { throw new Error("SecurityError"); },
  };
  assert.equal(loadCupProgress(throwing, cups), undefined);
  assert.equal(saveCupProgress(throwing, session), false);
  assert.doesNotThrow(() => clearCupProgress(throwing));
  assert.equal(loadCupProgress(undefined, cups), undefined);
  assert.equal(saveCupProgress(undefined, session), false);
  assert.doesNotThrow(() => clearCupProgress(undefined));

  // A full quota on write drops the older save rather than leaving a stale one.
  const { storage, records } = memoryStorage({ [CUP_PROGRESS_KEY]: "old" });
  storage.setItem = () => { throw new Error("QuotaExceededError"); };
  assert.equal(saveCupProgress(storage, session), false);
  assert.equal(records.has(CUP_PROGRESS_KEY), false);

  // Storage without removeItem blanks the key instead; a blank key reads as no save.
  const legacy = new Map<string, string>();
  const noRemove: CupProgressStorage = { getItem: key => legacy.get(key) ?? null, setItem: (key, value) => { legacy.set(key, value); } };
  assert.equal(saveCupProgress(noRemove, session), true);
  assert.ok(loadCupProgress(noRemove, cups));
  clearCupProgress(noRemove);
  assert.equal(legacy.get(CUP_PROGRESS_KEY), "");
  assert.equal(loadCupProgress(noRemove, cups), undefined);
});

test("CupSession.restore rejects what recordRound could never have produced", () => {
  const cup = definition();
  assert.throws(() => CupSession.restore(cup, [[], [], [], []]), /only 3 rounds/);
  assert.throws(() => CupSession.restore(cup, [["player", "X"]]), /not in the field/);
  assert.throws(() => CupSession.restore(cup, [["player", "player"]]), /placed twice/);
  assert.throws(() => CupSession.restore(cup, [[null, null, null, null, null, null, "A"]]), /out of range/);
  assert.equal(CupSession.restore(cup, []).roundIndex, 0);
});
