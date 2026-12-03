import assert from "node:assert/strict";
import { test } from "node:test";
import { parseCameraDatabase, type RacingLine, type RaceDefinition } from "../src/formats/databases";
import { quatFromAxisAngle, transformPoint, type Vec3 } from "../src/math/mat4";
import {
  AiDriver, catchupPower, sampleRacingLine,
  type AiObstacle, type CarControlOutput, type CarTelemetryView, type GameDataDifficulty,
} from "../src/game/aiDriver";
import { QuickRaceSelector, RaceManager, type RaceObservation } from "../src/game/raceManager";
import { CameraController, cameraPresetFromDefinition, type CameraView } from "../src/game/cameraController";
import { GoldenHash, goldenFor } from "./goldenHash";

function circuit(radius = 100, curveRadius = radius, width = 16): RacingLine {
  return {
    version: 1, creationDate: "synthetic", timestamp: 0, sceneName: "Practice", tolerance: 0,
    reverse: false, length: 2 * Math.PI * radius, edgeModifier: 0, flyingLapStartInterpolant: 0, metadata: {},
    points: Array.from({ length: 80 }, (_, i) => {
      const a = i * 2 * Math.PI / 80;
      return {
        position: [radius * (1 - Math.cos(a)), 0, radius * Math.sin(a)],
        forward: [Math.sin(a), 0, Math.cos(a)], lateral: [Math.cos(a), 0, -Math.sin(a)],
        width, offset: 0, curvatureRadius: curveRadius,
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

const baseCar: CarTelemetryView = { position: [0, 0, 0], forward: [0, 0, 1], speed: 20 };
const baseTrack = { u: 0, lateralOffset: 0 };

function approximate(actual: number, expected: number, tolerance = 1e-6): void {
  assert.ok(Math.abs(actual - expected) < tolerance, `expected ${actual} to be within ${tolerance} of ${expected}`);
}

test("AI follows a closed course, correcting steering in both directions", () => {
  const line = circuit();
  const start = sampleRacingLine(line, 0);
  assert.deepEqual(sampleRacingLine(line, 1), start);
  assert.deepEqual(sampleRacingLine(line, -0.25), sampleRacingLine(line, 0.75));
  const driver = new AiDriver(line, { difficulty });
  const right = driver.update(0.2, { car: { ...baseCar, forward: [-1, 0, 0] }, track: baseTrack });
  assert.ok(right.steer > 0.7);
  driver.reset();
  const left = driver.update(0.2, { car: { ...baseCar, forward: [1, 0, 0] }, track: baseTrack });
  assert.ok(left.steer < -0.7);
});

test("AI brakes in advance of a tight corner and accounts for grip and track scaling", () => {
  const line = circuit(100, 180);
  const corner = { ...line, points: line.points.map((point, i) => i === 3 ? { ...point, curvatureRadius: 75 } : point) };
  const frame = { car: { ...baseCar, speed: 32 }, track: baseTrack };
  const normal = new AiDriver(line, { difficulty }).update(0.25, frame);
  const precaution = new AiDriver(corner, { difficulty }).update(0.25, frame);
  const slippery = new AiDriver(corner, { difficulty, trackScales: [0.5, 1, 0.7] }).update(0.25, frame);
  assert.ok(normal.throttle > 0 && normal.brake === 0);
  assert.ok(precaution.brake > 0 && precaution.throttle === 0);
  assert.ok(slippery.brake > precaution.brake);
});

test("AI follows the authored racing line across the road at once, and caps only how fast it moves off it", () => {
  // A wide straight whose authored racing line sits 6 m right of the centerline.
  const line = circuit(5000, 5000, 30);
  const swung = { ...line, points: line.points.map(point => ({ ...point, offset: 6 })) };
  const driver = new AiDriver(swung, { difficulty });
  const laneOffset = () => (driver as unknown as { laneOffset: number }).laneOffset;
  driver.update(0.1, { car: baseCar, track: baseTrack });
  approximate(laneOffset(), 6, 1e-9);
  // Pulling out to pass a car on that line still moves the lane off it at no more than 1.5 m/s.
  const leader = { u: 25 / line.length, lateralOffset: 6, speed: 10 };
  for (let step = 1; step <= 5; step++) {
    driver.update(0.1, { car: baseCar, track: { ...baseTrack, lateralOffset: 6 }, obstacles: [leader] });
    approximate(Math.abs(laneOffset() - 6), 0.15 * step, 1e-9);
  }
});

test("AI plans braking points and corner speeds from the car's measured limits, never above its defaults", () => {
  const line = circuit(180);
  const frame = { car: { ...baseCar, speed: 36 }, track: baseTrack };
  const typical = new AiDriver(line, { difficulty }).update(0.25, frame);
  const strong = new AiDriver(line, { difficulty, carLimits: { braking: 20, cornering: 25 } }).update(0.25, frame);
  const weak = new AiDriver(line, { difficulty, carLimits: { braking: 5.6, cornering: 7.5 } }).update(0.25, frame);
  assert.deepEqual(strong, typical);
  assert.ok(typical.throttle > 0 && typical.brake === 0, JSON.stringify(typical));
  assert.ok(weak.brake > 0 && weak.throttle === 0, JSON.stringify(weak));
});

test("AI picks a free passing lane and brakes when clearance is unavailable", () => {
  const line = circuit();
  const leader = { u: 8 / line.length, lateralOffset: 0, speed: 2 };
  const rightBlocker = { u: 3 / line.length, lateralOffset: 2.75, speed: 2 };
  const leftBlocker = { u: 3 / line.length, lateralOffset: -2.75, speed: 2 };
  const update = (obstacles: readonly typeof leader[]) =>
    new AiDriver(line, { difficulty }).update(0.3, { car: baseCar, track: baseTrack, obstacles });
  const clear = update([]);
  const passLeft = update([leader, rightBlocker]);
  const passRight = update([leader, leftBlocker]);
  const blocked = update([leader, rightBlocker, leftBlocker]);
  assert.ok(passLeft.steer < clear.steer);
  assert.ok(passRight.steer > clear.steer);
  approximate(blocked.steer, clear.steer);
  assert.ok(blocked.brake > 0.8 && blocked.throttle === 0);
  const seamDriver = new AiDriver(line, { difficulty });
  const position = sampleRacingLine(line, 0.998);
  const seam = seamDriver.update(0.2, {
    car: { ...baseCar, position: position.position, forward: position.forward },
    track: { u: 0.998, lateralOffset: 0 }, obstacles: [{ ...leader, u: 0.004 }],
  });
  assert.ok(seam.brake > 0.7);

  // On a narrower road where preferred clearance exceeds laneLimit, AI still finds a safe passing lane
  // and keeps accelerating past a stopped car instead of deadlocking at 0 m/s.
  const narrow = circuit(100, 100, 9); // halfWidth = 4.5, laneLimit = 3.25
  const stoppedAhead = { u: 10 / narrow.length, lateralOffset: 0, speed: 0 };
  const narrowDriver = new AiDriver(narrow, {
    difficulty: { ...difficulty, DIFFICULTY_OVERTAKE_CLEARANCE: 1.5 }, // preferred clearance = 3.5 > 3.25
  });
  const passing = narrowDriver.update(0.3, {
    car: { ...baseCar, speed: 2 },
    track: baseTrack,
    obstacles: [stoppedAhead],
  });
  assert.ok(passing.throttle > 0.1 && passing.brake === 0, `expected passing throttle, got ${JSON.stringify(passing)}`);
  assert.ok(Math.abs(passing.steer) > 0.05, `expected steering around stopped car, got ${passing.steer}`);
});

// Issue #170: FORD_GT in PACBR traffic pulled out to pass SHELBY_GR1 40-45 m ahead at the same 36 m/s, ran its passing
// lane at the lane limit 1.5 m wide of its aim, met the crest at u ≈ 0.073 against the barrier and spun seven times.
// Without the held-up rule, F150 then settled 60 m behind MODEL_T at MODEL_T's speed and never pulled out to pass.
test("AI pulls out to pass a car it closes on or that holds it up, not one pulling away at its own speed", () => {
  const line = circuit(2000);
  const laneAfter = (leader: AiObstacle, speed: number, maxSpeed: number) => {
    const driver = new AiDriver(line, { difficulty, maxSpeed });
    const car = { ...baseCar, speed, velocity: [0, 0, speed] as Vec3 };
    for (let step = 0; step < 10; step++) driver.update(0.1, { car, track: baseTrack, obstacles: [leader] });
    return (driver as unknown as { laneOffset: number }).laneOffset;
  };
  const ahead = (distance: number, speed: number): AiObstacle => ({ u: distance / line.length, lateralOffset: 0, speed });
  // On a road it may take at 46 m/s, a car 45 m ahead at its own 36 m/s, or pulling away, is no reason to leave the line.
  approximate(laneAfter(ahead(1000, 0), 36, 46), 0);
  approximate(laneAfter(ahead(45, 36), 36, 46), 0);
  approximate(laneAfter(ahead(45, 40), 36, 46), 0);
  // The same car 45 m ahead at 20 m/s is closing at 16 m/s: pull out (at 1.5 m/s for 1 s).
  approximate(Math.abs(laneAfter(ahead(45, 20), 36, 46)), 1.5, 1e-9);
  // Within its lookahead (5 + 0.55 · 36 m) a car at the same speed is still passed.
  approximate(Math.abs(laneAfter(ahead(20, 36), 36, 46)), 1.5, 1e-9);
  // 60 m behind a car at its own 30 m/s on a road it may take at 65 m/s, following would hold it to 40 m/s: pass.
  approximate(Math.abs(laneAfter(ahead(60, 30), 30, 65)), 1.5, 1e-9);
  approximate(laneAfter(ahead(60, 30), 30, 46), 0);
});

test("AI lifts off and counter-steers when the car slides, but not when it rolls backwards", () => {
  const line = circuit(2000);
  const drive = (velocity?: Vec3) =>
    new AiDriver(line, { difficulty }).update(0.5, { car: { ...baseCar, speed: 25, velocity }, track: baseTrack });
  const gripping = drive();
  assert.ok(gripping.throttle > 0.3, `expected throttle on a straight, got ${JSON.stringify(gripping)}`);
  // Travelling along the nose is not a slide: identical to a car that reports no velocity.
  assert.deepEqual(drive([0, 0, 25]), gripping);
  // Travelling 0.35 rad off the nose (heading error sense negative): throttle off, steer toward the direction of travel.
  const sliding = drive([25 * Math.sin(-0.35), 0, 25 * Math.cos(-0.35)]);
  assert.equal(sliding.throttle, 0);
  assert.ok(sliding.steer < gripping.steer - 0.3, `expected counter-steer, got ${sliding.steer} vs ${gripping.steer}`);
  // A small slip only eases the throttle.
  const twitch = drive([25 * Math.sin(0.2), 0, 25 * Math.cos(0.2)]);
  assert.ok(twitch.throttle > 0 && twitch.throttle < gripping.throttle && twitch.steer > gripping.steer);
  // Rolling backwards after a spin is not a slide to catch.
  assert.deepEqual(drive([0, 0, -6]), gripping);
});

test("AI moves its lane across the road at no more than 1.5 m/s when it pulls out to pass", () => {
  const line = circuit(2000);
  const driver = new AiDriver(line, { difficulty });
  const laneOffset = () => (driver as unknown as { laneOffset: number }).laneOffset;
  const leader = { u: 25 / line.length, lateralOffset: 0, speed: 10 };
  for (let step = 1; step <= 10; step++) {
    driver.update(0.1, { car: baseCar, track: baseTrack, obstacles: [leader] });
    approximate(Math.abs(laneOffset()), 0.15 * step, 1e-9);
  }
});

test("AI eases its steering gain off above 38 m/s", () => {
  const line = circuit(5000);
  const steer = (speed: number) => new AiDriver(line, { difficulty }).update(0.1, {
    car: { ...baseCar, speed, forward: [Math.sin(0.1), 0, Math.cos(0.1)] }, track: baseTrack,
  }).steer;
  const at20 = steer(20), at38 = steer(38), at76 = steer(76);
  assert.ok(at20 < 0 && at38 < 0 && at76 < 0);
  approximate(at38 / at20, 1, 0.05);
  approximate(at76 / at38, 0.5, 0.05);
});

// Issue #163: over a crest the car is lighter by v² · crest / g of its weight, so a corner on a crest allows less speed.
test("AI plans a corner on a crest slower than the same corner on the flat", () => {
  const line = circuit(300);
  const spacing = line.length / line.points.length;
  // A bump at point 2 (47 m ahead) with 0.01/m of convex curvature: the second difference is 2h / spacing².
  const crested = line.points.map((_, i) => i === 2 ? 0.01 * spacing * spacing / 2 : 0);
  const frame = { car: { ...baseCar, speed: 40 }, track: baseTrack };
  const flat = new AiDriver(line, { difficulty, lineHeights: line.points.map(() => 0) }).update(0.5, frame);
  const crest = new AiDriver(line, { difficulty, lineHeights: crested }).update(0.5, frame);
  // On the flat the 300 m corner allows about 51 m/s; over the crest about 29 m/s, braking from 47 m out.
  assert.ok(flat.throttle > 0.3 && flat.brake === 0, `expected throttle on the flat, got ${JSON.stringify(flat)}`);
  assert.ok(crest.brake > 0.2 && crest.throttle === 0, `expected braking for the crest, got ${JSON.stringify(crest)}`);
  // The crest speed cap must hold through the approach and while crossing the crest sample, not vanish at point 2.
  const atU = (u: number, heights: readonly number[]) => {
    const sample = sampleRacingLine(line, u);
    return new AiDriver(line, { difficulty, lineHeights: heights }).update(0.5, {
      car: { ...baseCar, position: sample.position, forward: sample.forward, speed: 40 },
      track: { u, lateralOffset: 0 },
    });
  };
  const count = line.points.length;
  const approaching = atU(1.99 / count, crested);
  const onCrest = atU(2 / count, crested);
  const crossing = atU(2.05 / count, crested);
  const crossingFlat = atU(2.05 / count, line.points.map(() => 0));
  assert.ok(crossingFlat.throttle > 0.3 && crossingFlat.brake === 0, `expected throttle on flat crossing, got ${JSON.stringify(crossingFlat)}`);
  for (const [label, out] of [["approaching", approaching], ["on crest", onCrest], ["crossing", crossing]] as const) {
    assert.ok(out.brake > 0.5 && out.throttle === 0, `expected braking while ${label}, got ${JSON.stringify(out)}`);
  }
  // Level ground at any height, or heights that do not match the line's points, change nothing.
  assert.deepEqual(new AiDriver(line, { difficulty, lineHeights: line.points.map(() => -45) }).update(0.5, frame), flat);
  assert.deepEqual(new AiDriver(line, { difficulty, lineHeights: [0, 1, 2] }).update(0.5, frame), flat);
  assert.deepEqual(new AiDriver(line, { difficulty }).update(0.5, frame), flat);
});

// Issue #163: the AI steers its direction of travel, not its nose, at the target; the counter-steer stays on top.
test("AI pursues with its direction of travel: a car crabbing outward steers less toward that direction", () => {
  const line = circuit(5000);
  const slip = 0.05;
  const speed = 40;
  const steer = (velocity?: Vec3) => new AiDriver(line, { difficulty }).update(0.5, {
    car: { ...baseCar, speed, velocity }, track: baseTrack,
  }).steer;
  const straight = steer();
  const crabbing = steer([speed * Math.sin(slip), 0, speed * Math.cos(slip)]);
  // Steering per radian of slip: 2.5 of counter-steer, less the pursuit gain (1.6 × 38 / 40) on the course error.
  const smoothing = -Math.expm1(-10 * 0.5);
  approximate(crabbing - straight, smoothing * (2.5 - 1.6 * 38 / speed) * slip, 2e-3);
});

// Issue #163: drifting outward past the lane limit at racing speed, the AI steers back toward the centre; holding its
// line, moving back in, or at a speed where heading pursuit still has its full gain, it does not.
test("AI steers back toward the centre while it drifts outward past its lane limit at speed", () => {
  const line = circuit(5000);
  // 16 m road: half-width 8, lane limit 8 − 1 (half car) − 1 (edge margin) = 6.
  const run = (from: number, to: number, speed = 40, obstacles: AiObstacle[] = []) => {
    const driver = new AiDriver(line, { difficulty });
    const car = { ...baseCar, speed };
    driver.update(0.1, { car: { ...car, position: [from, 0, 0] }, track: { u: 0, lateralOffset: from }, obstacles });
    return driver.update(0.1, { car: { ...car, position: [to, 0, 0] }, track: { u: 0, lateralOffset: to }, obstacles });
  };
  const outward = run(6.3, 6.5), inward = run(6.7, 6.5), holding = run(6.5, 6.5);
  // Positive offsets are toward +x; facing +z, steering toward the centre is negative. Outward at 2 m/s, 0.5 s ahead:
  // 6.5 + 1 − 6 = 1.5 m past the limit, 0.45 of lock before smoothing.
  assert.ok(outward.steer < inward.steer - 0.2, `expected edge steering, got ${outward.steer} vs ${inward.steer}`);
  approximate(holding.steer, inward.steer, 0.05);
  // Well inside the lane limit, drifting outward changes nothing.
  approximate(run(2.3, 2.5).steer, run(2.7, 2.5).steer, 0.05);
  // At 20 m/s pursuit corrects the drift itself, and the guard stays out of it.
  approximate(run(6.3, 6.5, 20).steer, run(6.7, 6.5, 20).steer, 0.05);
  // With a car 30 m behind on the other side of the road, the lane is the passing logic's, and the guard stays out of it.
  const behind = [{ u: 1 - 30 / line.length, lateralOffset: -4, speed: 40 }];
  approximate(run(6.3, 6.5, 40, behind).steer, run(6.7, 6.5, 40, behind).steer, 0.05);
});

test("catchup power saturates behind and fades out ahead", () => {
  approximate(catchupPower(difficulty, 0), 1);
  approximate(catchupPower(difficulty, -40), 1.1);
  approximate(catchupPower(difficulty, -500), 1.2);
  approximate(catchupPower(difficulty, 20), 0.875);
  approximate(catchupPower(difficulty, 45), 0.75);
  approximate(catchupPower(difficulty, 75), 0.875);
  approximate(catchupPower(difficulty, 100), 1);
  approximate(catchupPower(difficulty, 500), 1);
  assert.ok(catchupPower(difficulty, 20, 1) > catchupPower(difficulty, 20, -1));
  const driver = new AiDriver(circuit(), { difficulty });
  approximate(driver.update(0.1, { car: baseCar, track: baseTrack, referenceGap: -500 }).powerMultiplier, 1.2);
});

test("AI uses boost on a clear fast segment and backs away after sustained barrier contact", () => {
  const line = circuit(250);
  const frame = { car: baseCar, track: baseTrack, boostCharges: 1 };
  const driver = new AiDriver(line, { difficulty, mode: "RACING_BOOST" });
  assert.ok(driver.update(0.5, frame).boost);
  assert.equal(driver.update(0.5, { ...frame, boostActive: true }).boost, false);
  assert.equal(new AiDriver(line, { difficulty }).update(0.5, frame).boost, false);
  const pinned = { ...frame, car: { ...baseCar, blocked: true, speed: 0.1 } };
  assert.equal(driver.update(2, pinned).driveDirection, 1);
  const reversing = driver.update(0.02, pinned);
  assert.equal(reversing.driveDirection, -1);
  assert.equal(reversing.boost, false);
  assert.equal(driver.update(0.2, frame).driveDirection, -1);
  assert.equal(driver.update(1, frame).driveDirection, 1);
});

test("AI detects wall-pinned stalls even when blocked is false, reverses cleanly, and steers back from road edges", () => {
  const line = circuit(250);
  const driver = new AiDriver(line, { difficulty });
  const pinnedUnflagged = {
    car: { ...baseCar, blocked: false, speed: 0.1 },
    track: { u: 0.05, lateralOffset: 6.5 },
  };
  // Commanding forward throttle while stationary with blocked: false triggers reverse after > 2 s.
  let out = driver.update(0.5, pinnedUnflagged);
  assert.equal(out.driveDirection, 1);
  assert.ok(out.throttle > 0.2);
  for (let i = 0; i < 3; i++) out = driver.update(0.5, pinnedUnflagged);
  assert.equal(out.driveDirection, 1);
  const reversing = driver.update(0.1, pinnedUnflagged);
  assert.equal(reversing.driveDirection, -1);
  assert.ok(reversing.throttle > 0.5 && Math.abs(reversing.steer) >= 0.6);
  // Resumes forward driving after backing out.
  const resumed = driver.update(1.2, { car: { ...baseCar, speed: 4 }, track: { u: 0.051, lateralOffset: 3 } });
  assert.equal(resumed.driveDirection, 1);

  // Scraping along a wall at ~2 m/s with near-zero track progress also triggers reverse recovery.
  driver.reset();
  const scraping = {
    car: { ...baseCar, blocked: false, speed: 2.0 },
    track: { u: 0.1, lateralOffset: 7.5 },
  };
  for (let i = 0; i < 21; i++) out = driver.update(0.1, scraping);
  assert.equal(out.driveDirection, -1);
  // Normal forward motion at speed never triggers stall reversal even on repeated snapshots.
  driver.reset();
  for (let i = 0; i < 30; i++) out = driver.update(0.1, { car: { ...baseCar, blocked: false, speed: 20 }, track: baseTrack });
  assert.equal(out.driveDirection, 1);
});

test("AI keeps climbing a steep or loose grid while it gains ground instead of reversing down the hill", () => {
  const line = circuit(250);
  const uphill: Vec3 = [0, Math.sin(15 * Math.PI / 180), Math.cos(15 * Math.PI / 180)];
  // Crawling up a 15° gravel grid at 0.6 m/s, flagged "blocked" by the host's low-speed timer: never back up.
  const crawler = new AiDriver(line, { difficulty });
  let u = 0.01;
  for (let i = 0; i < 100; i++) {
    u += 0.6 * 0.1 / line.length;
    const out = crawler.update(0.1, { car: { ...baseCar, forward: uphill, speed: 0.6, blocked: i >= 10 }, track: { u, lateralOffset: 0 } });
    assert.equal(out.driveDirection, 1, `reversed after ${(i * 0.1).toFixed(1)} s while advancing uphill`);
    if (i > 10) assert.ok(out.throttle > 0.5, `throttle ${out.throttle}`);
  }
  // Even a flat-road car making slow but steady progress (> 0.25 m/s) is not treated as stalled.
  const slow = new AiDriver(line, { difficulty });
  u = 0.2;
  for (let i = 0; i < 60; i++) {
    u += 0.4 * 0.1 / line.length;
    assert.equal(slow.update(0.1, { car: { ...baseCar, speed: 0.4, blocked: true }, track: { u, lateralOffset: 0 } }).driveDirection, 1);
  }
  // Uphill inside the lane but momentarily not gaining ground (wheels scrabbling): hold on well past the flat-road
  // 2 s stall window, and only then try backing out.
  const scrabbling = new AiDriver(line, { difficulty });
  const stuck = { car: { ...baseCar, forward: uphill, speed: 0.2, blocked: false }, track: { u: 0.4, lateralOffset: 0.5 } };
  for (let i = 0; i < 50; i++) assert.equal(scrabbling.update(0.1, stuck).driveDirection, 1, `gave up at ${(i * 0.1).toFixed(1)} s`);
  let reversed = false;
  for (let i = 0; i < 20 && !reversed; i++) reversed = scrabbling.update(0.1, stuck).driveDirection === -1;
  assert.ok(reversed, "a car that never gains ground still recovers eventually");
  // Pinned against the barrier on a slope (outside the lane) still uses the normal 2 s recovery.
  const pinned = new AiDriver(line, { difficulty });
  const wall = { car: { ...baseCar, forward: uphill, speed: 0.1, blocked: true }, track: { u: 0.6, lateralOffset: 7.6 } };
  let out = pinned.update(1, wall);
  out = pinned.update(1, wall);
  assert.equal(out.driveDirection, 1);
  assert.equal(pinned.update(0.1, wall).driveDirection, -1);
});

const line = circuit();
const entrants = [{ id: "p", carId: "roadster", isPlayer: true }, { id: "a", carId: "tourer" }];

function observation(id: string, u: number, backwards = false): RaceObservation {
  const { position, forward } = sampleRacingLine(line, u);
  return {
    id, car: { ...baseCar, position, forward: backwards ? [-forward[0], -forward[1], -forward[2]] : forward },
    track: { u, lateralOffset: 0 },
  };
}

test("race grid honors the start offset and ground and unlocks mobility at GO", () => {
  const race = new RaceManager({ line, entrants, laps: 2, mode: "RACING", startU: 0.2, ground: () => ({ height: 3 }) });
  assert.equal(race.phase, "INTRO");
  assert.equal(race.canMove, false);
  const [player, opponent] = race.grid;
  assert.ok(player!.progress < 0 && player!.progress > opponent!.progress);
  approximate(player!.track.u, 0.2 + player!.progress);
  assert.ok(player!.track.lateralOffset < 0 && opponent!.track.lateralOffset > 0);
  for (const grid of race.grid) {
    assert.equal(grid.position[1], 3);
    assert.ok(grid.forward.every(Number.isFinite));
    approximate(Math.hypot(...grid.forward), 1);
    approximate(Math.hypot(...grid.rotation), 1);
  }
  race.update(2, [observation("p", 0.75)]);
  assert.equal(race.phase, "COUNTDOWN");
  assert.equal(race.countdownLabel, "3");
  assert.equal(race.canMove, false);
  assert.equal(race.standings[0]!.progress, player!.progress);
  for (const label of ["2", "1", "GO!"]) {
    race.update(1, []);
    assert.equal(race.countdownLabel, label);
  }
  assert.equal(race.phase, "RACING");
  assert.equal(race.canMove, true);
  race.update(1, []);
  assert.equal(race.countdownLabel, null);
  assert.equal(race.elapsedRaceTime, 1);
  assert.equal(race.tryBoost("p"), false);
});

test("race tracks both directions of the seam and awards laps and boost once", () => {
  const refills: [string, number][] = [];
  const race = new RaceManager({
    line, entrants, laps: 2, mode: "RACING_BOOST", introSeconds: 0, boostDuration: 2,
    onBoostReplenished: (id, charges) => refills.push([id, charges]),
  });
  const player = () => race.standings.find(row => row.id === "p")!;
  assert.equal(race.tryBoost("p"), false);
  race.update(3, []);
  assert.equal(race.tryBoost("p"), true);
  assert.equal(race.tryBoost("p"), false);
  race.update(1, [observation("p", 0.01)]);
  assert.equal(player().completedLaps, 0);
  assert.equal(player().boostActive, true);
  race.update(1, [observation("p", 0.99, true)]);
  assert.ok(player().progress < 0 && player().wrongWay);
  assert.equal(player().boostActive, false);
  race.update(1, [observation("p", 0.01)]);
  assert.equal(player().completedLaps, 0);
  assert.equal(player().wrongWay, false);
  for (const u of [0.32, 0.69, 0.99, 0.01]) race.update(1, [observation("p", u)]);
  assert.equal(player().completedLaps, 1);
  assert.equal(player().lap, 2);
  assert.ok(player().bestLapTime! > 0 && player().lapTime > 0 && player().lapTime < 1);
  assert.deepEqual(refills, [["p", 1]]);
  for (const u of [0.99, 0.01]) race.update(1, [observation("p", u)]);
  assert.equal(player().completedLaps, 1);
  assert.deepEqual(refills, [["p", 1]]);
  race.update(0.5, [observation("p", 0.005)]);
  assert.equal(player().wrongWay, true);
});

test("race ranks live leaders, resolves frame crossing order, and freezes player finish standings", () => {
  const race = new RaceManager({ line, entrants, laps: 1, mode: "RACING", introSeconds: 0 });
  race.update(3, []);
  for (const u of [0.01, 0.32, 0.69, 0.97]) {
    race.update(1, [observation("p", u), observation("a", u + 0.015)]);
  }
  assert.deepEqual(race.standings.map(({ id, place }) => [id, place]), [["a", 1], ["p", 2]]);
  race.update(1, [observation("p", 0.03), observation("a", 0.05)]);
  assert.equal(race.phase, "FINISHED");
  const final = race.finalStandings!;
  approximate(final[0]!.finishTime!, 4 + 0.015 / 0.065);
  approximate(final[1]!.finishTime!, 4.5);
  assert.equal(final[1]!.completedLaps, 1);
  const input: CarControlOutput = {
    throttle: 0, brake: 1, steer: -0.5, powerMultiplier: 1, handbrake: false, boost: false, driveDirection: 1,
  };
  const autopilot = { ...input, brake: 0, throttle: 1, steer: 0.6 };
  const takeover = race.finishControl(input, autopilot);
  assert.ok(takeover.steer > input.steer && takeover.steer < autopilot.steer);
  race.update(3, [observation("p", 0.4)]);
  assert.equal(race.standings, final);
  assert.equal(race.finishControl(input, autopilot), autopilot);
});

test("quick race cycles caller-owned presets and resolves explicit selections", () => {
  const presets: RaceDefinition[] = ["Quarry", "Orchard", "Dunes"].map(trackId => ({
    trackId, gameplayId: "RACING", laps: 3, participants: [{ carId: "roadster", control: "PLAYER_ACTIVE" }],
  }));
  const selector = new QuickRaceSelector(presets);
  assert.deepEqual(Array.from({ length: 4 }, () => selector.next().trackId), ["Quarry", "Orchard", "Dunes", "Quarry"]);
  const chosen = selector.next({ carId: "coupe", difficulty: "HARD", laps: 7, mode: "RACING_BOOST" });
  assert.deepEqual(chosen, {
    trackId: "Orchard", mode: "RACING_BOOST", difficulty: "HARD", laps: 7,
    entrants: [{ id: "grid-1", carId: "coupe", isPlayer: true }],
  });
  assert.deepEqual(selector.custom(chosen), chosen);
  assert.throws(() => new RaceManager({
    line, ...chosen, rule: { MIN_CARS: 1, MAX_CARS: 4, MAX_LAPS: 5 },
  }), /lap count/);
});

function checkMatrices(view: CameraView): void {
  for (const matrix of [view.viewMatrix, view.projMatrix]) {
    assert.equal(matrix.length, 16);
    assert.ok(matrix.every(Number.isFinite));
  }
  const eyeSpace = transformPoint(view.viewMatrix, view.eye);
  eyeSpace.forEach(value => approximate(value, 0, 1e-4));
  assert.ok(transformPoint(view.viewMatrix, view.target)[2] > 0);
  approximate(transformPoint(view.projMatrix, [0, 0, view.near])[2], -1);
  approximate(transformPoint(view.projMatrix, [0, 0, view.far])[2], 1);
}

test("camera cycles four playable views and preserves selection through overrides", () => {
  const controller = new CameraController();
  const frame = { car: baseCar, aspect: 16 / 9 };
  const expected = ["CHASE_FAR", "CHASE_NEAR", "HOOD", "BUMPER", "CHASE_FAR"];
  for (const [i, mode] of expected.entries()) {
    const view = controller.update(0.02, { ...frame, cameraNextPressed: i !== 0 });
    assert.equal(view.modeName, mode);
    assert.equal(view.showPlayerCar, mode.startsWith("CHASE"));
    checkMatrices(view);
  }
  const lookBack = controller.update(0.1, { ...frame, lookBack: true });
  assert.equal(lookBack.modeName, "LOOK_BACK");
  assert.ok(lookBack.eye[2] > lookBack.target[2]);
  checkMatrices(lookBack);
  assert.equal(controller.update(0.1, frame).modeName, "CHASE_FAR");
  for (const [phase, mode] of [["INTRO", "INTRO"], ["FINISHED", "FINISH"]] as const) {
    const start = controller.update(0.1, { ...frame, phase, phaseElapsed: 0, lookBack: true });
    const next = controller.update(0.1, { ...frame, phase, phaseElapsed: 1, lookBack: true });
    assert.equal(start.modeName, mode);
    assert.notDeepEqual(start.eye, next.eye);
    checkMatrices(start);
    checkMatrices(next);
  }
});

test("chase eases around heading changes, expands at speed and clears hills", () => {
  const controller = new CameraController({ ground: () => 5, groundClearance: 0.5 });
  const frame = { car: { ...baseCar, speed: 0 }, aspect: 1.6 };
  const slow = controller.update(0.016, frame);
  const fast = controller.update(0.016, { ...frame, car: { ...frame.car, speed: 55 } });
  assert.equal(slow.eye[1], 5.5);
  assert.ok(fast.eye[2] < slow.eye[2] && fast.fovYRad > slow.fovYRad);
  const turned = { ...frame, car: { ...frame.car, forward: [1, 0, 0] as Vec3, position: [0, 10, 0] as Vec3 } };
  const initial = controller.update(0.03, turned);
  const settled = controller.update(2, turned);
  assert.ok(initial.eye[2] < -7);
  assert.ok(settled.eye[0] < -7 && Math.abs(settled.eye[2]) < 0.02);
  assert.ok(initial.eye[1] < settled.eye[1]);
  checkMatrices(settled);
});

test("camera adapts a synthetic authored lens and follows the vehicle rotation on mounts", () => {
  const [definition] = parseCameraDatabase(`
:CAMERA_SYSTEM_CAMERA ENTITY_SUB_TYPE_CAMERA_PRACTICE DIRECTOR_CAMERA_GROUP_TYPE_PRACTICE "Practice" CAMERA_LEVEL_TYPE_PRACTICE
:CAMERA_SYSTEM_CAMERA_FOV 47
:CAMERA_SYSTEM_CAMERA_OFFSET 0 0 12
:CAMERA_SYSTEM_CAMERA_SUBJECT_VISIBLE 0
:CAMERA_SYSTEM_CAMERA_CREATE
:CAMERA_SYSTEM_MOUNTING_OFFSET 0 0 2
:CAMERA_SYSTEM_MOUNTING_CREATE
`);
  const camera = new CameraController({ presets: { HOOD: cameraPresetFromDefinition("HOOD", definition!) } });
  camera.nextMode();
  camera.nextMode();
  const view = camera.update(0, {
    aspect: 1, car: { ...baseCar, rotation: quatFromAxisAngle([1, 0, 0], -Math.PI / 4) },
  });
  assert.equal(view.modeName, "HOOD");
  approximate(view.eye[1], Math.SQRT2);
  approximate(view.fovYRad, 47 * Math.PI / 180);
  assert.equal(view.showPlayerCar, false);
  checkMatrices(view);
});

// Recorded per V8 version (see goldenHash.ts), last when the AI stopped pulling out to pass cars it neither closes on
// nor is held up by (#170); before that, when its lane-change rate cap, road-edge margin and high-speed steering gain changed (#144).
const AI_RACE_GOLDEN_RUN = ["80ddffd1c2b346c7", "9f2a1fb99a50a31a", "97acf2a30e7c35f3", "b3fa999007294c5e", "41c4edbf2f8a3578", "63cf8869431b8de1"];
const AI_RACE_GOLDEN = goldenFor({ "12.4": AI_RACE_GOLDEN_RUN, "13.6": AI_RACE_GOLDEN_RUN });

test("golden: four AI cars race a boost circuit around a stalled car and a pinned car bit-identically", { skip: AI_RACE_GOLDEN.skip }, () => {
  const radius = 120;
  const course = circuit(radius, radius, 14);
  const entrants = ["p", "a", "b", "c"].map((id, i) => ({ id, carId: `car-${i}`, isPlayer: i === 0 }));
  const race = new RaceManager({
    line: course, entrants, laps: 2, mode: "RACING_BOOST", introSeconds: 0.5, countdownStepSeconds: 0.5,
    boostChargesPerLap: 1, boostDuration: 2,
  });
  const cars = race.grid.map((grid, slot) => ({
    id: grid.id, position: [...grid.position] as Vec3, heading: Math.atan2(grid.forward[0], grid.forward[2]), speed: 0,
    driver: new AiDriver(course, {
      difficulty, mode: "RACING_BOOST", packSlot: [-1, -0.3, 0.3, 1][slot]!, trackScales: [1, 1.05, 0.95],
      maxSpeed: 40 + slot * 3, halfWidth: 1, halfLength: 2.2,
    }),
  }));
  const progress = (position: Readonly<Vec3>) => {
    const angle = Math.atan2(position[2], radius - position[0]);
    return {
      u: angle / (2 * Math.PI) - Math.floor(angle / (2 * Math.PI)),
      lateralOffset: radius - Math.hypot(position[0] - radius, position[2]),
    };
  };
  const stalled = { u: 0.3, lateralOffset: 0, speed: 0, halfWidth: 1.1, halfLength: 2.4 };
  const dt = 1 / 60;
  const hash = new GoldenHash();
  const checkpoints: string[] = [];
  let reversed = 0, boosted = 0;
  for (let frame = 0; frame < 1200; frame++) {
    const standings = race.standings;
    const player = standings.find(row => row.isPlayer)!;
    const samples = cars.map(car => ({ ...progress(car.position), speed: car.speed }));
    const outputs = cars.map((car, i) => {
      const standing = standings.find(row => row.id === car.id)!;
      const pinned = i === 3 && frame >= 500 && frame < 700;
      const output = car.driver.update(dt, {
        car: {
          position: car.position, forward: [Math.sin(car.heading), 0, Math.cos(car.heading)], speed: car.speed,
          blocked: pinned, grip: 8 + i, brakingDeceleration: 9,
        },
        track: samples[i]!,
        obstacles: [...samples.filter((_, j) => j !== i), stalled],
        referenceGap: (standing.progress - player.progress) * course.length,
        boostCharges: standing.boostCharges, boostActive: standing.boostActive,
      });
      if (output.boost && race.tryBoost(car.id)) boosted++;
      if (output.driveDirection < 0) reversed++;
      return output;
    });
    hash.add(outputs);
    if (race.canMove) {
      cars.forEach((car, i) => {
        const output = outputs[i]!;
        const boost = standings.find(row => row.id === car.id)!.boostActive ? 1.3 : 1;
        car.speed += (output.driveDirection * output.throttle * 7 * output.powerMultiplier * boost
          - output.brake * 12 * Math.sign(car.speed)) * dt;
        if (i === 3 && frame >= 500 && frame < 700) car.speed = 0;
        car.heading += output.steer * car.speed * dt / 6;
        car.position[0] += Math.sin(car.heading) * car.speed * dt;
        car.position[2] += Math.cos(car.heading) * car.speed * dt;
      });
    }
    race.update(dt, cars.map(car => ({
      id: car.id, track: progress(car.position),
      car: { position: car.position, forward: [Math.sin(car.heading), 0, Math.cos(car.heading)], speed: Math.abs(car.speed) },
    })));
    hash.add(race.phase).add(race.standings);
    if (frame % 200 === 199) checkpoints.push(hash.digest());
  }
  assert.ok(reversed > 0 && boosted > 0, `reversed ${reversed}, boosted ${boosted}`);
  assert.deepEqual(checkpoints, AI_RACE_GOLDEN.golden);
});
