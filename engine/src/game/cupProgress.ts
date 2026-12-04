import { CupSession, type CupDefinition } from "./cupSession";

/**
 * The Shuffle Competition cup in progress, kept in the browser between visits. This build has no driver profiles
 * or save slots (`FILE.UI`), so one versioned `localStorage` key holds the one cup in progress. What is saved and
 * when it is cleared are this engine's choices (docs/game-modes.md, "Cups"), not how fr3.exe saves.
 *
 * The value is `{ "version": 1, "cupId": "COMPETITION2", "rounds": [["C", "player", null, ...], ...] }`: per raced
 * round, the entrant ids in finishing order as {@link CupSession.recordRound} placed them (`null` for a row that
 * matched no entrant). Standings are never stored; {@link CupSession.restore} rebuilds them with the live code.
 */

export const CUP_PROGRESS_KEY = "fr3.cupProgress.v1";
export const CUP_PROGRESS_VERSION = 1;

export type CupProgressStorage = Pick<Storage, "getItem" | "setItem"> & Partial<Pick<Storage, "removeItem">>;

export interface SavedCupProgress {
  readonly cupId: string;
  /** Each raced round's finishing order: entrant ids, `null` for a place no entrant holds. */
  readonly rounds: readonly (readonly (string | null)[])[];
}

/** A cup's saved state as the menu offers it: the cup and its rebuilt session. */
export interface RestoredCup extends SavedCupProgress {
  readonly session: CupSession;
}

/** The session's raced rounds in the saved shape: place n is index n - 1. */
export function cupProgressOf(session: CupSession): SavedCupProgress {
  return {
    cupId: session.definition.id,
    rounds: session.rounds.map(result => {
      const order: (string | null)[] = Array.from({ length: Math.max(0, ...result.places.values()) }, () => null);
      for (const [id, place] of result.places) order[place - 1] = id;
      return order;
    }),
  };
}

/**
 * Parse and check a saved value against the installed cups. Anything wrong (malformed JSON, an unknown version, a
 * cup that is missing or unplayable, no rounds or nothing left to race, an id outside the cup's field, an entrant
 * placed twice, a place beyond the field) gives undefined. Never throws.
 */
export function parseCupProgress(
  text: string | null,
  cups: readonly { readonly definition: CupDefinition; readonly playable: boolean }[],
): RestoredCup | undefined {
  if (!text) return undefined;
  try {
    const value: unknown = JSON.parse(text);
    if (!value || typeof value !== "object") return undefined;
    const { version, cupId, rounds } = value as Record<string, unknown>;
    if (version !== CUP_PROGRESS_VERSION || typeof cupId !== "string" || !Array.isArray(rounds)) return undefined;
    const cup = cups.find(c => c.definition.id === cupId);
    if (!cup?.playable) return undefined;
    // A save is only written between rounds: at least one raced, at least one left.
    if (rounds.length < 1 || rounds.length >= cup.definition.rounds.length) return undefined;
    const saved: (string | null)[][] = [];
    for (const round of rounds) {
      if (!Array.isArray(round) || !round.every(id => id === null || typeof id === "string")) return undefined;
      saved.push([...round] as (string | null)[]);
    }
    const session = CupSession.restore(cup.definition, saved);
    return { cupId, rounds: saved, session };
  } catch {
    return undefined;
  }
}

/**
 * The single saved cup, read through guarded storage. A missing key gives undefined; an invalid value is removed
 * as well. Storage that is missing or throws leaves the menu as it is without saves.
 */
export function loadCupProgress(
  storage: CupProgressStorage | undefined,
  cups: readonly { readonly definition: CupDefinition; readonly playable: boolean }[],
  key = CUP_PROGRESS_KEY,
): RestoredCup | undefined {
  let text: string | null;
  try {
    text = storage?.getItem(key) ?? null;
  } catch {
    return undefined;
  }
  const restored = parseCupProgress(text, cups);
  if (!restored && text) clearCupProgress(storage, key);
  return restored;
}

/** Write the session's rounds. Returns false (and removes any older save) when storage refuses. */
export function saveCupProgress(storage: CupProgressStorage | undefined, session: CupSession, key = CUP_PROGRESS_KEY): boolean {
  if (!storage) return false;
  try {
    storage.setItem(key, JSON.stringify({ version: CUP_PROGRESS_VERSION, ...cupProgressOf(session) }));
    return true;
  } catch {
    // Quota exceeded or storage blocked: an older save would be stale, so drop it if possible.
    clearCupProgress(storage, key);
    return false;
  }
}

export function clearCupProgress(storage: CupProgressStorage | undefined, key = CUP_PROGRESS_KEY): void {
  try {
    if (storage?.removeItem) storage.removeItem(key);
    else storage?.setItem(key, "");
  } catch {
    // Nothing more to do: an unreadable save is ignored on the next load.
  }
}
