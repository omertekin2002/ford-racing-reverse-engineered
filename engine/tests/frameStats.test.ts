import assert from "node:assert/strict";
import { test } from "node:test";

import { FRAME_COUNTERS, FRAME_TIMINGS, FrameStats, percentile } from "../src/render/frameStats.js";

/** A clock that returns the queued times in order. */
function scriptedClock(...times: number[]) {
  const queue = [...times];
  return () => {
    const next = queue.shift();
    if (next === undefined) throw new Error("clock exhausted");
    return next;
  };
}

/** Commit frames whose drawCalls are the given values (the clock is irrelevant here). */
function frames(stats: FrameStats, ...drawCalls: number[]) {
  for (const value of drawCalls) {
    stats.beginFrame();
    stats.drawCalls = value;
    stats.endFrame();
  }
}

test("nearest-rank percentiles on known inputs", () => {
  const values = Float64Array.from({ length: 100 }, (_, i) => i + 1);
  assert.equal(percentile(values, 50), 50);
  assert.equal(percentile(values, 95), 95);
  assert.equal(percentile(values, 99), 99);
  assert.equal(percentile(values, 100), 100);
  assert.equal(percentile(values, 0), 1);
  assert.equal(percentile([7], 99), 7);
  assert.equal(percentile([], 50), 0);
  assert.equal(percentile([1, 2, 3, 4], 50), 2);
  assert.equal(percentile([1, 2, 3, 4], 51), 3);
});

test("summary reports mean, p50, p95, p99 and max over shuffled frames", () => {
  const stats = new FrameStats(200, () => 0);
  const order = Array.from({ length: 100 }, (_, i) => (i * 37) % 100 + 1);
  assert.equal(new Set(order).size, 100);
  frames(stats, ...order);
  const { drawCalls } = stats.summary().counters;
  assert.deepEqual(drawCalls, { mean: 50.5, p50: 50, p95: 95, p99: 99, max: 100 });
});

test("timings come from the injected clock: frame is tick to tick, update and render bracket the work", () => {
  // Frame 1: begin 0, render 4, end 10. Frame 2: begin 16, render 19, end 30. Frame 3 throws in update: begin 40, end 45.
  const stats = new FrameStats(8, scriptedClock(0, 4, 10, 16, 19, 30, 40, 45));
  stats.beginFrame(); stats.markRenderStart(); stats.endFrame();
  stats.beginFrame(); stats.markRenderStart(); stats.endFrame();
  stats.beginFrame(); stats.endFrame();
  // A second endFrame before the next beginFrame must not commit (or read the clock).
  stats.endFrame();
  const { count, totalFrames, timings } = stats.summary();
  assert.equal(count, 3);
  assert.equal(totalFrames, 3);
  // First frame has no previous tick: its frameMs is its own 10 ms. Then 16 and 24 ms tick to tick.
  assert.equal(timings.frameMs.max, 24);
  assert.equal(timings.frameMs.p50, 16);
  assert.equal(timings.frameMs.mean, (10 + 16 + 24) / 3);
  // Update 4, 3, and 5 (the throwing frame counts entirely as update); render 6, 11, 0.
  assert.equal(timings.updateMs.mean, 4);
  assert.equal(timings.updateMs.max, 5);
  assert.equal(timings.renderMs.max, 11);
  assert.equal(timings.renderMs.p50, 6);
  assert.equal(timings.renderMs.mean, 17 / 3);
});

test("the ring buffer keeps the newest frames once it wraps", () => {
  const stats = new FrameStats(4, () => 0);
  frames(stats, 1, 2, 3);
  assert.equal(stats.summary().counters.drawCalls.max, 3);
  frames(stats, 4, 5, 6, 100);
  const summary = stats.summary();
  assert.equal(summary.count, 4);
  assert.equal(summary.capacity, 4);
  assert.equal(summary.totalFrames, 7);
  // Window is [4, 5, 6, 100]: frames 1..3 were overwritten.
  assert.deepEqual(summary.counters.drawCalls, { mean: 115 / 4, p50: 5, p95: 100, p99: 100, max: 100 });
  frames(stats, 7, 8, 9, 10, 11);
  assert.deepEqual(stats.summary().counters.drawCalls, { mean: 9.5, p50: 9, p95: 11, p99: 11, max: 11 });
});

test("counters start at zero every frame and carry uploads made between frames into the next one", () => {
  const stats = new FrameStats(8, () => 0);
  for (const counter of FRAME_COUNTERS) assert.equal(stats[counter], 0);
  stats.beginFrame();
  for (const counter of FRAME_COUNTERS) stats[counter] += 3;
  stats.endFrame();
  for (const counter of FRAME_COUNTERS) assert.equal(stats[counter], 0, counter);
  // An async texture upload between ticks belongs to the next frame.
  stats.textureUploads++;
  stats.textureUploadBytes += 64;
  stats.beginFrame();
  stats.textureUploads++;
  stats.endFrame();
  const { counters } = stats.summary();
  assert.equal(counters.textureUploads.max, 3);
  assert.equal(counters.textureUploadBytes.max, 64);
  assert.equal(counters.textureUploadBytes.p50, 3);
});

test("reset forgets the window, tick-to-tick baseline, and pending counters", () => {
  const stats = new FrameStats(8, scriptedClock(0, 10, 20, 30, 500, 504, 510));
  stats.beginFrame(); stats.endFrame();
  stats.beginFrame(); stats.endFrame();
  stats.triangles = 99;
  stats.reset();
  const empty = stats.summary();
  assert.equal(empty.count, 0);
  assert.equal(empty.totalFrames, 0);
  for (const metric of FRAME_TIMINGS) assert.deepEqual(empty.timings[metric], { mean: 0, p50: 0, p95: 0, p99: 0, max: 0 });
  for (const metric of FRAME_COUNTERS) assert.deepEqual(empty.counters[metric], { mean: 0, p50: 0, p95: 0, p99: 0, max: 0 });
  assert.equal(stats.triangles, 0);
  // A pause across reset() must not inflate the next frame's frameMs with pre-reset timestamps.
  stats.beginFrame(); stats.drawCalls = 2; stats.markRenderStart(); stats.endFrame();
  const after = stats.summary();
  assert.equal(after.count, 1);
  assert.equal(after.counters.drawCalls.max, 2);
  assert.equal(after.timings.frameMs.max, 10);
});

test("capacity must be a positive integer", () => {
  assert.throws(() => new FrameStats(0), RangeError);
  assert.throws(() => new FrameStats(1.5), RangeError);
});
