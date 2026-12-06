import type { TextureArchive } from "../formats/dxt.js";
import type { GeometryWorkerRequest, GeometryWorkerResponse } from "./geometryWorker.js";
import { compileTrack, textureNames, type CompiledTrack, type TrackMeshBytes } from "./trackGeometry.js";

/** The bundled geometry worker's source, embedded by `scripts/build.mjs`; undefined when run from source (tests). */
declare const __FR3_GEOMETRY_WORKER__: string | undefined;

interface Pending {
  bytes: TrackMeshBytes;
  textures: TextureArchive;
  resolve: (track: CompiledTrack) => void;
  reject: (error: Error) => void;
}

/** A copy of `bytes` that owns its whole buffer, so posting it does not clone a larger buffer it is a view of. */
function owned(bytes: Uint8Array): Uint8Array {
  return bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength ? bytes : bytes.slice();
}

/**
 * Compiles tracks ({@link compileTrack}) in a background worker, so the main thread keeps drawing the loading screen
 * while a track's meshes are parsed and merged. The result is the one the main thread computes. Where no worker can
 * run (no `Worker`, an unbundled build, or a worker that fails to start), tracks compile on the main thread instead.
 */
export class TrackCompiler {
  private worker: Worker | null | undefined;
  private url: string | undefined;
  private nextId = 1;
  private readonly pending = new Map<number, Pending>();

  /**
   * Start the worker ahead of a {@link compile}, so its script is parsed while the track downloads. It stops again once
   * it has no track to compile.
   */
  warm(): void {
    this.start();
  }

  compile(bytes: TrackMeshBytes, textures: TextureArchive): Promise<CompiledTrack> {
    const worker = this.start();
    if (!worker) return Promise.resolve().then(() => compileTrack(bytes, textures));
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      this.pending.set(id, { bytes, textures, resolve, reject });
      const request: GeometryWorkerRequest = {
        id,
        bytes: { objects: owned(bytes.objects), vertices: owned(bytes.vertices), info: owned(bytes.info), scene: owned(bytes.scene) },
        textures: textureNames(textures),
      };
      worker.postMessage(request);
    });
  }

  dispose(): void {
    this.stop();
    this.worker = null;
    for (const { reject } of this.pending.values()) reject(new Error("Track compile cancelled: the engine was disposed"));
    this.pending.clear();
  }

  private start(): Worker | null {
    if (this.worker !== undefined) return this.worker;
    this.worker = null;
    if (typeof __FR3_GEOMETRY_WORKER__ !== "string" || typeof Worker === "undefined" || typeof Blob === "undefined") return null;
    try {
      this.url = URL.createObjectURL(new Blob([__FR3_GEOMETRY_WORKER__], { type: "text/javascript" }));
      const worker = new Worker(this.url, { name: "fr3-geometry" });
      worker.onmessage = ({ data }: MessageEvent<GeometryWorkerResponse>) => {
        const request = this.pending.get(data.id);
        if (!request) return;
        this.pending.delete(data.id);
        // An idle worker kept its heap (60 to 80 MB of renderer memory through the race): it is started again for
        // the next track instead.
        if (this.pending.size === 0) {
          this.stop();
          this.worker = undefined;
        }
        if ("error" in data) request.reject(new Error(data.error));
        else request.resolve(data.track);
      };
      // A worker that cannot start or dies: compile what it held, and everything after, on the main thread.
      worker.onerror = event => {
        event.preventDefault();
        this.fallBack();
      };
      this.worker = worker;
    } catch {
      this.stop();
    }
    return this.worker;
  }

  private fallBack(): void {
    this.stop();
    this.worker = null;
    const held = [...this.pending.values()];
    this.pending.clear();
    for (const { bytes, textures, resolve, reject } of held) {
      try {
        resolve(compileTrack(bytes, textures));
      } catch (cause) {
        reject(cause instanceof Error ? cause : new Error(String(cause)));
      }
    }
  }

  private stop(): void {
    this.worker?.terminate();
    if (this.url) URL.revokeObjectURL(this.url);
    this.url = undefined;
  }
}
