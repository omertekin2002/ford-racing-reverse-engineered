import type { TextureArchive } from "../formats/dxt.js";
import type { GeometryWorkerRequest, GeometryWorkerResponse } from "./geometryWorker.js";
import type { CompiledGeometry } from "./sceneRenderer.js";
import { compileModelFiles, compileTrack, textureNames, type CompiledTrack, type TrackMeshBytes } from "./trackGeometry.js";

/** The bundled geometry worker's source, embedded by `scripts/build.mjs`; undefined when run from source (tests). */
declare const __FR3_GEOMETRY_WORKER__: string | undefined;

/** How long an idle worker is kept for the next compile (a car looked at next on the car select screen). */
const IDLE_MS = 1500;
/** How long a worker started by {@link GeometryCompiler.warm} waits for its first job (the files still downloading). */
const WARM_MS = 15_000;

type Job =
  | { kind: "track"; bytes: TrackMeshBytes; textures: TextureArchive; resolve: (track: CompiledTrack) => void; reject: (error: Error) => void }
  | { kind: "model"; bytes: TrackMeshBytes; textures: TextureArchive; livery?: string; resolve: (geometry: CompiledGeometry) => void; reject: (error: Error) => void };

interface Slot {
  worker: Worker;
  pending: Map<number, Job>;
}

/** A copy of `bytes` that owns its whole buffer, so posting it does not clone a larger buffer it is a view of. */
function owned(bytes: Uint8Array): Uint8Array {
  return bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength ? bytes : bytes.slice();
}

/** Run `job` on this thread. */
function runHere(job: Job): void {
  try {
    if (job.kind === "track") job.resolve(compileTrack(job.bytes, job.textures));
    else job.resolve(compileModelFiles(job.bytes, job.textures, { livery: job.livery }));
  } catch (cause) {
    job.reject(cause instanceof Error ? cause : new Error(String(cause)));
  }
}

/**
 * Parses and compiles tracks ({@link compileTrack}, with their collision grid) and cars ({@link compileModelFiles}) in
 * background workers, so the main thread keeps drawing the loading screen and the car select screen while meshes are
 * parsed and merged. Each result is the one the main thread computes. Up to two workers run, so a race's track and its
 * cars compile side by side; each stops shortly after its last job, so none keeps its heap through a race. Where no
 * worker can run (no `Worker`, an unbundled build, or a worker that fails to start), everything compiles on the main
 * thread instead.
 */
export class GeometryCompiler {
  private readonly slots: Slot[] = [];
  private url: string | undefined;
  private unavailable = false;
  private nextId = 1;
  private idleTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly poolSize: number;

  constructor(poolSize = Math.min(2, Math.max(1, ((globalThis.navigator?.hardwareConcurrency ?? 2) - 1)))) {
    this.poolSize = poolSize;
  }

  /** Start a worker ahead of a compile, so its script is parsed while the files download. */
  warm(): void {
    if (this.slots.length === 0) this.spawn();
    this.scheduleIdle(WARM_MS);
  }

  compileTrack(bytes: TrackMeshBytes, textures: TextureArchive): Promise<CompiledTrack> {
    return new Promise((resolve, reject) => this.submit({ kind: "track", bytes, textures, resolve, reject }));
  }

  compileModel(bytes: TrackMeshBytes, textures: TextureArchive, livery?: string): Promise<CompiledGeometry> {
    return new Promise((resolve, reject) => this.submit({ kind: "model", bytes, textures, livery, resolve, reject }));
  }

  dispose(): void {
    this.unavailable = true;
    const held = this.slots.flatMap(slot => [...slot.pending.values()]);
    this.stopAll();
    for (const { reject } of held) reject(new Error("Geometry compile cancelled: the engine was disposed"));
  }

  private submit(job: Job): void {
    const slot = this.pick();
    if (!slot) {
      // Asynchronous, as a worker's answer is.
      void Promise.resolve().then(() => runHere(job));
      return;
    }
    const id = this.nextId++;
    slot.pending.set(id, job);
    const bytes = { objects: owned(job.bytes.objects), vertices: owned(job.bytes.vertices), info: owned(job.bytes.info), scene: owned(job.bytes.scene) };
    const request: GeometryWorkerRequest = job.kind === "track"
      ? { id, kind: "track", bytes, textures: textureNames(job.textures) }
      : { id, kind: "model", bytes, textures: textureNames(job.textures), livery: job.livery };
    slot.worker.postMessage(request);
    this.scheduleIdle();
  }

  /** An idle worker, else a new one while the pool has room, else the least busy. Null when workers cannot run. */
  private pick(): Slot | null {
    const idle = this.slots.find(slot => slot.pending.size === 0);
    if (idle) return idle;
    if (this.slots.length < this.poolSize) {
      const spawned = this.spawn();
      if (spawned) return spawned;
    }
    if (this.slots.length === 0) return null;
    return this.slots.reduce((best, slot) => (slot.pending.size < best.pending.size ? slot : best));
  }

  private spawn(): Slot | null {
    if (this.unavailable || typeof __FR3_GEOMETRY_WORKER__ !== "string" || typeof Worker === "undefined" || typeof Blob === "undefined") {
      return null;
    }
    try {
      this.url ??= URL.createObjectURL(new Blob([__FR3_GEOMETRY_WORKER__], { type: "text/javascript" }));
      const worker = new Worker(this.url, { name: "fr3-geometry" });
      const slot: Slot = { worker, pending: new Map() };
      worker.onmessage = ({ data }: MessageEvent<GeometryWorkerResponse>) => {
        const job = slot.pending.get(data.id);
        if (!job) return;
        slot.pending.delete(data.id);
        this.scheduleIdle();
        if ("error" in data) job.reject(new Error(data.error));
        else if (job.kind === "track" && "track" in data) job.resolve(data.track);
        else if (job.kind === "model" && "geometry" in data) job.resolve(data.geometry);
        else job.reject(new Error("Geometry worker answered with the wrong kind of result"));
      };
      // A worker that cannot start or dies: compile what every worker held, and everything after, on the main thread.
      worker.onerror = event => {
        event.preventDefault();
        this.fallBack();
      };
      this.slots.push(slot);
      return slot;
    } catch {
      this.fallBack();
      return null;
    }
  }

  /**
   * Stop every worker once none has had a job for {@link IDLE_MS}: an idle worker keeps its heap (60 to 80 MB of
   * renderer memory through a race). The next compile starts one again.
   */
  private scheduleIdle(ms = IDLE_MS): void {
    if (this.idleTimer !== undefined) clearTimeout(this.idleTimer);
    this.idleTimer = undefined;
    if (this.slots.length === 0) return;
    this.idleTimer = setTimeout(() => {
      this.idleTimer = undefined;
      if (this.slots.every(slot => slot.pending.size === 0)) this.stopAll();
      else this.scheduleIdle();
    }, ms);
  }

  private fallBack(): void {
    this.unavailable = true;
    const held = this.slots.flatMap(slot => [...slot.pending.values()]);
    this.stopAll();
    for (const job of held) runHere(job);
  }

  private stopAll(): void {
    if (this.idleTimer !== undefined) clearTimeout(this.idleTimer);
    this.idleTimer = undefined;
    for (const slot of this.slots) {
      slot.worker.terminate();
      slot.pending.clear();
    }
    this.slots.length = 0;
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = undefined;
  }
}
