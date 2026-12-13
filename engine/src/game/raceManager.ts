import type {
  DifficultyLevel, DraftingTables, GameSettings, OvertakeTables, RaceDefinition, RaceRule, RacingLine, TrackGroupValues,
} from "../formats/databases";
import { clamp, lerp, quatFromAxisAngle, type Quat, type Vec3 } from "../math/mat4";
import {
  newLineSample, sampleRacingLine, sampleRacingLineInto, trackProgressDelta, validateCircuit, wrapTrackProgress,
  type CarControlOutput, type CarTelemetryView, type TrackProgressSample,
} from "./aiDriver";
import { hypot2 } from "../math/hypot";

export type RaceMode = "RACING" | "RACING_BOOST" | "ELIMINATION" | "RACELINE" | "OVERTAKE" | "DRAFTING";
/** The RULES.DAT modes this engine plays; the others (DUEL and the locked modes) are not implemented yet. */
export const SUPPORTED_RACE_MODES: readonly RaceMode[] = [
  "RACING", "RACING_BOOST", "ELIMINATION", "RACELINE", "OVERTAKE", "DRAFTING",
];

export function isSupportedRaceMode(mode: string | undefined): mode is RaceMode {
  return SUPPORTED_RACE_MODES.includes(mode as RaceMode);
}

/**
 * The modes a cup round may race. DRAFTING plays from CMODE but not in cups yet: the Rust port (`fr3_play::cup`) has no
 * DRAFTING, so `COMPETITION10`, the only cup with DRAFTING rounds, stays locked in both builds until the Rust slice of
 * issue #257 ports the mode and adds it here and to the Rust cup rules together (`rust-oracle-cup` checks they agree).
 */
export const CUP_RACE_MODES: readonly RaceMode[] = SUPPORTED_RACE_MODES.filter(mode => mode !== "DRAFTING");

export function isCupRaceMode(mode: string | undefined): mode is RaceMode {
  return CUP_RACE_MODES.includes(mode as RaceMode);
}

/**
 * ELIMINATION (`TXT_GAME_MODE_ELIMINATION_RACE_HELP`): 5 opponents over 3 laps, the last two cars knocked out on
 * each of the first two laps, the last lap one against one. RULES.DAT fixes the grid at 6 (MIN_CARS = MAX_CARS = 6).
 * The cut timing, tie order and removal of knocked-out cars are reimplementation choices (docs/game-modes.md).
 */
export const ELIMINATION_CARS = 6;
export const ELIMINATION_LAPS = 3;
export const ELIMINATED_PER_LAP = 2;

/**
 * RACELINE (`TXT_GAME_MODE_RACING_LINE_DES`: "USE YOUR BOOST TO KEEP UP WITH THE PACK. CHARGE YOUR BOOST BY DRIVING ON
 * THE TRACKS RACING LINE"). RULES.DAT fixes the grid at 6 (MIN_CARS = MAX_CARS = 6); the laps are free (MAX_LAPS 99).
 * The tolerance, the charge rate and the minimum speed are reimplementation choices (docs/game-modes.md).
 */
export const RACELINE_CARS = 6;
/** Lateral distance (m) from the racing line within which a car counts as on it. */
export const RACELINE_TOLERANCE = 2.5;
/** Seconds on the line, moving forward, that fill an empty boost bar. */
export const RACELINE_CHARGE_SECONDS = 8;
/** Speed (m/s, ~11 mph) below which time on the line charges nothing. */
export const RACELINE_MIN_SPEED = 5;

/**
 * The AI's engine power multiplier for a mode: GAMEDATA.DAT `:AI_RACELINE_POWER_BOOST` ("AI's power boost on RaceLine
 * mode") as `1 + boost` in RACELINE, `:AI_OVERTAKE_POWER_MODIFIER` read as a multiplier itself in OVERTAKE (1.0 on
 * every difficulty, so unchanged power), `:AI_DRAFTING_POWER_MODIFIER` as `1 + modifier` in DRAFTING (-0.05, so 0.95;
 * a race's `DRMOD.DAT` row can override it, see {@link draftingRules}), and 1 everywhere else.
 */
export function aiPowerMultiplier(
  mode: RaceMode,
  difficulty: Pick<GameSettings["difficulty"][DifficultyLevel], "AI_RACELINE_POWER_BOOST" | "AI_OVERTAKE_POWER_MODIFIER">
    & Partial<Pick<GameSettings["difficulty"][DifficultyLevel], "AI_DRAFTING_POWER_MODIFIER">>,
): number {
  if (mode === "DRAFTING") return draftingPower(difficulty.AI_DRAFTING_POWER_MODIFIER);
  if (mode === "OVERTAKE") {
    const modifier = difficulty.AI_OVERTAKE_POWER_MODIFIER;
    return Number.isFinite(modifier) ? Math.max(0, modifier) : 1;
  }
  if (mode !== "RACELINE") return 1;
  const boost = difficulty.AI_RACELINE_POWER_BOOST;
  return Number.isFinite(boost) ? Math.max(0, 1 + boost) : 1;
}

/**
 * OVERTAKE (`TXT_GAMEMODE_OVERTAKE_DES`: "OVERTAKE AS MANY VEHICLES AS YOU CAN BEFORE THE TIME COUNTS DOWN"). RULES.DAT
 * fixes the field at 6 (MIN_CARS = MAX_CARS = 6). The race ends on time or on the target, never on laps. The pass rule,
 * the recycling distance and the spacing limits are reimplementation choices (docs/game-modes.md).
 */
export const OVERTAKE_CARS = 6;
/** The lap count an OVERTAKE race is built with; laps never end the race. */
export const OVERTAKE_LAPS = 1;
/** A passed rival this far (m) behind the player is moved ahead of the field. */
export const OVERTAKE_RECYCLE_BEHIND = 40;
/** Spacing (m, nose to nose along the line) is never below this, so cars never start overlapping. */
export const OVERTAKE_MIN_SPACING = 8;
/** The start grid's spread from the player to the last rival is at most this share of a lap. */
export const OVERTAKE_MAX_GRID_SPREAD = 0.4;
/** A recycled rival is never placed more than this share of a lap ahead of the player; it waits until there is room. */
export const OVERTAKE_MAX_AHEAD = 0.45;
/**
 * Seconds of closing speed added to the in-race spacing when a recycled rival starts slower than the car it lands
 * ahead of (its own top speed is lower), so that car does not run into it the moment it appears.
 */
export const OVERTAKE_RECYCLE_HEADWAY = 2;
/** `TIME_CAR_GROUP_TYPE`s the tuning tables lack, and the group the engine reads for them. */
export const OVERTAKE_GROUP_FALLBACK: Readonly<Record<string, string>> = { HIGH_PERFORMANCE: "PERFORMANCE" };

/** One OVERTAKE race's numbers, from the tuning tables for its track, the player's car group and the difficulty. */
export interface OvertakeRules {
  /** `OT_TIME`: seconds on the clock. */
  readonly timeLimit: number;
  /** `OTLIMIT`: overtakes needed to win. */
  readonly required: number;
  /** `OTSPC1`: metres between the cars on the start grid. */
  readonly startSpacing: number;
  /** `OTSPC2`: metres a recycled rival is placed ahead of the frontmost car. */
  readonly raceSpacing: number;
  /** `OTMOD`: how hard the rivals block the player (`AiDriverOptions.overtakeBlock`, `overtakeBlockLane`). */
  readonly aiMod: number;
}

/** The tuning-table group for a car's `TIME_CAR_GROUP_TYPE` (`HIGH_PERFORMANCE` reads `PERFORMANCE`). */
export function overtakeCarGroup(timeCarGroup: string | undefined): string {
  const group = (timeCarGroup ?? "").trim().toUpperCase();
  return OVERTAKE_GROUP_FALLBACK[group] ?? group;
}

const difficultySlot: Readonly<Record<DifficultyLevel, 0 | 1 | 2>> = { EASY: 0, MEDIUM: 1, HARD: 2 };

/** OVERTAKE's numbers for `trackId`, the player car's `TIME_CAR_GROUP_TYPE` and the difficulty. Throws if a table lacks them. */
export function overtakeRules(
  tables: OvertakeTables, trackId: string, timeCarGroup: string | undefined, difficulty: DifficultyLevel,
): OvertakeRules {
  const group = overtakeCarGroup(timeCarGroup);
  const value = (name: keyof OvertakeTables, table: ReadonlyMap<string, TrackGroupValues>) => {
    const row = table.get(trackId.toLowerCase())?.carGroups.get(group);
    const v = row?.[difficultySlot[difficulty]];
    if (v === undefined || !Number.isFinite(v)) {
      throw new RangeError(`No OVERTAKE ${name} value for track ${trackId}, car group ${group || "(none)"}, ${difficulty}`);
    }
    return v;
  };
  return {
    timeLimit: Math.max(1, value("time", tables.time)),
    required: Math.max(1, Math.round(value("limit", tables.limit))),
    startSpacing: value("startSpacing", tables.startSpacing),
    raceSpacing: value("raceSpacing", tables.raceSpacing),
    aiMod: value("aiMod", tables.aiMod),
  };
}

/**
 * DRAFTING (`TXT_GAME_MODE_DRAFTING_RACE_DES`: "CATCH AND ELIMINATE YOUR OPPONENTS BEFORE YOUR TIME RUNS OUT. ELIMINATE
 * YOUR OPPONENTS BY DRIVING IN THEIR SLIPSTREAM."). RULES.DAT fixes the field at 6 (MIN_CARS = MAX_CARS = 6). The race
 * ends when every rival is caught or the clock runs out, never on laps. The slipstream window, the bar's drain and
 * refill, and the per-catch clock are reimplementation choices (docs/game-modes.md).
 */
export const DRAFTING_CARS = 6;
/** The lap count a DRAFTING race is built with; laps never end the race. */
export const DRAFTING_LAPS = 1;
/** `DRTIME.DAT`'s note: "any value other than 0.0f will override the default of 90 seconds". */
export const DRAFTING_DEFAULT_TIME = 90;
/** `DRMOD.DAT`'s note: "any value other than -0.1f will override the defaults set in gamedata.dat". */
export const DRAFTING_AI_MOD_DEFAULT = -0.1;
/**
 * The slipstream window: a rival is followed while its nose is this far (m, along the racing line) ahead of the
 * player's. Closer than the minimum, the cars are bumper to bumper (about a car length), not following.
 */
export const DRAFTING_MIN_GAP = 5;
export const DRAFTING_MAX_GAP = 20;
/** ...and the two cars' lateral offsets differ by at most this (m): the player is behind it, not beside it. */
export const DRAFTING_LATERAL = 1.5;
/** Speed (m/s, ~11 mph) below which following drains nothing: a crawl behind a stopped car is no slipstream. */
export const DRAFTING_MIN_SPEED = 5;
/** Seconds of following that empty a full bar. */
export const DRAFTING_DRAIN_SECONDS = 3;
/** Share of the bar that a new contact between the player and a rival gives back to that rival. */
export const DRAFTING_CONTACT_REFILL = 0.25;
/** Impulse (N s) above which a car-to-car hit counts as contact (the race sweep's contact threshold). */
export const DRAFTING_CONTACT_IMPULSE = 50;
/**
 * Seconds a contact lasts after its last hit above {@link DRAFTING_CONTACT_IMPULSE}. Collisions only report an impulse
 * while the cars close on each other, so two cars pressed together can read 0 on some frames; without this hold each
 * such gap would count the next frame as a new hit (another refill) and let the bar drain between them.
 */
export const DRAFTING_CONTACT_HOLD = 0.3;

/** One DRAFTING race's numbers, from the tuning tables for its track, the player's car group and the difficulty. */
export interface DraftingRules {
  /** `DRTIME` (0 reads the 90 s default): seconds on the clock at GO, and the time each catch adds. */
  readonly timeLimit: number;
  /** The rivals' engine power multiplier: `1 + DRMOD` where it overrides, else `1 + AI_DRAFTING_POWER_MODIFIER`. */
  readonly aiPower: number;
}

function draftingPower(modifier: number | undefined): number {
  return modifier !== undefined && Number.isFinite(modifier) ? Math.max(0, 1 + modifier) : 1;
}

/**
 * DRAFTING's numbers for `trackId`, the player car's `TIME_CAR_GROUP_TYPE` (looked up as OVERTAKE does,
 * {@link overtakeCarGroup}) and the difficulty. A 0 `DRTIME` value, or no row, reads the 90 s default; a `DRMOD` value of
 * -0.1, or no row, reads GAMEDATA's `AI_DRAFTING_POWER_MODIFIER` for the difficulty.
 */
export function draftingRules(
  tables: DraftingTables, trackId: string, timeCarGroup: string | undefined, difficulty: DifficultyLevel,
  game: Pick<GameSettings["difficulty"][DifficultyLevel], "AI_DRAFTING_POWER_MODIFIER">,
): DraftingRules {
  const group = overtakeCarGroup(timeCarGroup);
  const value = (table: ReadonlyMap<string, TrackGroupValues>) =>
    table.get(trackId.toLowerCase())?.carGroups.get(group)?.[difficultySlot[difficulty]];
  const time = value(tables.time);
  const mod = value(tables.aiMod);
  const overridesMod = mod !== undefined && Number.isFinite(mod) && Math.abs(mod - DRAFTING_AI_MOD_DEFAULT) > 1e-6;
  return {
    timeLimit: time !== undefined && Number.isFinite(time) && time > 0 ? time : DRAFTING_DEFAULT_TIME,
    aiPower: draftingPower(overridesMod ? mod : game.AI_DRAFTING_POWER_MODIFIER),
  };
}

/** DRAFTING: one rival's bar, as the HUD shows the followed one. */
export interface DraftingTarget {
  readonly id: string;
  /** The rival's bar, 1 (full) down to 0 (caught). */
  readonly power: number;
  /** Whether the player is in its slipstream now (the bar drains). */
  readonly following: boolean;
}

/** DRAFTING: a rival the player caught, and the race time it happened. */
export interface DraftingCatch {
  readonly id: string;
  readonly time: number;
}

/** DRAFTING: the clock, the catches and, once the race ended, its result. */
export interface DraftingStatus {
  readonly timeLimit: number;
  /** Seconds left on the clock. */
  readonly timeLeft: number;
  readonly caught: number;
  readonly rivals: number;
  /** "WON" once every rival is caught, "LOST" when the clock ran out first, null while racing. */
  readonly result: "WON" | "LOST" | null;
  /** The rival being followed, else the last one followed while it is still in the race; null before any. */
  readonly target: DraftingTarget | null;
  readonly catches: readonly DraftingCatch[];
}

/** OVERTAKE: the clock, the count against the target and, once the race ended, its result. */
export interface OvertakeStatus {
  readonly timeLimit: number;
  /** Seconds left on the clock (the limit before GO). */
  readonly timeLeft: number;
  readonly overtakes: number;
  readonly required: number;
  /** "WON" once the target is reached, "LOST" when the clock ran out first, null while racing. */
  readonly result: "WON" | "LOST" | null;
  /** How many passed rivals have been moved ahead so far. */
  readonly recycles: number;
}

/**
 * OVERTAKE: a passed rival moved ahead of the field. The caller places the car's body here (`placeRolling`) right after
 * the {@link RaceManager.update} that produced it; the manager already counts it at its new progress.
 */
export interface OvertakeRecycle {
  readonly id: string;
  readonly u: number;
  readonly progress: number;
  readonly position: Vec3;
  readonly forward: Vec3;
  readonly yaw: number;
  /** The speed (m/s) of the car it was placed ahead of. */
  readonly speed: number;
}

/**
 * Signed lateral offset (m, along the line's lateral axis) from the racing line the AI drives to a car: the corridor
 * centre plus the line's authored offset at `track.u`, clamped to the road the way `sampleRacingLine` clamps it.
 */
export function racingLineOffset(line: RacingLine, track: TrackProgressSample): number {
  const sample = sampleRacingLine(line, track.u, 0, true);
  return track.lateralOffset - clamp(sample.offset, -sample.halfWidth, sample.halfWidth);
}

/** Lateral distance (m) from a car to the racing line ({@link racingLineOffset} without its sign). */
export function racingLineDistance(line: RacingLine, track: TrackProgressSample): number {
  return Math.abs(racingLineOffset(line, track));
}

/** RACELINE racing-line marker: distance (m) ahead of the car it starts and ends, its width (m) and lift (m). */
export const RACELINE_RIBBON_START = 3;
export const RACELINE_RIBBON_END = 63;
export const RACELINE_RIBBON_WIDTH = 0.45;
const ribbonLift = 0.06;
/** Ribbon colours (linear RGBA): green on the line, red off it, as `TXT_GAME_MODE_RACING_LINE_HELP` describes [I]. */
export const RACELINE_RIBBON_ON: readonly [number, number, number, number] = [0.2, 0.95, 0.3, 0.6];
export const RACELINE_RIBBON_OFF: readonly [number, number, number, number] = [0.95, 0.18, 0.12, 0.6];

/**
 * World-space triangle strip of the racing line ahead of track progress `u`: `pairs` cross-sections from
 * {@link RACELINE_RIBBON_START} to {@link RACELINE_RIBBON_END} metres ahead, each a left and a right vertex
 * {@link RACELINE_RIBBON_WIDTH} apart across the line, lifted just above the ground `ground` reports (or the line's own
 * height). Written into `out` when it holds exactly `pairs` cross-sections.
 */
export function racingLineRibbon(
  line: RacingLine, u: number, ground?: GroundSampleFn, pairs = 48, out?: Float32Array,
): Float32Array {
  const count = Math.max(2, Math.trunc(pairs));
  const vertices = out?.length === count * 6 ? out : new Float32Array(count * 6);
  const half = RACELINE_RIBBON_WIDTH / 2;
  for (let i = 0; i < count; i++) {
    const distance = RACELINE_RIBBON_START + (RACELINE_RIBBON_END - RACELINE_RIBBON_START) * i / (count - 1);
    const { position, lateral } = sampleRacingLine(line, u + distance / line.length, 0, true);
    const length = hypot2(lateral[0], lateral[2]) || 1;
    const x = lateral[0] / length * half;
    const z = lateral[2] / length * half;
    const y = (sampleGroundHeight(ground, position[0], position[2]) ?? position[1]) + ribbonLift;
    vertices.set([position[0] - x, y, position[2] - z, position[0] + x, y, position[2] + z], i * 6);
  }
  return vertices;
}

/** RACELINE: the player's boost energy and the current lap's share driven on the line. */
export interface RacelineStatus {
  /** Boost energy, 0..1; a full bar (1) buys one burn. */
  readonly energy: number;
  /** Whether the car was within {@link RACELINE_TOLERANCE} of the line at the last update. */
  readonly onLine: boolean;
  /** Share (0..1) of the current lap's forward distance driven on the line; 0 before any distance. */
  readonly lapShare: number;
  /** The share of the last completed lap, once one is complete. */
  readonly lastLapShare: number | null;
}
export type RacePhase = "INTRO" | "COUNTDOWN" | "RACING" | "FINISHED";
export type GroundSampleFn = (x: number, z: number) => number | { readonly height: number } | null | undefined;

export function sampleGroundHeight(ground: GroundSampleFn | undefined, x: number, z: number): number | undefined {
  const sample = ground?.(x, z);
  const height = typeof sample === "number" ? sample : sample?.height;
  return Number.isFinite(height) ? height : undefined;
}

/**
 * A car's pose at track progress `u`: `lateralOffset` metres off the corridor centre, or on the racing line the AI drives
 * (the centre plus the authored offset, kept on the road) when it is omitted. Its height comes from `ground` when it
 * reports one, and it faces along the line.
 */
function linePlacement(
  line: RacingLine, u: number, ground: GroundSampleFn | undefined, lateralOffset?: number,
): { position: Vec3; forward: Vec3; yaw: number; lateralOffset: number } {
  const sample = sampleRacingLine(line, u, lateralOffset ?? 0, lateralOffset === undefined);
  const { position, forward } = sample;
  position[1] = sampleGroundHeight(ground, position[0], position[2]) ?? position[1];
  const length = hypot2(forward[0], forward[2]);
  const heading: Vec3 = length > 0 ? [forward[0] / length, 0, forward[2] / length] : [0, 0, 1];
  return {
    position, forward: heading, yaw: Math.atan2(heading[0], heading[2]),
    lateralOffset: lateralOffset ?? clamp(sample.offset, -sample.halfWidth, sample.halfWidth),
  };
}

export interface RaceSelection {
  readonly trackId: string;
  readonly mode: RaceMode;
  readonly laps: number;
  readonly difficulty: DifficultyLevel;
  readonly entrants: readonly RaceEntrant[];
}

export interface RaceEntrant {
  readonly id: string;
  readonly carId: string;
  readonly isPlayer?: boolean;
  /** OVERTAKE: the fastest (m/s) this car is placed rolling when recycled; CARDATA `CAR_APPROXIMATE_TOP_SPEED`. */
  readonly topSpeed?: number;
}

/** Rotate through caller-supplied presets in order, or resolve an explicit selection. */
export class QuickRaceSelector {
  private index = 0;

  constructor(private readonly presets: readonly RaceDefinition[]) {}

  next(overrides: Partial<Pick<RaceSelection, "mode" | "laps" | "difficulty">> & { readonly carId?: string } = {}): RaceSelection {
    const preset = this.presets[this.index];
    if (!preset) throw new RangeError("No quick-race presets configured");
    const mode = overrides.mode ?? preset.gameplayId;
    if (!isSupportedRaceMode(mode)) throw new RangeError(`Unsupported race mode: ${mode}`);
    const selection = {
      trackId: preset.trackId, mode, laps: overrides.laps ?? preset.laps ?? 3,
      difficulty: overrides.difficulty ?? "MEDIUM",
      entrants: preset.participants.map((participant, index) => {
        const isPlayer = participant.control === "PLAYER_ACTIVE";
        return {
          id: participant.playerIndex ?? `grid-${index + 1}`,
          carId: (isPlayer && overrides.carId) || participant.carId, isPlayer,
        };
      }),
    } satisfies RaceSelection;
    this.index = (this.index + 1) % this.presets.length;
    return selection;
  }

  custom(selection: RaceSelection): RaceSelection {
    return { ...selection, entrants: selection.entrants.map(entrant => ({ ...entrant })) };
  }
}

export interface RaceManagerOptions {
  readonly line: RacingLine;
  readonly entrants: readonly RaceEntrant[];
  readonly laps: number;
  readonly mode: RaceMode;
  readonly rule?: Pick<RaceRule, "MIN_CARS" | "MAX_CARS" | "MAX_LAPS">;
  readonly ground?: GroundSampleFn;
  readonly startU?: number;
  /** Checkpoints as fractions of the lap measured forward from the finish line. */
  readonly checkpoints?: readonly number[];
  readonly introSeconds?: number;
  readonly countdownStepSeconds?: number;
  readonly boostChargesPerLap?: number;
  readonly boostDuration?: number;
  readonly onBoostReplenished?: (id: string, charges: number) => void;
  /** OVERTAKE: the race's numbers (required in that mode). */
  readonly overtake?: OvertakeRules;
  /** DRAFTING: the race's numbers (required in that mode). */
  readonly drafting?: DraftingRules;
}

export interface GridPosition {
  readonly id: string;
  readonly position: Vec3;
  readonly forward: Vec3;
  readonly rotation: Quat;
  readonly track: TrackProgressSample;
  readonly progress: number;
}

export interface RaceObservation {
  readonly id: string;
  readonly car: CarTelemetryView;
  readonly track: TrackProgressSample;
}

export interface RaceStanding extends RaceEntrant {
  readonly place: number;
  readonly progress: number;
  readonly lap: number;
  readonly completedLaps: number;
  readonly lapTime: number;
  readonly bestLapTime: number | null;
  readonly totalRaceTime: number;
  readonly finishTime: number | null;
  readonly wrongWay: boolean;
  readonly boostCharges: number;
  readonly boostActive: boolean;
  /** ELIMINATION: the lap whose cut knocked this car out (absent while it is still racing). */
  readonly eliminatedOnLap?: number;
}

/** One car knocked out by an ELIMINATION cut, with the final place the cut locked for it. */
export interface RaceElimination {
  readonly id: string;
  readonly lap: number;
  readonly place: number;
  readonly isPlayer: boolean;
}

interface EntrantState {
  readonly entrant: RaceEntrant;
  readonly slot: number;
  u: number;
  progress: number;
  checkpointsPassed: number;
  completedLaps: number;
  lapStart: number | null;
  bestLapTime: number | null;
  finishTime: number | null;
  wrongWay: boolean;
  negativeTime: number;
  boostCharges: number;
  boostUntil: number;
  eliminatedOnLap: number | null;
  eliminatedPlace: number | null;
  /** RACELINE (player only): boost energy, and the current lap's forward distance overall and on the line. */
  energy: number;
  onLine: boolean;
  lapDistance: number;
  lapLineDistance: number;
  lastLapShare: number | null;
  /** OVERTAKE: the last observed speed (m/s), and (rivals) whether passing them has counted since their last recycle. */
  speed: number;
  passCounted: boolean;
  /** DRAFTING: the last observed lateral offset (m), and (rivals) the bar, contact with the player, and when caught. */
  lateral: number;
  power: number;
  touching: boolean;
  /** DRAFTING: race time of this car's last contact with the player (−Infinity before any). */
  lastContact: number;
  caughtAt: number | null;
}

const goSeconds = 0.8;
const takeoverSeconds = 0.6;

export class RaceManager {
  readonly grid: readonly GridPosition[];
  private readonly states = new Map<string, EntrantState>();
  private readonly checkpoints: readonly number[];
  private readonly introSeconds: number;
  private readonly countdownStep: number;
  private readonly boostChargesPerLap: number;
  private readonly boostDuration: number;
  private preRaceTime = 0;
  private raceTime = 0;
  private postRaceTime = 0;
  private currentPhase: RacePhase = "INTRO";
  private frozenStandings?: readonly RaceStanding[];
  /** ELIMINATION: per lap, the cars in the order they completed it (same-frame crossings by progress, then grid slot). */
  private readonly lapCrossings: EntrantState[][] = [];
  private readonly cutLaps = new Set<number>();
  private readonly knockedOut: RaceElimination[] = [];
  /** OVERTAKE: the clamped rules, the count, the result and the recycles not yet taken by the caller. */
  private readonly overtakeConfig?: OvertakeRules;
  private overtakes = 0;
  private overtakeResult: "WON" | "LOST" | null = null;
  private recycleCount = 0;
  private pendingRecycles: OvertakeRecycle[] = [];
  /** DRAFTING: the rules, the clock, the catches, the result, the followed rival and this frame's contacts. */
  private readonly draftingConfig?: DraftingRules;
  private draftClock = 0;
  private readonly draftCatches: DraftingCatch[] = [];
  private draftingResult: "WON" | "LOST" | null = null;
  private draftTarget: EntrantState | null = null;
  private draftFollowing = false;
  private readonly draftContacts = new Set<string>();
  /** `snapshotStandings()` since the last change to any car's state or the clock; see `standings`. */
  private standingsCache: readonly RaceStanding[] | undefined;
  /** Reused by `update`: this step's moving cars, and the line sample `updateWrongWay` reads. */
  private readonly steps: { state: EntrantState; observation: RaceObservation; delta: number }[] = [];
  private readonly lineSample = newLineSample();

  constructor(private readonly options: RaceManagerOptions) {
    validateCircuit(options.line);
    const { entrants, laps, rule } = options;
    if (!Number.isInteger(laps) || laps < 1 || laps > (rule?.MAX_LAPS ?? Infinity)) {
      throw new RangeError("Invalid lap count");
    }
    if (entrants.length < (rule?.MIN_CARS ?? 1) || entrants.length > (rule?.MAX_CARS ?? Infinity)
      || entrants.filter(entrant => entrant.isPlayer).length !== 1
      || new Set(entrants.map(entrant => entrant.id)).size !== entrants.length) {
      throw new RangeError("A race needs unique entrants, exactly one player, and a field within the rule limits");
    }
    if (options.mode === "ELIMINATION" && (entrants.length !== ELIMINATION_CARS || laps !== ELIMINATION_LAPS)) {
      throw new RangeError(`An elimination race runs ${ELIMINATION_CARS} cars over ${ELIMINATION_LAPS} laps`);
    }
    if (options.mode === "RACELINE" && entrants.length !== RACELINE_CARS) {
      throw new RangeError(`A raceline race runs ${RACELINE_CARS} cars`);
    }
    if (options.mode === "OVERTAKE") {
      if (entrants.length !== OVERTAKE_CARS) throw new RangeError(`An overtake race runs ${OVERTAKE_CARS} cars`);
      const rules = options.overtake;
      if (!rules || !(rules.timeLimit > 0) || !(rules.required >= 1)
        || !Number.isFinite(rules.startSpacing) || !Number.isFinite(rules.raceSpacing)) {
        throw new RangeError("An overtake race needs its time limit, required overtakes and spacings");
      }
      const maxStart = OVERTAKE_MAX_GRID_SPREAD * options.line.length / (entrants.length - 1);
      this.overtakeConfig = {
        ...rules,
        required: Math.max(1, Math.round(rules.required)),
        startSpacing: clamp(rules.startSpacing, Math.min(OVERTAKE_MIN_SPACING, maxStart), maxStart),
        raceSpacing: Math.max(OVERTAKE_MIN_SPACING, rules.raceSpacing),
      };
    }
    if (options.mode === "DRAFTING") {
      if (entrants.length !== DRAFTING_CARS) throw new RangeError(`A drafting race runs ${DRAFTING_CARS} cars`);
      const rules = options.drafting;
      if (!rules || !(rules.timeLimit > 0) || !Number.isFinite(rules.timeLimit)) {
        throw new RangeError("A drafting race needs its time limit");
      }
      this.draftingConfig = rules;
      this.draftClock = rules.timeLimit;
    }
    this.checkpoints = [...new Set(options.checkpoints ?? [0.3, 0.65])].sort((a, b) => a - b);
    if (this.checkpoints.some(checkpoint => !(checkpoint > 0 && checkpoint < 1))) {
      throw new RangeError("Lap checkpoints must be between zero and one");
    }
    this.introSeconds = Math.max(0, options.introSeconds ?? 2);
    this.countdownStep = options.countdownStepSeconds ?? 1;
    if (!Number.isFinite(this.introSeconds) || !Number.isFinite(this.countdownStep) || this.countdownStep <= 0) {
      throw new RangeError("Invalid intro or countdown duration");
    }
    this.boostChargesPerLap = options.mode === "RACING_BOOST" ? Math.max(0, Math.floor(options.boostChargesPerLap ?? 1)) : 0;
    this.boostDuration = Math.max(0, options.boostDuration ?? 4);
    const start = options.startU ?? 0;
    const gridSpacing = Math.min(9, options.line.length / (2 * entrants.length + 2));
    const overtake = this.overtakeConfig;
    let rivalIndex = 0;
    // Grid progress occupies less than half a lap, even on compact tracks.
    this.grid = entrants.map((entrant, slot) => {
      // DRAFTING: the usual staggered grid with the player in its last place, so every rival starts ahead to be caught.
      const gridSlot = !this.draftingConfig ? slot : entrant.isPlayer ? entrants.length - 1 : rivalIndex++;
      // OVERTAKE: the player at the back, the rivals ahead of them in single file on the racing line, startSpacing apart.
      const progress = overtake
        ? -(gridSpacing - (entrant.isPlayer ? 0 : ++rivalIndex * overtake.startSpacing)) / options.line.length
        : -(gridSpacing * (gridSlot + 1)) / options.line.length;
      const u = wrapTrackProgress(start + progress);
      let place: ReturnType<typeof linePlacement>;
      if (overtake) {
        place = linePlacement(options.line, u, options.ground);
      } else {
        const line = sampleRacingLine(options.line, u, 0, false);
        const lateralOffset = (gridSlot % 2 === 0 ? -1 : 1) * Math.min(1.8, Math.max(0, line.halfWidth - 1));
        place = linePlacement(options.line, u, options.ground, lateralOffset);
      }
      this.states.set(entrant.id, {
        // An OVERTAKE rival can start past the lap's first checkpoints; count those it starts beyond, as a recycle does.
        entrant: { ...entrant }, slot, u, progress, completedLaps: 0, lapStart: null,
        checkpointsPassed: this.checkpoints.filter(checkpoint => checkpoint <= progress).length,
        bestLapTime: null, finishTime: null, wrongWay: false, negativeTime: 0, boostCharges: this.boostChargesPerLap,
        boostUntil: 0, eliminatedOnLap: null, eliminatedPlace: null,
        energy: 0, onLine: false, lapDistance: 0, lapLineDistance: 0, lastLapShare: null, speed: 0, passCounted: false,
        lateral: place.lateralOffset, power: 1, touching: false, lastContact: -Infinity, caughtAt: null,
      });
      return {
        id: entrant.id, position: place.position, forward: place.forward, progress, track: { u, lateralOffset: place.lateralOffset },
        rotation: quatFromAxisAngle([0, 1, 0], place.yaw),
      };
    });
    if (this.introSeconds === 0) this.currentPhase = "COUNTDOWN";
  }

  get phase(): RacePhase { return this.currentPhase; }
  get laps(): number { return this.options.laps; }
  get canMove(): boolean { return this.phase === "RACING" || this.phase === "FINISHED"; }
  get elapsedRaceTime(): number { return this.raceTime; }

  get phaseElapsed(): number {
    switch (this.phase) {
      case "INTRO": return this.preRaceTime;
      case "COUNTDOWN": return this.preRaceTime - this.introSeconds;
      case "RACING": return this.raceTime;
      case "FINISHED": return this.postRaceTime;
    }
  }

  get countdownLabel(): "3" | "2" | "1" | "GO!" | null {
    if (this.phase === "COUNTDOWN") {
      return (["3", "2", "1"] as const)[Math.min(2, Math.floor(this.phaseElapsed / this.countdownStep))]!;
    }
    return this.phase === "RACING" && this.raceTime < goSeconds ? "GO!" : null;
  }

  /**
   * The current standings. The same array is handed out until the race next changes (`update`, a started boost), so
   * reading it several times a frame sorts and copies the rows once.
   */
  get standings(): readonly RaceStanding[] {
    return this.frozenStandings ?? (this.standingsCache ??= this.snapshotStandings());
  }

  get finalStandings(): readonly RaceStanding[] | undefined { return this.frozenStandings; }

  /** ELIMINATION: every car knocked out so far, in the order the cuts removed them. */
  get eliminations(): readonly RaceElimination[] { return this.knockedOut; }

  /** Cars still racing: every entrant that no ELIMINATION cut knocked out and no DRAFTING catch removed. */
  get racingCount(): number { return this.states.size - this.knockedOut.length - this.draftCatches.length; }

  /** OVERTAKE: the rules this race runs, spacings clamped as raced (undefined in other modes). */
  get overtakeRules(): OvertakeRules | undefined { return this.overtakeConfig; }

  /** OVERTAKE: the clock, the count and the result (undefined in other modes). */
  get overtake(): OvertakeStatus | undefined {
    const rules = this.overtakeConfig;
    if (!rules) return undefined;
    return {
      timeLimit: rules.timeLimit, timeLeft: Math.max(0, rules.timeLimit - this.raceTime), overtakes: this.overtakes,
      required: rules.required, result: this.overtakeResult, recycles: this.recycleCount,
    };
  }

  /** DRAFTING: the rules this race runs (undefined in other modes). */
  get draftingRules(): DraftingRules | undefined { return this.draftingConfig; }

  /** DRAFTING: the clock, the catches, the followed rival's bar and the result (undefined in other modes). */
  get drafting(): DraftingStatus | undefined {
    const rules = this.draftingConfig;
    if (!rules) return undefined;
    const target = this.draftTarget;
    return {
      timeLimit: rules.timeLimit, timeLeft: Math.max(0, this.draftClock), caught: this.draftCatches.length,
      rivals: this.states.size - 1, result: this.draftingResult,
      target: target && target.caughtAt === null
        ? { id: target.entrant.id, power: target.power, following: this.draftFollowing } : null,
      catches: this.draftCatches,
    };
  }

  /**
   * DRAFTING: report a car-to-car hit from this frame's collisions, before the {@link update} that follows them. A hit
   * between the player and a rival above {@link DRAFTING_CONTACT_IMPULSE} is contact: a new contact refills some of the
   * rival's bar, and the bar never drains while they touch. Ignored in other modes.
   */
  reportContact(a: string, b: string, impulse: number): void {
    if (!this.draftingConfig || !(impulse > DRAFTING_CONTACT_IMPULSE)) return;
    const first = this.states.get(a);
    const second = this.states.get(b);
    if (!first || !second) return;
    if (first.entrant.isPlayer) this.draftContacts.add(b);
    else if (second.entrant.isPlayer) this.draftContacts.add(a);
  }

  /**
   * OVERTAKE: the rivals the last updates moved ahead, oldest first, each handed out once. The caller must place each
   * car's body there before the next update, or the manager and the car disagree about where it is.
   */
  takeRecycles(): OvertakeRecycle[] {
    const recycles = this.pendingRecycles;
    this.pendingRecycles = [];
    return recycles;
  }

  /** Whether `id` has left the race: knocked out by an ELIMINATION cut, or caught in DRAFTING. */
  isEliminated(id: string): boolean {
    const state = this.states.get(id);
    return state?.eliminatedOnLap != null || state?.caughtAt != null;
  }

  /**
   * Start a burn for `id`: RACING_BOOST spends one of the lap's charges; RACELINE spends a full energy bar (the
   * player only). Refused before GO, after the car finished, while a burn is running, or with nothing to spend.
   */
  tryBoost(id: string): boolean {
    if (!this.canStartBoost(id)) return false;
    this.standingsCache = undefined;
    const state = this.states.get(id)!;
    if (this.options.mode === "RACELINE") state.energy = 0;
    else state.boostCharges--;
    state.boostUntil = this.raceTime + this.boostDuration;
    return true;
  }

  /** Whether {@link tryBoost} would start a burn for `id` now. */
  canStartBoost(id: string): boolean {
    const state = this.states.get(id);
    if (this.phase !== "RACING" || !state || state.finishTime !== null || state.boostUntil > this.raceTime
      || this.boostDuration === 0) return false;
    return this.options.mode === "RACELINE" ? state.entrant.isPlayer === true && state.energy >= 1 : state.boostCharges > 0;
  }

  /** RACELINE: the player's energy and line share (undefined in other modes and for AI cars, which never charge). */
  raceline(id: string): RacelineStatus | undefined {
    const state = this.states.get(id);
    if (this.options.mode !== "RACELINE" || !state?.entrant.isPlayer) return undefined;
    return {
      energy: state.energy,
      onLine: state.onLine,
      lapShare: state.lapDistance > 0 ? clamp(state.lapLineDistance / state.lapDistance, 0, 1) : 0,
      lastLapShare: state.lastLapShare,
    };
  }

  /** Resolve the player's controls after finishing, easing into the AI's controls. */
  finishControl(player: CarControlOutput, ai: CarControlOutput): CarControlOutput {
    if (this.phase !== "FINISHED") return player;
    const t = clamp(this.postRaceTime / takeoverSeconds, 0, 1);
    if (t === 1) return ai;
    const pedal = lerp(player.throttle - player.brake, ai.throttle - ai.brake, t);
    return {
      throttle: Math.max(0, pedal), brake: Math.max(0, -pedal),
      steer: lerp(player.steer, ai.steer, t), powerMultiplier: lerp(player.powerMultiplier, ai.powerMultiplier, t),
      boost: false, handbrake: t < 0.5 ? player.handbrake : ai.handbrake,
      driveDirection: t < 0.5 ? player.driveDirection : ai.driveDirection,
    };
  }

  update(dt: number, observations: readonly RaceObservation[]): void {
    this.standingsCache = undefined;
    let elapsed = Number.isFinite(dt) ? Math.max(0, dt) : 0;
    if (this.phase === "FINISHED") {
      this.postRaceTime += elapsed;
      return;
    }
    if (!this.canMove) {
      const startTime = this.introSeconds + this.countdownStep * 3;
      const advance = Math.min(startTime - this.preRaceTime, elapsed);
      this.preRaceTime += advance;
      elapsed -= advance;
      if (this.preRaceTime < startTime) {
        this.currentPhase = this.preRaceTime < this.introSeconds ? "INTRO" : "COUNTDOWN";
        return;
      }
      this.currentPhase = "RACING";
    }
    if (elapsed === 0) return;

    // Pooled step records; the first `stepCount` are this update's, in the states' order.
    const steps = this.steps;
    let stepCount = 0;
    let fraction = 1;
    for (const state of this.states.values()) {
      // The last observation with this id (as a Map built from them kept).
      let observation: RaceObservation | undefined;
      for (let i = observations.length - 1; i >= 0; i--) {
        if (observations[i]!.id === state.entrant.id) {
          observation = observations[i];
          break;
        }
      }
      if (!observation || state.finishTime !== null || state.eliminatedOnLap !== null || state.caughtAt !== null
        || !Number.isFinite(observation.track.u)) continue;
      const delta = trackProgressDelta(state.u, observation.track.u);
      const step = steps[stepCount++] ??= { state, observation, delta };
      step.state = state;
      step.observation = observation;
      step.delta = delta;
      const remaining = this.options.laps - state.progress;
      if (!this.overtakeConfig && !this.draftingConfig && state.entrant.isPlayer && state.lapStart !== null
        && remaining > 0 && delta >= remaining) {
        fraction = remaining / delta;
      }
    }
    // OVERTAKE: the clock stops at the time limit, part way through this step if need be.
    if (this.overtakeConfig && this.raceTime + elapsed > this.overtakeConfig.timeLimit) {
      fraction = clamp((this.overtakeConfig.timeLimit - this.raceTime) / elapsed, 0, 1);
    }
    // DRAFTING: likewise at 0 on its clock.
    if (this.draftingConfig && elapsed > this.draftClock) fraction = clamp(this.draftClock / elapsed, 0, 1);
    const before = this.overtakeConfig ? new Map(Array.from(this.states.values(), state => [state, state.progress])) : undefined;
    const startTime = this.raceTime;
    const racingElapsed = elapsed * fraction;
    this.raceTime += racingElapsed;
    const replenished: EntrantState[] = [];
    const crossed: EntrantState[] = [];
    for (let s = 0; s < stepCount; s++) {
      const { state, observation, delta } = steps[s]!;
      const advance = delta * fraction;
      const previous = state.progress;
      state.u = wrapTrackProgress(state.u + advance);
      state.progress += advance;
      state.speed = Number.isFinite(observation.car.speed) ? observation.car.speed : 0;
      if (Number.isFinite(observation.track.lateralOffset)) state.lateral = observation.track.lateralOffset;
      this.updateWrongWay(state, observation.car, advance, racingElapsed);
      const racelineStep = this.options.mode === "RACELINE" && state.entrant.isPlayer
        ? this.chargeRaceline(state, observation, advance, racingElapsed) : undefined;
      if (advance <= 0) continue;
      const crossingTime = (distance: number) => startTime + racingElapsed * clamp((distance - previous) / advance, 0, 1);
      if (state.lapStart === null) {
        if (state.progress < 0) continue;
        state.lapStart = crossingTime(0);
      }
      const lap = state.completedLaps;
      // Advance ordered gates once per credited lap. Reversing preserves the
      // gate cursor, and the next credited finish line stays one full lap ahead.
      while (state.checkpointsPassed < this.checkpoints.length) {
        const checkpoint = lap + this.checkpoints[state.checkpointsPassed]!;
        if (previous > checkpoint || state.progress < checkpoint) break;
        state.checkpointsPassed++;
      }
      if (state.checkpointsPassed !== this.checkpoints.length || state.progress < lap + 1 - 1e-12) continue;

      const finish = crossingTime(lap + 1);
      if (racelineStep) this.closeRacelineLap(state, previous, lap + 1, racelineStep);
      const lapTime = finish - state.lapStart;
      state.bestLapTime = Math.min(state.bestLapTime ?? Infinity, lapTime);
      state.completedLaps++;
      state.checkpointsPassed = 0;
      state.lapStart = finish;
      crossed.push(state);
      // OVERTAKE and DRAFTING race on time and their target: completing laps never finishes a car.
      if (state.completedLaps >= this.options.laps && !this.overtakeConfig && !this.draftingConfig) {
        state.finishTime = finish;
        state.progress = this.options.laps;
        state.wrongWay = false;
        state.boostUntil = 0;
      } else {
        // A single frame may carry the car beyond the first gate of its new lap.
        while (state.checkpointsPassed < this.checkpoints.length
          && state.progress >= state.completedLaps + this.checkpoints[state.checkpointsPassed]!) {
          state.checkpointsPassed++;
        }
        if (this.boostChargesPerLap > 0) {
          state.boostCharges = this.boostChargesPerLap;
          replenished.push(state);
        }
      }
    }
    let playerFinished = false;
    for (let s = 0; s < stepCount && !playerFinished; s++) {
      const state = steps[s]!.state;
      playerFinished = state.entrant.isPlayer === true && state.finishTime !== null;
    }
    if (this.options.mode === "ELIMINATION") this.applyEliminationCuts(crossed, playerFinished);
    if (before) playerFinished = this.updateOvertake(before, steps.slice(0, stepCount));
    if (this.draftingConfig) playerFinished = this.updateDrafting(steps.slice(0, stepCount), racingElapsed);
    for (let s = 0; s < stepCount; s++) {
      // Drop the references, so a removed car's observation is not kept alive.
      (steps[s] as { observation: RaceObservation | undefined }).observation = undefined;
    }
    if (playerFinished || Array.from(this.states.values()).some(state => state.entrant.isPlayer && state.eliminatedOnLap !== null)) {
      this.currentPhase = "FINISHED";
      this.postRaceTime = elapsed - racingElapsed;
      this.frozenStandings = Object.freeze(this.snapshotStandings().map(standing => Object.freeze(standing)));
    }
    for (const state of replenished) this.options.onBoostReplenished?.(state.entrant.id, this.boostChargesPerLap);
  }

  /**
   * Record this frame's lap crossings, then run every cut that is due, in lap order: on each lap but the last, once
   * all the cars still racing except the last {@link ELIMINATED_PER_LAP} have completed it, those last cars are out
   * and their places (the bottom of the field) are locked. When `force` is set (the player finished the final lap
   * before pending cuts fell), remaining cuts resolve immediately in crossing order followed by progress.
   */
  private applyEliminationCuts(crossed: readonly EntrantState[], force = false): void {
    const byProgress = (a: EntrantState, b: EntrantState) => b.progress - a.progress || a.slot - b.slot;
    for (const state of [...crossed].sort(byProgress)) {
      (this.lapCrossings[state.completedLaps - 1] ??= []).push(state);
    }
    for (let lap = 1; lap < this.options.laps; lap++) {
      if (this.cutLaps.has(lap)) continue;
      const racing = Array.from(this.states.values()).filter(state => state.eliminatedOnLap === null);
      const keep = racing.length - ELIMINATED_PER_LAP;
      if (keep < 1) return;
      const done = (this.lapCrossings[lap - 1] ?? []).filter(state => state.eliminatedOnLap === null);
      if (!force && done.length < keep) return;
      this.cutLaps.add(lap);
      // Cars that completed the lap rank ahead of those still on it, in crossing order, then progress and grid slot.
      const ordered = [
        ...done,
        ...racing.filter(state => !done.includes(state)).sort(byProgress),
      ];
      const out = ordered.slice(keep);
      out.forEach((state, index) => {
        state.eliminatedOnLap = lap;
        state.eliminatedPlace = keep + index + 1;
        state.wrongWay = false;
        state.boostUntil = 0;
        this.knockedOut.push({
          id: state.entrant.id, lap, place: state.eliminatedPlace, isPlayer: state.entrant.isPlayer === true,
        });
      });
    }
  }

  /**
   * OVERTAKE: count this step's passes, settle the result, then move rivals that fell far enough behind ahead of the
   * field. Returns whether the race is over: the target reached (a win) or the clock at zero (a loss).
   */
  private updateOvertake(before: ReadonlyMap<EntrantState, number>, steps: readonly { readonly state: EntrantState }[]): boolean {
    const rules = this.overtakeConfig!;
    const states = Array.from(this.states.values());
    const player = states.find(state => state.entrant.isPlayer)!;
    const playerBefore = before.get(player) ?? player.progress;
    // Both racing forward: the player moved forward along the line this step, and neither car faces the wrong way.
    const playerForward = steps.some(step => step.state === player) && player.progress > playerBefore && !player.wrongWay;
    for (const rival of states) {
      if (rival === player || rival.passCounted || rival.wrongWay || !playerForward) continue;
      // A pass: the player goes from level with or behind the rival to ahead of it within this step.
      if (playerBefore <= (before.get(rival) ?? rival.progress) && player.progress > rival.progress) {
        rival.passCounted = true;
        this.overtakes++;
      }
    }
    if (this.overtakes >= rules.required) {
      this.overtakeResult = "WON";
      return true;
    }
    if (this.raceTime >= rules.timeLimit - 1e-9) {
      this.overtakeResult = "LOST";
      return true;
    }
    this.recycleRivals(player, states);
    return false;
  }

  /**
   * DRAFTING: run the clock, settle contact (a new one refills {@link DRAFTING_CONTACT_REFILL} of that rival's bar),
   * find the rival the player follows (the nearest ahead inside the slipstream window, not touching) and drain its bar
   * over {@link DRAFTING_DRAIN_SECONDS}. An empty bar catches the rival: it leaves the race, and the clock gains the
   * time limit again. Returns whether the race is over: every rival caught (a win) or the clock at zero (a loss).
   */
  private updateDrafting(steps: readonly { readonly state: EntrantState; readonly delta: number }[], dt: number): boolean {
    const rules = this.draftingConfig!;
    const { line } = this.options;
    this.draftClock = Math.max(0, this.draftClock - dt);
    const states = Array.from(this.states.values());
    const player = states.find(state => state.entrant.isPlayer)!;
    const rivals = states.filter(state => state !== player && state.caughtAt === null);
    for (const rival of rivals) {
      if (this.draftContacts.has(rival.entrant.id)) {
        // A new hit (not one inside a contact still held) refills the bar.
        if (!rival.touching) rival.power = Math.min(1, rival.power + DRAFTING_CONTACT_REFILL);
        rival.lastContact = this.raceTime;
      }
      rival.touching = this.raceTime - rival.lastContact < DRAFTING_CONTACT_HOLD - 1e-9;
    }
    this.draftContacts.clear();
    // The player follows only while driving forward along the line at speed, facing the right way.
    const playerStep = steps.find(step => step.state === player);
    const moving = playerStep !== undefined && playerStep.delta > 0 && !player.wrongWay && player.speed >= DRAFTING_MIN_SPEED;
    let followed: EntrantState | null = null;
    let nearest = Infinity;
    for (const rival of moving ? rivals : []) {
      if (rival.touching || rival.wrongWay) continue;
      const gap = trackProgressDelta(player.u, rival.u) * line.length;
      if (gap < DRAFTING_MIN_GAP || gap > DRAFTING_MAX_GAP || Math.abs(rival.lateral - player.lateral) > DRAFTING_LATERAL) {
        continue;
      }
      if (gap < nearest) {
        nearest = gap;
        followed = rival;
      }
    }
    this.draftFollowing = followed !== null;
    if (followed) {
      this.draftTarget = followed;
      followed.power = Math.max(0, followed.power - dt / DRAFTING_DRAIN_SECONDS);
      if (followed.power <= 1e-9) {
        followed.power = 0;
        // The caught car takes the lowest place still open, below every car still in the race.
        followed.eliminatedPlace = rivals.length + 1;
        followed.caughtAt = this.raceTime;
        followed.wrongWay = false;
        followed.boostUntil = 0;
        this.draftCatches.push({ id: followed.entrant.id, time: this.raceTime });
        // Every catch but the last extends the clock; on the last, the clock keeps the time left for RCRES.
        if (this.draftCatches.length < states.length - 1) this.draftClock += rules.timeLimit;
        this.draftFollowing = false;
      }
    }
    if (this.draftCatches.length === states.length - 1) {
      this.draftingResult = "WON";
      return true;
    }
    if (this.draftClock <= 1e-9) {
      this.draftClock = 0;
      this.draftingResult = "LOST";
      return true;
    }
    return false;
  }

  /**
   * OVERTAKE: every rival at least {@link OVERTAKE_RECYCLE_BEHIND} metres behind the player, furthest back first, moves
   * `raceSpacing` metres ahead of the frontmost car (rival or player), on the racing line, at that car's speed, and can
   * be counted again. A rival that would land more than {@link OVERTAKE_MAX_AHEAD} of a lap ahead of the player waits.
   */
  private recycleRivals(player: EntrantState, states: readonly EntrantState[]): void {
    const rules = this.overtakeConfig!;
    const { line } = this.options;
    const behind = OVERTAKE_RECYCLE_BEHIND / line.length;
    const due = states.filter(state => state !== player && player.progress - state.progress >= behind)
      .sort((a, b) => a.progress - b.progress || a.slot - b.slot);
    for (const rival of due) {
      const front = states.filter(state => state !== rival).reduce((a, b) => (b.progress > a.progress ? b : a));
      // A car slower than the one it lands ahead of starts at its own top speed, with room for the gap to close.
      const speed = Math.min(front.speed, rival.entrant.topSpeed ?? Infinity);
      const spacing = rules.raceSpacing + Math.max(0, front.speed - speed) * OVERTAKE_RECYCLE_HEADWAY;
      const progress = front.progress + spacing / line.length;
      if (progress - player.progress > OVERTAKE_MAX_AHEAD) continue;
      rival.u = wrapTrackProgress(rival.u + (progress - rival.progress));
      rival.progress = progress;
      rival.completedLaps = Math.max(0, Math.floor(progress));
      rival.checkpointsPassed = progress < 0 ? 0
        : this.checkpoints.filter(checkpoint => rival.completedLaps + checkpoint <= progress).length;
      if (rival.lapStart === null && progress >= 0) rival.lapStart = this.raceTime;
      rival.wrongWay = false;
      rival.negativeTime = 0;
      rival.passCounted = false;
      rival.speed = speed;
      this.recycleCount++;
      const place = linePlacement(line, rival.u, this.options.ground);
      this.pendingRecycles.push({
        id: rival.entrant.id, u: rival.u, progress, position: place.position, forward: place.forward, yaw: place.yaw,
        speed,
      });
    }
  }

  /**
   * RACELINE: whether the player is on the line after this step, energy for the time spent on it moving forward (none
   * while a burn runs), and the step's forward distance (past the start line) added to the current lap's totals.
   */
  private chargeRaceline(
    state: EntrantState, observation: RaceObservation, advance: number, dt: number,
  ): { readonly onLine: boolean; readonly distance: number } {
    const onLine = Number.isFinite(observation.track.lateralOffset)
      && racingLineDistance(this.options.line, observation.track) <= RACELINE_TOLERANCE;
    state.onLine = onLine;
    const forward = advance > 0 && !state.wrongWay && observation.car.speed >= RACELINE_MIN_SPEED;
    if (onLine && forward && state.boostUntil <= this.raceTime) {
      state.energy = Math.min(1, state.energy + dt / RACELINE_CHARGE_SECONDS);
    }
    const distance = advance > 0 ? Math.max(0, state.progress - Math.max(0, state.progress - advance)) : 0;
    state.lapDistance += distance;
    if (onLine) state.lapLineDistance += distance;
    return { onLine, distance };
  }

  /** RACELINE: split a step that crossed the finish line at `boundary` between the lap it closed and the next one. */
  private closeRacelineLap(
    state: EntrantState, previous: number, boundary: number, step: { readonly onLine: boolean; readonly distance: number },
  ): void {
    const after = clamp(state.progress - Math.max(previous, boundary), 0, step.distance);
    const closedDistance = state.lapDistance - after;
    const closedLine = state.lapLineDistance - (step.onLine ? after : 0);
    state.lastLapShare = closedDistance > 0 ? clamp(closedLine / closedDistance, 0, 1) : 0;
    state.lapDistance = after;
    state.lapLineDistance = step.onLine ? after : 0;
  }

  private updateWrongWay(state: EntrantState, car: CarTelemetryView, delta: number, dt: number): void {
    sampleRacingLineInto(this.options.line, state.u, 0, false, this.lineSample);
    const forward = this.lineSample.forward;
    const length = hypot2(forward[0], forward[2]) * hypot2(car.forward[0], car.forward[2]);
    const dot = length > 0 ? (forward[0] * car.forward[0] + forward[2] * car.forward[2]) / length : 0;
    const moving = car.speed > 1;
    state.negativeTime = moving && delta < -1e-5 ? state.negativeTime + dt : 0;
    state.wrongWay = moving && (dot < -0.35 || state.negativeTime >= 0.45);
  }

  private snapshotStandings(): RaceStanding[] {
    const states = Array.from(this.states.values());
    // Knocked-out cars hold the places their cut locked, below every car still racing.
    const out = states.filter(state => state.eliminatedPlace !== null)
      .sort((a, b) => a.eliminatedPlace! - b.eliminatedPlace!);
    return states.filter(state => state.eliminatedPlace === null)
      .sort((a, b) => (a.finishTime ?? Infinity) - (b.finishTime ?? Infinity)
        || b.progress - a.progress || a.slot - b.slot)
      .concat(out)
      .map((state, index) => ({
        ...state.entrant,
        place: index + 1,
        progress: state.progress,
        completedLaps: state.completedLaps,
        lap: Math.min(this.options.laps, state.completedLaps + 1),
        lapTime: state.lapStart === null ? 0 : (state.finishTime ?? this.raceTime) - state.lapStart,
        bestLapTime: state.bestLapTime,
        totalRaceTime: state.finishTime ?? this.raceTime,
        finishTime: state.finishTime,
        wrongWay: state.wrongWay,
        boostCharges: state.boostCharges,
        boostActive: state.boostUntil > this.raceTime,
        ...(state.eliminatedOnLap === null ? {} : { eliminatedOnLap: state.eliminatedOnLap }),
      }));
  }
}
