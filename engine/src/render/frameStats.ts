/**
 * Per-frame cost counters and timings for the WebGL2 engine.
 *
 * The renderers bump the public counter fields while they draw and upload; `FordRacing3App.tick` brackets each
 * frame with `beginFrame` / `markRenderStart` / `endFrame`. Committed frames land in a fixed-size ring buffer, so
 * recording a frame never allocates. Only `summary()` (a diagnostics call, not the frame loop) allocates.
 */

export const FRAME_COUNTERS = [
  "drawCalls", "triangles", "bufferUploads", "bufferUploadBytes", "textureUploads", "textureUploadBytes",
  "programSwitches",
] as const;
export const FRAME_TIMINGS = ["frameMs", "updateMs", "renderMs"] as const;

export type FrameCounter = typeof FRAME_COUNTERS[number];
export type FrameTiming = typeof FRAME_TIMINGS[number];

export interface MetricSummary {
  mean: number;
  p50: number;
  p95: number;
  p99: number;
  max: number;
}

export interface FrameStatsSummary {
  /** Frames in the window (at most `capacity`). */
  count: number;
  capacity: number;
  /** Frames committed since construction or the last `reset()`, including those the ring buffer dropped. */
  totalFrames: number;
  timings: Record<FrameTiming, MetricSummary>;
  counters: Record<FrameCounter, MetricSummary>;
}

/** The counters a frame is accumulating. Renderers increment these directly. */
export interface FrameCounters {
  drawCalls: number;
  triangles: number;
  bufferUploads: number;
  bufferUploadBytes: number;
  textureUploads: number;
  textureUploadBytes: number;
  programSwitches: number;
}

const METRICS = [...FRAME_TIMINGS, ...FRAME_COUNTERS] as const;
const WIDTH = METRICS.length;
export const DEFAULT_FRAME_STATS_CAPACITY = 600;

const defaultClock = (): number => globalThis.performance?.now() ?? Date.now();

/** Nearest-rank percentile of an ascending array (`p` in 0..100). */
export function percentile(sorted: ArrayLike<number>, p: number): number {
  if (!sorted.length) return 0;
  const rank = Math.ceil(p / 100 * sorted.length);
  return sorted[Math.min(sorted.length, Math.max(1, rank)) - 1]!;
}

function summarize(values: Float64Array): MetricSummary {
  if (!values.length) return { mean: 0, p50: 0, p95: 0, p99: 0, max: 0 };
  values.sort();
  let sum = 0;
  for (const value of values) sum += value;
  return {
    mean: sum / values.length,
    p50: percentile(values, 50),
    p95: percentile(values, 95),
    p99: percentile(values, 99),
    max: values[values.length - 1]!,
  };
}

export class FrameStats implements FrameCounters {
  drawCalls = 0;
  triangles = 0;
  bufferUploads = 0;
  bufferUploadBytes = 0;
  textureUploads = 0;
  textureUploadBytes = 0;
  programSwitches = 0;

  readonly capacity: number;
  private readonly rows: Float64Array;
  /** Next row to write. */
  private head = 0;
  private count = 0;
  private total = 0;
  private frameStart = NaN;
  private renderStart = NaN;
  private previousFrameStart = NaN;
  /** A frame has begun and not been committed yet. */
  private open = false;

  constructor(capacity = DEFAULT_FRAME_STATS_CAPACITY, private readonly clock: () => number = defaultClock) {
    if (!Number.isInteger(capacity) || capacity < 1) throw new RangeError("Frame stats capacity must be a positive integer");
    this.capacity = capacity;
    this.rows = new Float64Array(capacity * WIDTH);
  }

  /** Start a frame. Counters bumped since the last `endFrame` (e.g. by async uploads) belong to this frame. */
  beginFrame(): void {
    const now = this.clock();
    this.previousFrameStart = this.frameStart;
    this.frameStart = now;
    this.renderStart = NaN;
    this.open = true;
  }

  /** The update step is done and `render()` starts. */
  markRenderStart(): void {
    this.renderStart = this.clock();
  }

  /**
   * Commit the frame to the ring buffer and zero the counters. `frameMs` is the time since the previous
   * `beginFrame`; the first frame has no previous tick and reports its own update + render time instead. When
   * `markRenderStart` was not called (the update step threw), the whole frame counts as update time. Calling it
   * again before the next `beginFrame` does nothing.
   */
  endFrame(): void {
    if (!this.open) return;
    this.open = false;
    const now = this.clock();
    const renderStart = Number.isNaN(this.renderStart) ? now : this.renderStart;
    const base = this.head * WIDTH;
    const rows = this.rows;
    rows[base] = Number.isNaN(this.previousFrameStart) ? now - this.frameStart : this.frameStart - this.previousFrameStart;
    rows[base + 1] = renderStart - this.frameStart;
    rows[base + 2] = now - renderStart;
    rows[base + 3] = this.drawCalls;
    rows[base + 4] = this.triangles;
    rows[base + 5] = this.bufferUploads;
    rows[base + 6] = this.bufferUploadBytes;
    rows[base + 7] = this.textureUploads;
    rows[base + 8] = this.textureUploadBytes;
    rows[base + 9] = this.programSwitches;
    this.head = (this.head + 1) % this.capacity;
    if (this.count < this.capacity) this.count++;
    this.total++;
    this.clearCounters();
    this.renderStart = NaN;
  }

  /** Forget recorded frames, the tick-to-tick baseline, and the current frame's counters. */
  reset(): void {
    this.head = 0;
    this.count = 0;
    this.total = 0;
    this.frameStart = NaN;
    this.renderStart = NaN;
    this.previousFrameStart = NaN;
    this.open = false;
    this.clearCounters();
  }

  summary(): FrameStatsSummary {
    const column = (index: number): Float64Array => {
      const values = new Float64Array(this.count);
      // Oldest first: when the buffer is full the oldest row is at `head`.
      const start = this.count < this.capacity ? 0 : this.head;
      for (let i = 0; i < this.count; i++) values[i] = this.rows[((start + i) % this.capacity) * WIDTH + index]!;
      return values;
    };
    const timings = {} as Record<FrameTiming, MetricSummary>;
    const counters = {} as Record<FrameCounter, MetricSummary>;
    METRICS.forEach((metric, index) => {
      const target = (FRAME_TIMINGS as readonly string[]).includes(metric)
        ? timings as Record<string, MetricSummary> : counters as Record<string, MetricSummary>;
      target[metric] = summarize(column(index));
    });
    return { count: this.count, capacity: this.capacity, totalFrames: this.total, timings, counters };
  }

  private clearCounters(): void {
    this.drawCalls = 0;
    this.triangles = 0;
    this.bufferUploads = 0;
    this.bufferUploadBytes = 0;
    this.textureUploads = 0;
    this.textureUploadBytes = 0;
    this.programSwitches = 0;
  }
}
