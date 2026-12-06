/**
 * Entry point of the geometry worker: parses and compiles a track's or a car's meshes off the main thread (see
 * {@link GeometryCompiler}). `scripts/build.mjs` bundles it on its own and embeds it in the engine bundle.
 */
import type { TextureArchive } from "../formats/dxt.js";
import type { CompiledGeometry } from "./sceneRenderer.js";
import {
  compiledTrackTransfers, compileModelFiles, compileTrack, geometryTransfers, type CompiledTrack, type TrackMeshBytes,
} from "./trackGeometry.js";

export type GeometryWorkerRequest =
  | { id: number; kind: "track"; bytes: TrackMeshBytes; textures: TextureArchive }
  | { id: number; kind: "model"; bytes: TrackMeshBytes; textures: TextureArchive; livery?: string };
export type GeometryWorkerResponse =
  | { id: number; track: CompiledTrack }
  | { id: number; geometry: CompiledGeometry }
  | { id: number; error: string };

interface WorkerScope {
  onmessage: ((event: MessageEvent<GeometryWorkerRequest>) => void) | null;
  postMessage(message: GeometryWorkerResponse, transfer?: Transferable[]): void;
}

const scope = globalThis as unknown as WorkerScope;
scope.onmessage = ({ data: request }) => {
  const { id } = request;
  try {
    if (request.kind === "track") {
      const track = compileTrack(request.bytes, request.textures);
      scope.postMessage({ id, track }, compiledTrackTransfers(track));
    } else {
      const geometry = compileModelFiles(request.bytes, request.textures, { livery: request.livery });
      scope.postMessage({ id, geometry }, geometryTransfers(geometry));
    }
  } catch (cause) {
    scope.postMessage({ id, error: cause instanceof Error ? cause.message : String(cause) });
  }
};
