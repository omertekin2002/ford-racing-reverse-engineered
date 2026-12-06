import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { DemoAssets, trackDirectory } from "../src/demoAssets.js";
import type { RacingLine } from "../src/formats/databases.js";
import { parse3dObjDb, parseBinInfo, type SceneDatabase, type SceneRoot } from "../src/formats/xbx.js";
import type { Vec3 } from "../src/math/mat4.js";
import { buildGroundGrid, groundSubdivisions, TrackSpatial, type SpatialSlot } from "../src/physics/trackSpatial.js";
import { NodeVfs } from "../src/vfs/nodeVfs.js";

function boundary(type: number, x: number, z: number, dx: number, dz: number, length: number): Uint8Array {
  const bytes = new Uint8Array(28);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, type, true);
  [x, z, dx, dz, length, 1 / length].forEach((f, i) => view.setFloat32(4 * (i + 1), f, true));
  return bytes;
}

test("scene walls retain high material indices and exclude telegraph links, mode records and route crossings", () => {
  const line: RacingLine = {
    version: 1, creationDate: "", timestamp: 0, sceneName: "", tolerance: 0, reverse: false,
    length: 100, edgeModifier: 1, flyingLapStartInterpolant: 0, metadata: {},
    points: [0, 100].map(z => ({
      position: [0, 0, z], width: 30, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 300,
    })),
  };
  const root: SceneRoot = {
    shapeId: 0, transforms: [], points: new Float32Array(), references: [], secondaryRecords: [],
    mode: 4, modeBoundaries: [boundary(0, 7, 0, 0, 1, 100)], cameras: [], modePairs: [],
    lodValues: new Float32Array(), declaredInlineChildren: 0, declaredChildPairs: 0, preMeshWords: new Uint32Array(),
    meshSlotId: 0, controlWords: [0, 0], meshPairs: [], children: { kind: "inline", nodes: [] },
    boundaries: [
      boundary(0, -6, 0, 0, 1, 100), boundary(3, 5, 0, 0, 1, 100),
      boundary(3, -10, 40, 1, 0, 20),
    ],
  };
  const placement: SceneRoot = {
    ...root, shapeId: 1, mode: 0, modeBoundaries: [], secondaryRecords: [new Uint8Array(32)],
    boundaries: [boundary(6, 8, 0, 0, 1, 100)],
  };
  const scene: SceneDatabase = {
    version: 18, header: new Uint32Array(), roots: [root, placement], animationGroups: [],
    boundaryGroups: [], namedRecords: [],
  };
  const boundaryTypes = ["DEFAULT", "METAL", "HEDGE", "STONE", "WOOD", "SNOW", "TELEGRAPH_LINK_TYPE_A"];
  for (const types of [boundaryTypes, undefined]) {
    const track = new TrackSpatial([], scene, line, { boundaryTypes: types });
    const contacts = (x: number, z: number) => track.queryBarrierContacts([{ center: [x, 0, z], radius: 0.2 }]);
    assert.equal(contacts(-6, 50).length, 1);
    assert.equal(contacts(5, 50).length, 1);
    assert.deepEqual(contacts(7, 50), []);
    assert.deepEqual(contacts(8, 50), []);
    assert.deepEqual(contacts(0, 40), []);
  }
});

test("each ground sub-cell lists, in the cell's order, every triangle whose point test can pass in it", () => {
  // Random ground triangles in a 64 m sector, with slivers, tiny ones and corners on cell borders, then points on and
  // a hair either side of their corners and edges.
  let seed = 7;
  const random = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
  const positions: number[] = [];
  const corner = () => {
    const snap = random() < 0.2;
    return [snap ? Math.round(random() * 4) * 16 : random() * 64, random() * 5, snap ? Math.round(random() * 4) * 16 : random() * 64];
  };
  for (let i = 0; i < 600; i++) {
    const a = corner();
    const kind = random();
    const size = kind < 0.3 ? 1e-3 : kind < 0.6 ? 40 : 6;
    const b = [a[0]! + (random() - 0.5) * size, a[1]!, a[2]! + (random() - 0.5) * size];
    // A sliver: c almost on the line a-b.
    const c = kind > 0.8
      ? [a[0]! + (b[0]! - a[0]!) * 0.5 + 1e-6 * random(), a[1]!, a[2]! + (b[2]! - a[2]!) * 0.5 + 1e-6 * random()]
      : [a[0]! + (random() - 0.5) * size, a[1]!, a[2]! + (random() - 0.5) * size];
    positions.push(...a, ...b, ...c, ...a, ...c, ...b);
  }
  const indices = Uint16Array.from({ length: positions.length / 3 }, (_, i) => i);
  const model: SpatialSlot[] = [{
    flags: 0, offsetX: 0, offsetZ: 0,
    groups: [[{ g: 0, positions: Float32Array.from(positions), indices }]],
  }];
  const grid = buildGroundGrid(model, { cellSize: 64 });
  const n = grid.subdivisions;
  assert.equal(n, groundSubdivisions(64));
  const t = grid.triangles;
  const passes = (triangle: number, x: number, z: number) => {
    const i = triangle * 12;
    const ax = t[i]!, az = t[i + 2]!, bx = t[i + 3]!, bz = t[i + 5]!, cx = t[i + 6]!, cz = t[i + 8]!;
    return !((bx - ax) * (z - az) - (bz - az) * (x - ax) > 1e-7 || (cx - bx) * (z - bz) - (cz - bz) * (x - bx) > 1e-7
      || (ax - cx) * (z - cz) - (az - cz) * (x - cx) > 1e-7);
  };
  let checked = 0, passed = 0;
  for (let k = 0; k < grid.cellX.length; k++) {
    const cell = Array.from(grid.cellTriangles.subarray(grid.cellStart[k]!, grid.cellStart[k + 1]!));
    for (let q = k * n * n; q < (k + 1) * n * n; q++) {
      // Each sub-cell list is a subsequence of its cell's list.
      const sub = Array.from(grid.subTriangles.subarray(grid.subStart[q]!, grid.subStart[q + 1]!));
      let at = 0;
      for (const triangle of sub) {
        while (at < cell.length && cell[at] !== triangle) at++;
        assert.ok(at++ < cell.length, `sub-cell ${q} is not in its cell's order`);
      }
    }
    const originX = grid.cellX[k]! * 64, originZ = grid.cellZ[k]! * 64;
    for (const triangle of cell) {
      const i = triangle * 12;
      for (let e = 0; e < 3; e++) {
        const ax = t[i + e * 3]!, az = t[i + e * 3 + 2]!, bx = t[i + (e + 1) % 3 * 3]!, bz = t[i + (e + 1) % 3 * 3 + 2]!;
        const length = Math.hypot(bx - ax, bz - az) || 1;
        for (const along of [0, 0.5, random()]) {
          for (const off of [0, 1e-9, -1e-9, 1e-8, 1e-7, 2e-7, -1e-6, 1e-4]) {
            const x = ax + (bx - ax) * along + (bz - az) / length * off, z = az + (bz - az) * along - (bx - ax) / length * off;
            if (Math.floor(x / 64) !== grid.cellX[k] || Math.floor(z / 64) !== grid.cellZ[k]) continue;
            checked++;
            const sx = Math.min(n - 1, Math.max(0, Math.floor((x - originX) * n / 64)));
            const sz = Math.min(n - 1, Math.max(0, Math.floor((z - originZ) * n / 64)));
            const q = k * n * n + sx * n + sz;
            const sub = grid.subTriangles.subarray(grid.subStart[q]!, grid.subStart[q + 1]!);
            for (const other of cell) {
              if (!passes(other, x, z)) continue;
              passed++;
              assert.ok(sub.includes(other), `triangle ${other} passes at (${x}, ${z}) but is not in sub-cell ${q}`);
            }
          }
        }
      }
    }
  }
  assert.ok(checked > 10000 && passed > checked, `${checked} points, ${passed} passing triangles`);
  // A query through the sub-cells finds the same ground as one that scans whole cells.
  const line: RacingLine = {
    version: 1, creationDate: "", timestamp: 0, sceneName: "", tolerance: 0, reverse: false,
    length: 64, edgeModifier: 1, flyingLapStartInterpolant: 0, metadata: {},
    points: [0, 64].map(z => ({ position: [32, 0, z], width: 30, forward: [0, 0, 1], lateral: [1, 0, 0], offset: 0, curvatureRadius: 300 })),
  };
  const whole = { ...grid, subdivisions: 1, subStart: grid.cellStart, subTriangles: grid.cellTriangles };
  const fine = new TrackSpatial(grid, undefined, line), coarse = new TrackSpatial(whole, undefined, line);
  const hit = () => ({ hit: false, height: 0, normal: [0, 1, 0] as Vec3, surfaceName: "", surface: undefined });
  for (let i = 0; i < 20000; i++) {
    const x = random() * 64, y = random() * 6 - 0.5, z = random() * 64;
    assert.deepEqual(fine.queryGroundInto(x, y, z, hit()), coarse.queryGroundInto(x, y, z, hit()));
    assert.deepEqual(fine.queryGroundBelowInto(x, y, z, hit()), coarse.queryGroundBelowInto(x, y, z, hit()));
  }
});

const game = fileURLToPath(new URL("../../game", import.meta.url));

test("no physical scene wall crosses the authored racing line on any installed track",
  { skip: !existsSync(game) }, async () => {
    const vfs = await NodeVfs.open(game);
    const assets = await DemoAssets.load(vfs);
    assert.equal(assets.installedTracks.length, 125);
    const crossingTracks: string[] = [];
    for (const { id } of assets.installedTracks) {
      const { racingLine } = await assets.loadTrackData(id);
      const dir = trackDirectory(id);
      const [info, db] = await Promise.all([vfs.readUnpacked(`${dir}/bininfo.bin`), vfs.readUnpacked(`${dir}/3dobjdb.bin`)]);
      const scene = parse3dObjDb(db, parseBinInfo(info));
      const track = new TrackSpatial([], scene, racingLine);
      let checked = 0;
      for (const root of scene.roots) {
        for (const raw of root.boundaries) {
          const data = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
          const x = data.getFloat32(4, true), z = data.getFloat32(8, true);
          const length = data.getFloat32(20, true);
          const dx = data.getFloat32(12, true) * length, dz = data.getFloat32(16, true) * length;
          const left = Math.min(x, x + dx), right = Math.max(x, x + dx);
          const near = Math.min(z, z + dz), far = Math.max(z, z + dz);
          for (const [i, { position: [ax, ay, az] }] of racingLine.points.entries()) {
            const [bx, by, bz] = racingLine.points[(i + 1) % racingLine.points.length]!.position;
            if (Math.max(ax, bx) < left || Math.min(ax, bx) > right ||
                Math.max(az, bz) < near || Math.min(az, bz) > far) continue;
            // Solve the 2D segment intersection with each authored route chord.
            const rx = bx - ax, rz = bz - az;
            const determinant = dx * rz - dz * rx;
            const wallFraction = ((ax - x) * rz - (az - z) * rx) / determinant;
            const routeFraction = ((ax - x) * dz - (az - z) * dx) / determinant;
            if (!(wallFraction > 0 && wallFraction < 1 && routeFraction > 0 && routeFraction < 1)) continue;
            const center: Vec3 = [x + dx * wallFraction, ay + (by - ay) * routeFraction, z + dz * wallFraction];
            assert.deepEqual(track.queryBarrierContacts([{ center, radius: 1e-4 }]), [], `${id} route segment ${i}`);
            checked++;
          }
        }
      }
      if (checked) crossingTracks.push(id);
    }
    for (const id of ["DTOWN3F", "SANTA1F", "BEACH2R", "NTOWN3F", "ENGBF"]) {
      assert.ok(crossingTracks.includes(id), `${id} must exercise the crossing regression`);
    }
  });

test("queryProgress writes the same progress into a reused object as it returns fresh",
  { skip: !existsSync(game) }, async () => {
    const vfs = await NodeVfs.open(game);
    const assets = await DemoAssets.load(vfs);
    for (const id of ["TMONZA", "ICEAF", "DTOWN1F"]) {
      const { racingLine } = await assets.loadTrackData(id);
      const track = new TrackSpatial([], undefined, racingLine);
      const reused = track.queryProgress(0, 0);
      const firstPoint = reused.point;
      const points = racingLine.points;
      for (let i = 0; i < points.length; i += 7) {
        const [x, , z] = points[i]!.position;
        for (const [ox, oz] of [[0, 0], [3.5, -2], [-11, 6]] as const) {
          const fresh = track.queryProgress(x + ox, z + oz, i);
          assert.equal(track.queryProgress(x + ox, z + oz, i, reused), reused);
          assert.deepEqual({ ...reused }, { ...fresh }, `${id} point ${i} offset ${ox},${oz}`);
          // Fresh results never share vectors with each other or with a reused one.
          assert.notEqual(fresh.point, track.queryProgress(x + ox, z + oz, i).point);
        }
      }
      assert.equal(reused.point, firstPoint, "the reused object keeps its own vectors");
    }
  });
