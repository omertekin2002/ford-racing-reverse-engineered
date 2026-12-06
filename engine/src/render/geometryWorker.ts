/**
 * Entry point of the geometry worker: parses and compiles a track's meshes off the main thread (see
 * {@link TrackCompiler}). `scripts/build.mjs` bundles it on its own and embeds it in the engine bundle.
 */
import type { TextureArchive } from "../formats/dxt.js";
import { compiledTrackTransfers, compileTrack, type TrackMeshBytes } from "./trackGeometry.js";

export interface GeometryWorkerRequest { id: number; bytes: TrackMeshBytes; textures: TextureArchive }
export type GeometryWorkerResponse =
  | { id: number; track: ReturnType<typeof compileTrack> }
  | { id: number; error: string };

interface WorkerScope {
  onmessage: ((event: MessageEvent<GeometryWorkerRequest>) => void) | null;
  postMessage(message: GeometryWorkerResponse, transfer?: Transferable[]): void;
}

const scope = globalThis as unknown as WorkerScope;
scope.onmessage = ({ data: { id, bytes, textures } }) => {
  let track: ReturnType<typeof compileTrack>;
  try {
    track = compileTrack(bytes, textures);
  } catch (cause) {
    scope.postMessage({ id, error: cause instanceof Error ? cause.message : String(cause) });
    return;
  }
  scope.postMessage({ id, track }, compiledTrackTransfers(track));
};
