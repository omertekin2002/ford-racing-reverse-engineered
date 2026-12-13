import type { Competition, DifficultyLevel } from "../formats/databases";
import {
  DRAFTING_CARS, ELIMINATION_CARS, isSupportedRaceMode, OVERTAKE_CARS, RACELINE_CARS, type RaceMode,
} from "./raceManager";

/**
 * Shuffle Competition cups (`DATA/ASCII/COMP.DAT`, `:NAME COMPETITIONn`).
 *
 * The data fixes each cup's car (`CAR_TYPE`), its five rivals (`:CAR`), its rounds (`TRACK`, `NUMBER_OF_LAPS`,
 * `GAMEPLAY_TYPE`) and its difficulty. It has no points table, so scoring, standings tie-breaks and what retiring
 * does are this engine's own choices (docs/game-modes.md, "Cups"), not byte-checked fr3.exe behaviour.
 */

/** Points per finishing place, 1st to 6th. COMP.DAT has no points table; this scale is the engine's choice. */
export const CUP_POINTS: readonly number[] = [10, 8, 6, 4, 2, 1];

/** Entrant id of the player in a cup field (the AI entrants use their CARDATA car id). */
export const CUP_PLAYER_ID = "player";

export interface CupRound {
  readonly trackId: string;
  readonly laps: number;
  /** COMP.DAT `GAMEPLAY_TYPE`, upper case (it may be a mode the engine does not play yet). */
  readonly gameplayId: string;
}

export interface CupDefinition {
  /** COMP.DAT `:NAME`, e.g. `COMPETITION2`. */
  readonly id: string;
  /** 1-based competition number from the name (`COMPETITION2` -> 2), used for `TXT_COMPETITION_*_n` strings. */
  readonly number: number;
  /** `:TYPE`, the title string key (`TXT_COMPETITION_TITLE_2`). */
  readonly titleKey: string;
  /** `:ICON_FILENAME` (`CMP_OFF`): `GRAPHICS\GAME\CMPICON\<icon>.PSD`. */
  readonly icon?: string;
  /** `:CUP_FILENAME` (`CMP_OFF`): `GRAPHICS\GAME\CUPS\<cup>.PSD`. */
  readonly cup?: string;
  readonly difficulty: DifficultyLevel;
  /** `:CAR_TYPE`: the car the player drives. */
  readonly playerCarId: string;
  /** The five `:CAR` entries: the AI field. */
  readonly opponentCarIds: readonly string[];
  readonly rounds: readonly CupRound[];
}

export interface CupEntrant {
  /** {@link CUP_PLAYER_ID} for the player, otherwise the AI car's id. */
  readonly id: string;
  readonly carId: string;
  readonly isPlayer: boolean;
}

/** One racer's line in a round's finishing order, as RCRES lists it (index 0 = 1st). */
export interface CupFinisher {
  readonly carId: string;
  readonly isPlayer?: boolean;
}

export interface CupRoundResult {
  /** Entrant ids in finishing order; entrants missing from the race are left out. */
  readonly order: readonly string[];
  /** Each placed entrant's finishing place (its row in RCRES, 1-based). */
  readonly places: ReadonlyMap<string, number>;
  /** Points each entrant scored this round (0 for entrants missing from `order`). */
  readonly points: ReadonlyMap<string, number>;
}

export interface CupStanding {
  readonly entrant: CupEntrant;
  readonly points: number;
  /** 1-based place in the standings. */
  readonly position: number;
}

export function competitionNumber(id: string): number {
  const match = /(\d+)$/.exec(id);
  return match ? Number(match[1]) : 0;
}

export function cupDefinitionFromCompetition(competition: Competition): CupDefinition {
  return {
    id: competition.id,
    number: competitionNumber(competition.id),
    titleKey: competition.TYPE ?? competition.id,
    icon: competition.ICON_FILENAME,
    cup: competition.CUP_FILENAME,
    difficulty: competition.DIFFICULTY_LEVEL ?? "MEDIUM",
    playerCarId: competition.CAR_TYPE,
    opponentCarIds: [...competition.cars],
    rounds: competition.rounds.map(round => ({
      trackId: round.trackId, laps: round.laps, gameplayId: round.gameplayId.toUpperCase(),
    })),
  };
}

/** The cup's definitions in COMP.DAT order (COMPETITION1..14). */
export function cupDefinitions(competitions: ReadonlyMap<string, Competition>): CupDefinition[] {
  return [...competitions.values()].map(cupDefinitionFromCompetition);
}

/**
 * Rounds whose mode the engine does not play yet (DUEL, ...; anything outside `SUPPORTED_RACE_MODES`). A cup with any
 * of them stays locked rather than racing that round as another mode. The Rust port's cups (`fr3_play::cup`) lock the
 * same rounds (`rust-oracle-cup` checks they agree).
 */
export function unsupportedCupModes(cup: Pick<CupDefinition, "rounds">): string[] {
  const missing: string[] = [];
  for (const round of cup.rounds) {
    if (!isSupportedRaceMode(round.gameplayId) && !missing.includes(round.gameplayId)) missing.push(round.gameplayId);
  }
  return missing;
}

/** The grid a mode always races (RULES.DAT MIN_CARS = MAX_CARS); RACING and RACING_BOOST race any field. */
const FIXED_GRID: Readonly<Record<string, number>> = {
  ELIMINATION: ELIMINATION_CARS, RACELINE: RACELINE_CARS, OVERTAKE: OVERTAKE_CARS, DRAFTING: DRAFTING_CARS,
};

/**
 * A cup can be started when it has rounds, every round is a mode the engine plays, every fixed-grid round's grid is
 * the cup's car and rivals (a cup round races its listed field, and the race refuses any other size), and (when the
 * caller says which exist) its car, rivals and tracks are installed.
 */
export function isCupPlayable(
  cup: CupDefinition,
  installed: { readonly hasCar?: (carId: string) => boolean; readonly hasTrack?: (trackId: string) => boolean } = {},
): boolean {
  if (!cup.rounds.length || unsupportedCupModes(cup).length) return false;
  const grid = 1 + cup.opponentCarIds.length;
  if (cup.rounds.some(round => (FIXED_GRID[round.gameplayId] ?? grid) !== grid)) return false;
  const hasCar = installed.hasCar ?? (() => true);
  const hasTrack = installed.hasTrack ?? (() => true);
  return hasCar(cup.playerCarId) && cup.opponentCarIds.every(hasCar) && cup.rounds.every(r => hasTrack(r.trackId));
}

export function pointsForPlace(place: number): number {
  return CUP_POINTS[place - 1] ?? 0;
}

/**
 * A cup in progress: the field, the rounds raced so far and the standings. Pure state (no menus, no race, no
 * storage): the menu saves it after each round through `cupProgress.ts` and rebuilds it with {@link restore}.
 */
export class CupSession {
  readonly entrants: readonly CupEntrant[];
  private readonly results: CupRoundResult[] = [];

  constructor(readonly definition: CupDefinition) {
    if (!definition.rounds.length) throw new RangeError(`${definition.id} has no rounds`);
    const unsupported = unsupportedCupModes(definition);
    if (unsupported.length) throw new RangeError(`${definition.id} needs unsupported modes: ${unsupported.join(", ")}`);
    this.entrants = [
      { id: CUP_PLAYER_ID, carId: definition.playerCarId, isPlayer: true },
      ...definition.opponentCarIds.map(carId => ({ id: carId, carId, isPlayer: false })),
    ];
  }

  /** Index of the next round to race (equals the number of rounds raced). */
  get roundIndex(): number {
    return this.results.length;
  }

  get roundCount(): number {
    return this.definition.rounds.length;
  }

  /** The next round to race, or undefined once the cup is finished. */
  get currentRound(): (CupRound & { readonly mode: RaceMode }) | undefined {
    const round = this.definition.rounds[this.results.length];
    return round && isSupportedRaceMode(round.gameplayId) ? { ...round, mode: round.gameplayId } : undefined;
  }

  get finished(): boolean {
    return this.results.length >= this.definition.rounds.length;
  }

  get rounds(): readonly CupRoundResult[] {
    return this.results;
  }

  /**
   * Record the current round's finishing order (RCRES order, 1st first; Elimination knock-outs already sit in
   * their locked places). The player row is the one flagged `isPlayer`, or else the first row with the player's
   * car; every other row claims the first unplaced AI entrant with its car. A row that matches no entrant still
   * holds its place (nobody moves up into it), and entrants with no row score nothing for the round.
   */
  recordRound(finishers: readonly CupFinisher[]): CupRoundResult {
    if (this.finished) throw new RangeError(`${this.definition.id} is already finished`);
    const flagged = finishers.findIndex(row => row.isPlayer === true);
    const playerRow = flagged >= 0 ? flagged
      : finishers.findIndex(row => row.carId.toLowerCase() === this.definition.playerCarId.toLowerCase());
    const order: string[] = [];
    const places = new Map<string, number>();
    finishers.forEach((row, index) => {
      const entrant = index === playerRow
        ? this.entrants[0]!
        : this.entrants.find(e => !e.isPlayer && !places.has(e.id) && e.carId.toLowerCase() === row.carId.toLowerCase());
      if (!entrant) return;
      order.push(entrant.id);
      places.set(entrant.id, index + 1);
    });
    return this.pushRound(order, places);
  }

  /**
   * Rebuild a session from saved rounds (see `cupProgress.ts`): each round is the entrant ids in finishing order,
   * `null` for a row that matched no entrant (it still holds its place). The rounds go through the same scoring as
   * {@link recordRound}, so the standings, points and tie-breaks equal those of a session that raced them live.
   * Throws a RangeError for an id outside the field, an entrant placed twice, more places than the field has, or
   * more rounds than the cup has.
   */
  static restore(definition: CupDefinition, rounds: readonly (readonly (string | null)[])[]): CupSession {
    const session = new CupSession(definition);
    if (rounds.length > session.roundCount) throw new RangeError(`${definition.id} has only ${session.roundCount} rounds`);
    for (const saved of rounds) {
      if (saved.length > session.entrants.length) throw new RangeError(`${definition.id}: place ${saved.length} is out of range`);
      const order: string[] = [];
      const places = new Map<string, number>();
      saved.forEach((id, index) => {
        if (id === null) return;
        if (!session.entrants.some(entrant => entrant.id === id)) throw new RangeError(`${definition.id}: ${id} is not in the field`);
        if (places.has(id)) throw new RangeError(`${definition.id}: ${id} is placed twice`);
        order.push(id);
        places.set(id, index + 1);
      });
      session.pushRound(order, places);
    }
    return session;
  }

  private pushRound(order: readonly string[], places: ReadonlyMap<string, number>): CupRoundResult {
    const points = new Map<string, number>();
    for (const entrant of this.entrants) {
      const place = places.get(entrant.id);
      points.set(entrant.id, place === undefined ? 0 : pointsForPlace(place));
    }
    const result: CupRoundResult = { order, places, points };
    this.results.push(result);
    return result;
  }

  /** The entrant's place (1-based) in round `round`, or undefined if not raced or absent. */
  placeIn(round: number, entrantId = CUP_PLAYER_ID): number | undefined {
    return this.results[round]?.places.get(entrantId);
  }

  pointsOf(entrantId = CUP_PLAYER_ID): number {
    let total = 0;
    for (const result of this.results) total += result.points.get(entrantId) ?? 0;
    return total;
  }

  /**
   * Standings, best first: most points; then count-back (more 1st places, then more 2nd places, ...); then the
   * better place in the latest round raced, then the round before, and so on; then the field order (the player,
   * then COMP.DAT's `:CAR` order). The last step only decides entrants that never finished a round.
   */
  standings(): CupStanding[] {
    const places = (id: string) => this.results.map(result => result.places.get(id) ?? Infinity);
    const rows = this.entrants.map((entrant, slot) => ({
      entrant, slot, points: this.pointsOf(entrant.id), places: places(entrant.id),
    }));
    const placeCount = Math.max(
      CUP_POINTS.length, ...this.results.flatMap(result => [...result.places.values()]),
    );
    rows.sort((a, b) => {
      if (a.points !== b.points) return b.points - a.points;
      for (let place = 1; place <= placeCount; place++) {
        const count = (row: typeof a) => row.places.filter(p => p === place).length;
        const diff = count(b) - count(a);
        if (diff) return diff;
      }
      for (let round = this.results.length - 1; round >= 0; round--) {
        const diff = a.places[round]! - b.places[round]!;
        if (diff && Number.isFinite(diff)) return diff;
        if (a.places[round] !== b.places[round]) return Number.isFinite(a.places[round]!) ? -1 : 1;
      }
      return a.slot - b.slot;
    });
    return rows.map((row, index) => ({ entrant: row.entrant, points: row.points, position: index + 1 }));
  }

  /** The player's place in the standings (1-based). */
  playerPosition(): number {
    return this.standings().findIndex(row => row.entrant.isPlayer) + 1;
  }
}
