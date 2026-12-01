// Writes what the TypeScript engine parses from every 3dobjs.XBX/3dobjsp.XBX mesh pair, one JSON line per pair, for
// the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-xbx.ts [game-dir] > oracle-xbx.jsonl
//
// Each line is {path, geometry, slots}, or {path, error} when unpacking or parsing fails. path is the 3dobjs file.
// geometry is true for a pair, parsed with parseXbx, and false for a 3dobjs file with no 3dobjsp beside it (only
// 3ddata/cars/mach1a/3dobjs1.xbx), parsed with parse3dObjsXbx alone. A slot is {radiusBits, boundsBits, flags,
// group2Flags, offsetXBits, offsetZBits, rawHeaderSha256, groups}, where the *Bits fields are f32 bit patterns and
// groups holds both part lists. A part is {f, g, primaryTexture, vertexCount, stripCount, word8, word12,
// descriptorExtension, stripsSha256, indicesSha256}; stripsSha256 hashes each strip as its u32 length then its u16
// indices. With geometry, a part also has the SHA-256 of the little-endian bytes of positions, packedAttributes,
// normals, colors, uv0, uv1, uv2 and vertexExtension (both streams in order), or null for an absent stream.
// The game directory defaults to the repo's game/.

import { createHash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { parse3dObjsXbx, parseXbx, type MeshPart, type MeshPartGeometry, type MeshSlot } from "../src/formats/xbx.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";
import { unpackFr3Resource } from "../src/vfs/zlib.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const bytesOf = (array: ArrayBufferView): Uint8Array => new Uint8Array(array.buffer, array.byteOffset, array.byteLength);
const sha256 = (...arrays: ArrayBufferView[]): string => {
  const hash = createHash("sha256");
  for (const array of arrays) hash.update(bytesOf(array));
  return hash.digest("hex");
};
const optional = (array: ArrayBufferView | undefined): string | null => (array ? sha256(array) : null);
const f32Bits = (values: Float32Array): number[] => [...new Uint32Array(Float32Array.from(values).buffer)];

function describePart(part: MeshPart | MeshPartGeometry, geometry: boolean): object {
  const strips = createHash("sha256");
  for (const strip of part.strips) {
    strips.update(bytesOf(Uint32Array.of(strip.length)));
    strips.update(bytesOf(strip));
  }
  const line: Record<string, unknown> = {
    f: part.f,
    g: part.g,
    primaryTexture: part.primaryTexture,
    vertexCount: part.vertexCount,
    stripCount: part.stripCount,
    word8: part.word8,
    word12: part.word12,
    descriptorExtension: [...part.descriptorExtension],
    stripsSha256: strips.digest("hex"),
    indicesSha256: sha256(part.indices),
  };
  if (geometry) {
    const mesh = part as MeshPartGeometry;
    Object.assign(line, {
      positionsSha256: sha256(mesh.positions),
      packedAttributesSha256: sha256(mesh.packedAttributes),
      normalsSha256: sha256(mesh.normals),
      colorsSha256: sha256(mesh.colors),
      uv0Sha256: optional(mesh.uv0),
      uv1Sha256: optional(mesh.uv1),
      uv2Sha256: optional(mesh.uv2),
      vertexExtensionSha256: mesh.vertexExtension ? sha256(...mesh.vertexExtension) : null,
    });
  }
  return line;
}

function describe(file: string, slots: MeshSlot<MeshPart | MeshPartGeometry>[], geometry: boolean): object {
  return {
    path: file,
    geometry,
    slots: slots.map(slot => ({
      radiusBits: f32Bits(Float32Array.of(slot.radius))[0],
      boundsBits: f32Bits(slot.bounds),
      flags: slot.flags,
      group2Flags: slot.group2Flags,
      offsetXBits: f32Bits(Float32Array.of(slot.offsetX))[0],
      offsetZBits: f32Bits(Float32Array.of(slot.offsetZ))[0],
      rawHeaderSha256: sha256(slot.rawHeader),
      groups: slot.groups.map(group => group.map(part => describePart(part, geometry))),
    })),
  };
}

const files = vfs.list();
for (const file of files.filter(name => /(^|\/)3dobjs[^/]*\.xbx$/.test(name) && !name.endsWith("/3dobjsp.xbx"))) {
  const vertices = file.endsWith("/3dobjs.xbx") ? file.replace(/3dobjs\.xbx$/, "3dobjsp.xbx") : undefined;
  const geometry = vertices !== undefined && vfs.has(vertices);
  let line: object;
  try {
    const meshes = await unpackFr3Resource(await vfs.readBytes(file));
    const slots = geometry
      ? parseXbx(meshes, await unpackFr3Resource(await vfs.readBytes(vertices)))
      : parse3dObjsXbx(meshes);
    line = describe(file, slots, geometry);
  } catch (error) {
    line = { path: file, error: error instanceof Error ? error.message : String(error) };
  }
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}
