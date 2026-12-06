import type { TextureArchive } from "../formats/dxt.js";
import { parse3dObjDb, parseBinInfo, parseXbx } from "../formats/xbx.js";
import { buildGroundGrid, groundGridTransfers, type GroundGridData } from "../physics/trackSpatial.js";
import { compileModelGeometry, type CompiledGeometry, type CompileOptions } from "./sceneRenderer.js";

/** A 3D bundle's mesh, vertex, name and scene files, unpacked. Its textures stay on the main thread for upload. */
export interface TrackMeshBytes {
  objects: Uint8Array;
  vertices: Uint8Array;
  info: Uint8Array;
  scene: Uint8Array;
}

/** A compiled track: its geometry (as `compileModel(..., { mergeStatic: true })` builds it) and its collision grid. */
export interface CompiledTrack {
  geometry: CompiledGeometry;
  /** The ground triangles of its collision grid ({@link buildGroundGrid}), for `TrackSpatial`. */
  ground: GroundGridData;
}

/**
 * The texture fields {@link compileModelGeometry} reads (kind, name, flags and format class), without palettes or pixels:
 * what the geometry worker is sent in place of the whole archive.
 */
export function textureNames(archive: TextureArchive): TextureArchive {
  return {
    palettes256: [], palettes16: [], supplementaryPalettes256: [],
    textures: archive.textures.map(texture => texture.kind === "reference"
      ? { kind: "reference", name: texture.name, flags: texture.flags }
      : { ...texture, mips: [] }),
  };
}

/** Parse a 3D bundle's meshes and compile them (a car: `compileModel(...)` without its upload). */
export function compileModelFiles(bytes: TrackMeshBytes, textures: TextureArchive, options?: CompileOptions): CompiledGeometry {
  const binInfo = parseBinInfo(bytes.info);
  return compileModelGeometry(parseXbx(bytes.objects, bytes.vertices), textures, binInfo, parse3dObjDb(bytes.scene, binInfo), options);
}

/** Parse a track's meshes and compile them, merged for its static pose, with its collision grid. */
export function compileTrack(bytes: TrackMeshBytes, textures: TextureArchive): CompiledTrack {
  const binInfo = parseBinInfo(bytes.info);
  const xbx = parseXbx(bytes.objects, bytes.vertices);
  const geometry = compileModelGeometry(xbx, textures, binInfo, parse3dObjDb(bytes.scene, binInfo), { mergeStatic: true });
  return { geometry, ground: buildGroundGrid(xbx) };
}

/** The distinct buffers compiled geometry can hand over without a copy: its vertex, UV and index arrays. */
export function geometryTransfers(geometry: CompiledGeometry): ArrayBuffer[] {
  const views = [geometry.vertices, geometry.darkUvs, geometry.indices,
    geometry.static?.vertices, geometry.static?.darkUvs, geometry.static?.indices];
  return [...new Set(views.flatMap(view => view && view.buffer instanceof ArrayBuffer ? [view.buffer] : []))];
}

/** The distinct buffers a compiled track can hand over without a copy: its geometry's and its collision grid's. */
export function compiledTrackTransfers({ geometry, ground }: CompiledTrack): ArrayBuffer[] {
  return [...new Set([...geometryTransfers(geometry), ...groundGridTransfers(ground)])];
}
