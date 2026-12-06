import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { deserialize, serialize } from "node:v8";

import { parseRacingLine } from "../src/formats/databases.js";
import { parseTexturesDxt } from "../src/formats/dxt.js";
import { parse3dObjDb, parseBinInfo, parseXbx } from "../src/formats/xbx.js";
import { spatialSourceModel, TrackSpatial } from "../src/physics/trackSpatial.js";
import { compileModelGeometry } from "../src/render/sceneRenderer.js";
import { TrackCompiler } from "../src/render/trackCompiler.js";
import { compiledTrackTransfers, compileTrack, textureNames } from "../src/render/trackGeometry.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

const demoPath = fileURLToPath(new URL("../../game", import.meta.url));

// The geometry worker's result, sent back with postMessage (structured clone, as v8.serialize writes it), is the
// geometry and collision grid the main thread builds from the whole parsed track.
for (const trackId of ["ENGAF", "DTOWN1F"]) {
  test(`${trackId}: the worker's compiled track equals the main thread's, after a structured clone`, { skip: !existsSync(demoPath) }, async () => {
    const vfs = await NodeVfs.open(demoPath);
    const read = (file: string) => vfs.readUnpacked(`3DDATA/TRACKS/${trackId}/${file}`);
    const [objects, vertices, texturesDxt, info, sceneDb] = await Promise.all(
      ["3dobjs.xbx", "3dobjsp.xbx", "textures.dxt", "bininfo.bin", "3dobjdb.bin"].map(read),
    ) as [Uint8Array, Uint8Array, Uint8Array, Uint8Array, Uint8Array];
    const textures = parseTexturesDxt(texturesDxt);
    const names = parseBinInfo(info);
    const xbx = parseXbx(objects, vertices);
    const scene = parse3dObjDb(sceneDb, names);
    const expected = compileModelGeometry(xbx, textures, names, scene, { mergeStatic: true });

    const compiled = compileTrack({ objects, vertices, info, scene: sceneDb }, textureNames(textures));
    const transfers = compiledTrackTransfers(compiled);
    assert.ok(transfers.length >= 4, "vertex and index buffers are handed over");
    const received = deserialize(serialize(compiled)) as typeof compiled;
    assert.deepStrictEqual(received.geometry, expected);

    // No worker under Node: the compiler compiles on this thread, to the same result.
    assert.deepStrictEqual((await new TrackCompiler().compile({ objects, vertices, info, scene: sceneDb }, textures)).geometry, expected);

    const line = parseRacingLine(readFileSync(`${demoPath}/DATA/ASCII/TRACKS/${trackId}.DAT`, "utf8"));
    const full = new TrackSpatial(xbx, scene, line);
    const trimmed = new TrackSpatial(received.spatial, scene, line);
    assert.deepStrictEqual(trimmed, full);
    assert.deepStrictEqual(spatialSourceModel(received.spatial), received.spatial, "trimming is idempotent");
  });
}
