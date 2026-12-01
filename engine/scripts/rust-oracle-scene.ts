// Writes what the TypeScript engine parses from every bininfo.BIN/3dobjdb.BIN pair, one JSON line per bundle
// directory, for the Rust fr3-formats corpus test (rust/crates/fr3-formats/tests/corpus.rs) to compare against.
//
//   npx --prefix engine tsx engine/scripts/rust-oracle-scene.ts [game-dir] > oracle-scene.jsonl
//
// Each line is {path, bininfo, scene}, or {path, error} when unpacking or parsing either file fails. path is the
// bundle directory. 3dobjdb.BIN is parsed with its bininfo.BIN, as demoAssets.ts does.
//
// bininfo maps each of the 11 table names to {count, sha256}, the SHA-256 of the table's strings joined with NUL.
// scene is {version, header, roots, animationGroups, animationSha256, boundaryGroups, boundarySha256, namedRecords,
// namedRecordsSha256}. A root is {shapeId, mode, cameraControl (null without mode bit 2), declaredInlineChildren,
// declaredChildPairs, meshSlotId, controlWords, a count and SHA-256 for each array (transforms, boundaries,
// points, references, secondaryRecords, modeBoundaries, cameras, modePairs, lodValues, preMeshWords, meshPairs),
// children}; children is {kind: "indirect", references} or {kind: "inline", count, sha256}. Every SHA-256 hashes
// little-endian bytes in file order: words as u32, floats as their f32 bits, raw records as they are, and each
// nested list as its u32 length followed by its items, recursively for inline children and cameras. The exact
// layout of each hash is in the code below and in the corpus test, which must agree with it.
// The game directory defaults to the repo's game/.

import { createHash, type Hash } from "node:crypto";
import { once } from "node:events";
import path from "node:path";
import { fileURLToPath } from "node:url";

import {
  binInfoTableNames, parse3dObjDb, parseBinInfo,
  type BinInfo, type SceneCamera, type SceneChild, type SceneDatabase, type SceneRoot,
} from "../src/formats/xbx.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";
import { unpackFr3Resource } from "../src/vfs/zlib.js";

const root = process.argv[2] ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../game");
const vfs = await NodeVfs.open(root);

const bytesOf = (array: ArrayBufferView): Uint8Array => new Uint8Array(array.buffer, array.byteOffset, array.byteLength);

class Digest {
  private readonly hash: Hash = createHash("sha256");
  u32(...values: number[]): this { this.hash.update(bytesOf(Uint32Array.from(values))); return this; }
  bytes(...arrays: ArrayBufferView[]): this { for (const array of arrays) this.hash.update(bytesOf(array)); return this; }
  pairs(pairs: readonly (readonly [number, number])[]): this { return this.u32(...pairs.flat()); }
  hex(): string { return this.hash.digest("hex"); }
}

const sha256 = (array: ArrayBufferView): string => new Digest().bytes(array).hex();
const recordsSha256 = (records: readonly Uint8Array[]): string => {
  const digest = new Digest();
  for (const record of records) digest.bytes(record);
  return digest.hex();
};
const pairsSha256 = (pairs: readonly (readonly [number, number])[]): string => new Digest().pairs(pairs).hex();

function hashChild(digest: Digest, child: SceneChild): void {
  digest.u32(child.meshSlotId, child.flags).bytes(child.transform);
  digest.u32(child.pairs.length).pairs(child.pairs);
  digest.u32(child.children.length);
  for (const nested of child.children) hashChild(digest, nested);
}

function hashCamera(digest: Digest, camera: SceneCamera): void {
  digest.bytes(camera.raw).u32(camera.children.length);
  for (const nested of camera.children) hashCamera(digest, nested);
}

function describeRoot(sceneRoot: SceneRoot): object {
  const transforms = new Digest();
  for (const transform of sceneRoot.transforms) transforms.bytes(transform.first, transform.second, transform.words);
  const cameras = new Digest();
  for (const camera of sceneRoot.cameras) hashCamera(cameras, camera);
  let children: object;
  if (sceneRoot.children.kind === "indirect") {
    children = { kind: "indirect", references: [...sceneRoot.children.references] };
  } else {
    const inline = new Digest();
    for (const child of sceneRoot.children.nodes) hashChild(inline, child);
    children = { kind: "inline", count: sceneRoot.children.nodes.length, sha256: inline.hex() };
  }
  return {
    shapeId: sceneRoot.shapeId,
    mode: sceneRoot.mode,
    cameraControl: sceneRoot.cameraControl ?? null,
    declaredInlineChildren: sceneRoot.declaredInlineChildren,
    declaredChildPairs: sceneRoot.declaredChildPairs,
    meshSlotId: sceneRoot.meshSlotId,
    controlWords: sceneRoot.controlWords,
    transforms: sceneRoot.transforms.length,
    transformsSha256: transforms.hex(),
    boundaries: sceneRoot.boundaries.length,
    boundariesSha256: recordsSha256(sceneRoot.boundaries),
    points: sceneRoot.points.length,
    pointsSha256: sha256(sceneRoot.points),
    references: sceneRoot.references.length,
    referencesSha256: pairsSha256(sceneRoot.references),
    secondaryRecords: sceneRoot.secondaryRecords.length,
    secondaryRecordsSha256: recordsSha256(sceneRoot.secondaryRecords),
    modeBoundaries: sceneRoot.modeBoundaries.length,
    modeBoundariesSha256: recordsSha256(sceneRoot.modeBoundaries),
    cameras: sceneRoot.cameras.length,
    camerasSha256: cameras.hex(),
    modePairs: sceneRoot.modePairs.length,
    modePairsSha256: pairsSha256(sceneRoot.modePairs),
    lodValues: sceneRoot.lodValues.length,
    lodValuesSha256: sha256(sceneRoot.lodValues),
    preMeshWords: sceneRoot.preMeshWords.length,
    preMeshWordsSha256: sha256(sceneRoot.preMeshWords),
    meshPairs: sceneRoot.meshPairs.length,
    meshPairsSha256: pairsSha256(sceneRoot.meshPairs),
    children,
  };
}

function describeScene(scene: SceneDatabase): object {
  const animation = new Digest();
  for (const group of scene.animationGroups) {
    animation.u32(group.length);
    for (const band of group) {
      animation.bytes(Uint8Array.of(band.option0, band.option1)).u32(band.ranges.length);
      for (const range of band.ranges) animation.bytes(range.values).u32(...range.trailingWords);
    }
  }
  const boundary = new Digest();
  for (const group of scene.boundaryGroups) {
    boundary.u32(group.length);
    for (const entry of group) boundary.bytes(entry.points).u32(entry.lastWord);
  }
  const named = new Digest();
  for (const record of scene.namedRecords) {
    const name = new TextEncoder().encode(record.name);
    named.u32(record.identifier, record.flags, record.nameBytes.length).bytes(record.nameBytes);
    named.u32(name.length).bytes(name, record.fields);
  }
  return {
    version: scene.version,
    header: [...scene.header],
    roots: scene.roots.map(describeRoot),
    animationGroups: scene.animationGroups.length,
    animationSha256: animation.hex(),
    boundaryGroups: scene.boundaryGroups.length,
    boundarySha256: boundary.hex(),
    namedRecords: scene.namedRecords.length,
    namedRecordsSha256: named.hex(),
  };
}

function describeBinInfo(binInfo: BinInfo): object {
  return Object.fromEntries(binInfoTableNames.map(name => [name, {
    count: binInfo[name].length,
    sha256: createHash("sha256").update(binInfo[name].join("\0"), "utf8").digest("hex"),
  }]));
}

const files = vfs.list();
for (const file of files.filter(name => name.endsWith("/bininfo.bin"))) {
  const dir = file.slice(0, -"/bininfo.bin".length);
  const sceneFile = `${dir}/3dobjdb.bin`;
  if (!vfs.has(sceneFile)) continue;
  let line: object;
  try {
    const binInfo = parseBinInfo(await unpackFr3Resource(await vfs.readBytes(file)));
    const scene = parse3dObjDb(await unpackFr3Resource(await vfs.readBytes(sceneFile)), binInfo);
    line = { path: dir, bininfo: describeBinInfo(binInfo), scene: describeScene(scene) };
  } catch (error) {
    line = { path: dir, error: error instanceof Error ? error.message : String(error) };
  }
  if (!process.stdout.write(`${JSON.stringify(line)}\n`)) await once(process.stdout, "drain");
}
