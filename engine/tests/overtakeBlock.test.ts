// OVERTAKE blocking (issue #253): rivals move into the player's lane as it closes from behind, with OTMOD.DAT's strength.

import assert from "node:assert/strict";
import test from "node:test";
import type { RacingLine } from "../src/formats/databases";
import {
  AiDriver, overtakeBlockClosingMargin, overtakeBlockFadeLength, overtakeBlockLane, overtakeBlockRange,
  overtakeBlockReleaseGap, overtakeBlockReleaseRamp, type AiDriverOptions, type AiObstacle, type GameDataDifficulty,
} from "../src/game/aiDriver";

function circuit(radius = 200): RacingLine {
  return {
    version: 1, creationDate: "synthetic", timestamp: 0, sceneName: "Practice", tolerance: 0,
    reverse: false, length: 2 * Math.PI * radius, edgeModifier: 0, flyingLapStartInterpolant: 0, metadata: {},
    points: Array.from({ length: 160 }, (_, i) => {
      const a = i * 2 * Math.PI / 160;
      return {
        position: [radius * (1 - Math.cos(a)), 0, radius * Math.sin(a)],
        forward: [Math.sin(a), 0, Math.cos(a)], lateral: [Math.cos(a), 0, -Math.sin(a)],
        width: 16, offset: 0, curvatureRadius: radius,
      };
    }),
  };
}

const difficulty: GameDataDifficulty = {
  DIFFICULTY_LINE_VARIATION: 0.5, DIFFICULTY_OVERTAKE_CLEARANCE: 0.75,
  CATCHUP_ADDITIONAL_START_POWER: 0, CATCHUP_SUBTRACTIVE_START_POWER: 0,
  CATCHUP_ADDITIONAL_POWER: 0.2, CATCHUP_SUBTRACTIVE_POWER: -0.25,
  CATCHUP_RANGE_AHEAD: 40, CATCHUP_RANGE_BEHIND: 80, CATCHUP_START_FADEOUT: 50, CATCHUP_STOP_FADEOUT: 100,
  CATCHUP_PACK_SPREAD: 8, CATCHUP_PACK_SHIFT: 0, CATCHUP_PACK_RATE_OF_CHANGE_PER_LAP: 0,
  CAR_BASE_DIFFICULTY_LEVEL: 0.6, CAR_DIFFICULTY_LEVEL_SPREAD: 0.2,
  AI_OVERTAKE_POWER_MODIFIER: 0, AI_DRAFTING_POWER_MODIFIER: 0, AI_RACELINE_POWER_BOOST: 0,
};

// Both cars' half lengths (2.2 each), and a clearance of both half widths (1 each) plus 0.75.
const length = 4.4;
const clearance = 2.75;
/** `overtakeBlockLane` with the player `gap` metres behind the rival's tail, closing at 2 m/s. */
const lane = (strength: number, gap: number, playerLateral: number, preferred = 0, laneLimit = 6, playerSpeed = 32) =>
  overtakeBlockLane(strength, preferred, laneLimit, gap + length, length, playerLateral, playerSpeed, 30, clearance);
const fullGap = overtakeBlockReleaseGap + overtakeBlockReleaseRamp + 5;

test("OTMOD 0 (or NaN) leaves the lane exactly as it was", () => {
  assert.equal(lane(0, fullGap, 3, 0.25), 0.25);
  assert.equal(lane(-0, fullGap, 3, 0.25), 0.25);
  assert.equal(lane(NaN, fullGap, 3, 0.25), 0.25);
});

test("a positive OTMOD moves the rival toward the player's lane, more for larger values", () => {
  assert.equal(lane(1, fullGap, 3), 3);
  assert.equal(lane(0.5, fullGap, 3), 1.5);
  assert.ok(Math.abs(lane(0.1, fullGap, -3) + 0.3) < 1e-12);
  // Above 1 the blend is capped at the player's lane, but reaches it sooner on the ramps.
  assert.equal(lane(1.4, fullGap, 3), 3);
  const ramp = overtakeBlockReleaseGap + overtakeBlockReleaseRamp / 2;
  assert.ok(lane(0.5, ramp, 3) < lane(1, ramp, 3));
  assert.ok(lane(1, ramp, 3) < lane(1.4, ramp, 3));
  assert.ok(lane(1.4, ramp, 3) <= 3);
});

test("a negative OTMOD moves the rival out of the player's way, never toward it", () => {
  // The player just right of the rival's line: the rival moves left, a full clearance from it.
  assert.equal(lane(-1, fullGap, 0.5), 0.5 - clearance);
  assert.equal(lane(-0.5, fullGap, 0.5), (0.5 - clearance) / 2);
  // The player left of it: it moves right.
  assert.equal(lane(-1, fullGap, -1), -1 + clearance);
  // Already further away than the clearance: it stays where it is.
  assert.equal(lane(-1, fullGap, 0.5, -4), -4);
  // Dead level: toward the road's centre.
  assert.equal(lane(-1, fullGap, 2, 2), 2 - clearance);
  assert.equal(lane(-1, fullGap, -2, -2), -2 + clearance);
  assert.equal(lane(-1, fullGap, 0, 0), clearance);
});

test("the blocking lane stays inside the lane limits", () => {
  assert.equal(lane(1, fullGap, 9, 0, 4), 4);
  assert.equal(lane(1.4, fullGap, -9, 0, 4), -4);
  assert.equal(lane(-1, fullGap, 1, 0, 1.5), -1.5);
});

test("no blocking with the player ahead, alongside, far back or dropping back", () => {
  // Level or ahead of the rival's centre.
  assert.equal(overtakeBlockLane(1, 0, 6, 0, length, 3, 32, 30, clearance), 0);
  assert.equal(overtakeBlockLane(1, 0, 6, -10, length, 3, 32, 30, clearance), 0);
  // Its nose within the release gap of the rival's tail, or overlapping it: the rival lets go.
  assert.equal(lane(1, overtakeBlockReleaseGap, 3), 0);
  assert.equal(lane(1, -1, 3), 0);
  // Out of range.
  assert.equal(lane(1, overtakeBlockRange, 3), 0);
  assert.equal(lane(1, overtakeBlockRange + 20, 3), 0);
  assert.ok(lane(1, overtakeBlockRange - overtakeBlockFadeLength / 2, 3) > 0);
  // Falling back faster than the closing margin.
  assert.equal(lane(1, fullGap, 3, 0, 6, 30 - overtakeBlockClosingMargin - 0.01), 0);
  assert.equal(lane(1, fullGap, 3, 0, 6, 30 - overtakeBlockClosingMargin), 3);
});

/**
 * The lane a rival on its line at 20 m/s holds after a second, with `player` (by default 10 m behind its tail, 3 m to
 * the right, closing at 2 m/s) as its only traffic.
 */
function driverLane(options: Partial<AiDriverOptions>, player?: AiObstacle, others: readonly AiObstacle[] = []): number {
  const line = circuit();
  const driver = new AiDriver(line, { difficulty, packSlot: 0, ...options });
  const u = 0.1;
  const theirs = player ?? { u: u - (length + 10) / line.length, lateralOffset: 3, speed: 22 };
  for (let frame = 0; frame < 60; frame++) {
    driver.update(1 / 60, {
      car: { position: [0, 0, 0], forward: [0, 0, 1], speed: 20 },
      track: { u, lateralOffset: 0 },
      obstacles: [...others, theirs],
      player: theirs,
    });
  }
  return (driver as unknown as { laneOffset: number }).laneOffset;
}

test("an OVERTAKE rival moves across in front of the player closing from behind", () => {
  const free = driverLane({ mode: "OVERTAKE" });
  const blocking = driverLane({ mode: "OVERTAKE", overtakeBlock: 1 });
  const weak = driverLane({ mode: "OVERTAKE", overtakeBlock: 0.3 });
  // Avoiding: the player 1 m to the right, inside the clearance, so the rival moves left.
  const near: AiObstacle = { u: 0.1 - (length + 10) / circuit().length, lateralOffset: 1, speed: 22 };
  const avoiding = driverLane({ mode: "OVERTAKE", overtakeBlock: -1 }, near);
  assert.ok(blocking > free + 0.5, `${blocking} vs ${free}`);
  assert.ok(weak > free && weak < blocking, `${weak}`);
  assert.ok(avoiding < driverLane({ mode: "OVERTAKE" }, near) - 0.5, `${avoiding}`);
});

test("OTMOD 0, other modes and a player ahead drive exactly as without blocking", () => {
  const free = driverLane({ mode: "OVERTAKE" });
  assert.equal(driverLane({ mode: "OVERTAKE", overtakeBlock: 0 }), free);
  for (const mode of ["RACING", "RACING_BOOST", "ELIMINATION", "RACELINE"] as const) {
    assert.equal(driverLane({ mode, overtakeBlock: 1 }), driverLane({ mode }), mode);
  }
  const line = circuit();
  const ahead: AiObstacle = { u: 0.1 + 30 / line.length, lateralOffset: 3, speed: 22 };
  assert.equal(driverLane({ mode: "OVERTAKE", overtakeBlock: 1 }, ahead), driverLane({ mode: "OVERTAKE" }, { ...ahead }));
});

test("a rival does not move across into another car beside it", () => {
  const line = circuit();
  // A third car level with the rival, 2.5 m to its right: between it and the player's lane.
  const beside: AiObstacle = { u: 0.1 + 1 / line.length, lateralOffset: 2.5, speed: 20 };
  assert.equal(driverLane({ mode: "OVERTAKE", overtakeBlock: 1 }, undefined, [beside]), driverLane({ mode: "OVERTAKE" }, undefined, [beside]));
  // The same car on the other side is no obstacle to the block.
  const otherSide: AiObstacle = { ...beside, lateralOffset: -3 };
  assert.ok(driverLane({ mode: "OVERTAKE", overtakeBlock: 1 }, undefined, [otherSide]) > driverLane({ mode: "OVERTAKE" }, undefined, [otherSide]) + 0.5);
  // Further back than 2 m clear of overlapping, it no longer counts as beside.
  const back: AiObstacle = { ...beside, u: 0.1 - (length + 2.5) / line.length };
  assert.ok(driverLane({ mode: "OVERTAKE", overtakeBlock: 1 }, undefined, [back]) > driverLane({ mode: "OVERTAKE" }, undefined, [back]) + 0.5);
});
