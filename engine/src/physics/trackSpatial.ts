import type { Database, RacingLine, SurfaceRecord } from "../formats/databases";
import type { MeshPartGeometry, MeshSlot, SceneDatabase } from "../formats/xbx";
import { clamp, lerp, type Vec3 } from "../math/mat4";
import { hypot2, hypot3 } from "../math/hypot";

export type XbxModel = readonly MeshSlot<MeshPartGeometry>[];

/** The part fields the collision grid reads: its ground flag, world-space positions and triangle indices. */
export type SpatialPart = Pick<MeshPartGeometry, "g" | "positions" | "indices">;
/** The slot fields the collision grid reads. A parsed {@link XbxModel} slot is one. */
export interface SpatialSlot {
  readonly flags: number;
  readonly offsetX: number;
  readonly offsetZ: number;
  readonly groups: readonly (readonly SpatialPart[])[];
}

/**
 * The ground triangles of a track's collision grid, in typed arrays a worker can hand over without a copy (see
 * {@link buildGroundGrid}). Triangle `i`'s corners A, B, C and unit normal are `triangles[i * 12 .. i * 12 + 12]`; its
 * surface is `surfaceNames[surfaces[i]]`, where `undefined` is the track's default surface. Cell `k` lists the triangles
 * `cellTriangles[cellStart[k] .. cellStart[k + 1]]`, in the order they were added, and covers the cell
 * (`cellX[k]`, `cellZ[k]`) of size `cellSize`. `oversized` lists the triangles too large to index, which every query scans.
 */
export interface GroundGridData {
  readonly cellSize: number;
  readonly triangles: Float64Array;
  readonly surfaces: Uint16Array;
  readonly surfaceNames: readonly (string | undefined)[];
  readonly cellX: Float64Array;
  readonly cellZ: Float64Array;
  readonly cellStart: Uint32Array;
  readonly cellTriangles: Uint32Array;
  readonly oversized: Uint32Array;
  /**
   * Each cell split into `subdivisions` × `subdivisions` squares (X-major within a cell). Square `s` of cell `k` lists
   * `subTriangles[subStart[q] .. subStart[q + 1]]`, `q = k * subdivisions² + s`: the triangles of the cell's list whose
   * point-in-triangle test can pass anywhere in the square, in the cell's order (see {@link buildGroundGrid}).
   */
  readonly subdivisions: number;
  readonly subStart: Uint32Array;
  readonly subTriangles: Uint32Array;
}

/** The buffers of a {@link GroundGridData}, to transfer it to another thread. */
export function groundGridTransfers(grid: GroundGridData): ArrayBuffer[] {
  const views = [
    grid.triangles, grid.surfaces, grid.cellX, grid.cellZ, grid.cellStart, grid.cellTriangles, grid.oversized,
    grid.subStart, grid.subTriangles,
  ];
  return [...new Set(views.flatMap(view => view.buffer instanceof ArrayBuffer ? [view.buffer] : []))];
}

export interface GroundGridOptions {
  cellSize?: number;
  slotOffsetsApplied?: boolean;
  /** A part's surface name; `undefined` (and no function) is the track's default surface. */
  surfaceNameForPart?: (part: SpatialPart, slot: SpatialSlot) => string | undefined;
}

/** The cell size of a track's grids: its authored sector spacing (the distinct X/Z offsets of its cut-up meshes), else 64. */
export function trackCellSize(model: readonly SpatialSlot[], override?: number): number {
  const spacing = (axis: "offsetX" | "offsetZ") => {
    const values = [...new Set(model.filter(slot => slot.flags & 0x80).map(slot => slot[axis]))].sort((a, b) => a - b);
    return values.slice(1).reduce((min, value, i) => Math.min(min, value - values[i]!), Infinity);
  };
  const authored = Math.min(spacing("offsetX"), spacing("offsetZ"));
  const cellSize = override ?? (Number.isFinite(authored) && authored >= 1 ? authored : 64);
  if (!Number.isFinite(cellSize) || cellSize <= 0) throw new RangeError("Invalid track cell size");
  return cellSize;
}

/** A growable typed array of float64 or uint32 values. */
class Growable<T extends Float64Array | Uint32Array> {
  length = 0;
  constructor(private data: T, private readonly create: (length: number) => T) {}
  push(value: number): void {
    if (this.length === this.data.length) {
      const grown = this.create(this.data.length * 2);
      grown.set(this.data);
      this.data = grown;
    }
    this.data[this.length++] = value;
  }
  finish(): T {
    return this.data.slice(0, this.length) as T;
  }
}

/**
 * The ground triangles of `model` (its sector slots, else every slot; only its ground-tagged parts when any are tagged):
 * the upward-facing ones, each listed in every grid cell its XZ bounds touch. Runs in the geometry worker for a track
 * being loaded, and in {@link TrackSpatial} when it is given meshes.
 */
export function buildGroundGrid(model: readonly SpatialSlot[], options: GroundGridOptions = {}): GroundGridData {
  const cellSize = trackCellSize(model, options.cellSize);
  const triangles = new Growable(new Float64Array(12 * 1024), length => new Float64Array(length));
  const surfaces: number[] = [];
  const surfaceNames: (string | undefined)[] = [undefined];
  const surfaceIndex = new Map<string | undefined, number>([[undefined, 0]]);
  const cells = new Map<number, Map<number, number[]>>();
  const cellOrder: [number, number, number[]][] = [];
  const oversized: number[] = [];
  const insert = (minX: number, minZ: number, maxX: number, maxZ: number, triangle: number) => {
    // As Grid.insert.
    const left = Math.floor(minX / cellSize), near = Math.floor(minZ / cellSize);
    const right = Math.floor(maxX / cellSize), far = Math.floor(maxZ / cellSize);
    if (!(Number.isSafeInteger(left) && Number.isSafeInteger(near) && Number.isSafeInteger(right) && Number.isSafeInteger(far))
      || (right - left + 1) * (far - near + 1) > 1024) {
      oversized.push(triangle);
      return;
    }
    for (let x = left; x <= right; x++) {
      let column = cells.get(x);
      if (!column) cells.set(x, column = new Map());
      for (let z = near; z <= far; z++) {
        const cell = column.get(z);
        if (cell) {
          cell.push(triangle);
        } else {
          const created = [triangle];
          column.set(z, created);
          cellOrder.push([x, z, created]);
        }
      }
    }
  };

  // Sector vertices from parseXbx are in world space. Other scene meshes are
  // local props and can overlap the track origin before scene placement.
  const sectorSlots = model.filter(slot => slot.flags & 0x80);
  const slots = sectorSlots.length ? sectorSlots : model;
  const taggedGround = slots.some(slot => slot.groups.some(group => group.some(part => part.g & 2)));
  let count = 0;
  for (const slot of slots) {
    const x = options.slotOffsetsApplied === false && (slot.flags & 0x80) ? slot.offsetX : 0;
    const z = options.slotOffsetsApplied === false && (slot.flags & 0x80) ? slot.offsetZ : 0;
    for (const group of slot.groups) {
      for (const part of group) {
        if (taggedGround && !(part.g & 2)) continue;
        const surfaceName = options.surfaceNameForPart?.(part, slot);
        let surface = surfaceIndex.get(surfaceName);
        if (surface === undefined) {
          surfaceIndex.set(surfaceName, surface = surfaceNames.length);
          surfaceNames.push(surfaceName);
        }
        const { positions, indices } = part;
        for (let i = 0; i + 2 < indices.length; i += 3) {
          const ia = indices[i]! * 3, ib = indices[i + 1]! * 3, ic = indices[i + 2]! * 3;
          const ax = positions[ia]! + x, ay = positions[ia + 1]!, az = positions[ia + 2]! + z;
          const bx = positions[ib]! + x, by = positions[ib + 1]!, bz = positions[ib + 2]! + z;
          const cx = positions[ic]! + x, cy = positions[ic + 1]!, cz = positions[ic + 2]! + z;
          const abx = bx - ax, aby = by - ay, abz = bz - az;
          const acx = cx - ax, acy = cy - ay, acz = cz - az;
          const ny = abz * acx - abx * acz;
          if (!(ny > 1e-8) || !Number.isFinite(aby + acy + ny)) continue;
          const normal = unit(aby * acz - abz * acy, ny, abx * acy - aby * acx);
          if (normal[1] < 0.05) continue;
          triangles.push(ax); triangles.push(ay); triangles.push(az);
          triangles.push(bx); triangles.push(by); triangles.push(bz);
          triangles.push(cx); triangles.push(cy); triangles.push(cz);
          triangles.push(normal[0]); triangles.push(normal[1]); triangles.push(normal[2]);
          surfaces.push(surface);
          insert(Math.min(ax, bx, cx), Math.min(az, bz, cz), Math.max(ax, bx, cx), Math.max(az, bz, cz), count++);
        }
      }
    }
  }

  const cellX = new Float64Array(cellOrder.length);
  const cellZ = new Float64Array(cellOrder.length);
  const cellStart = new Uint32Array(cellOrder.length + 1);
  let listed = 0;
  for (const [, , list] of cellOrder) listed += list.length;
  const cellTriangles = new Uint32Array(listed);
  listed = 0;
  cellOrder.forEach(([x, z, list], k) => {
    cellX[k] = x;
    cellZ[k] = z;
    cellStart[k] = listed;
    cellTriangles.set(list, listed);
    listed += list.length;
  });
  cellStart[cellOrder.length] = listed;
  const triangleData = triangles.finish();
  const subdivisions = groundSubdivisions(cellSize);
  const { subStart, subTriangles } = buildSubCells(
    triangleData, cellSize, subdivisions, cellX, cellZ, cellStart, cellTriangles);
  return {
    cellSize, triangles: triangleData, surfaces: Uint16Array.from(surfaces), surfaceNames,
    cellX, cellZ, cellStart, cellTriangles, oversized: Uint32Array.from(oversized), subdivisions, subStart, subTriangles,
  };
}

/** Sub-cells per cell side: about 4 m squares (16 for the usual 64 m sectors), at most 32. */
export function groundSubdivisions(cellSize: number): number {
  return Math.max(1, Math.min(32, Math.round(cellSize / 4)));
}

/**
 * The XZ bounds `[minX, minZ, maxX, maxZ]` of every point where a ground query's point-in-triangle test can pass for
 * triangle `i` (corners at `t[i * 12 ..]`), with room to spare.
 *
 * The query keeps a triangle when each of its three edge functions `e(p)` (twice the signed area of the edge and p, as
 * the scan computes them) is at most 1e-7. The three sum to `-d`, twice the triangle's area, wherever p is, so with
 * barycentric weights `-e / d` the test passes exactly where every weight is at least `-1e-7 / d`: the triangle scaled
 * about its centroid by `1 + 3e-7 / d`. The scan's rounding moves an edge function by under 1e-11 times its edge
 * length per metre of coordinate; `slack` allows a hundred times that, and the bounds grow by another millimetre for
 * the rounding of the bounds and of the query's own sub-cell. A triangle with no area in this arithmetic gets no bounds
 * (`NaN`), so every sub-cell of its cells lists it.
 */
function triangleQueryBounds(t: Float64Array, i: number, out: Float64Array): void {
  const ax = t[i]!, az = t[i + 2]!, bx = t[i + 3]!, bz = t[i + 5]!, cx = t[i + 6]!, cz = t[i + 8]!;
  const d = (cz - bz) * (ax - bx) - (cx - bx) * (az - bz);
  const reach = Math.max(Math.abs(ax), Math.abs(az), Math.abs(bx), Math.abs(bz), Math.abs(cx), Math.abs(cz), 1);
  const longest = Math.max(hypot2(bx - ax, bz - az), hypot2(cx - bx, cz - bz), hypot2(ax - cx, az - cz));
  const slack = 1e-9 * longest * reach;
  const scale = 1 + 3 * (1e-7 + slack) / d;
  if (!(d > 0) || !Number.isFinite(scale) || scale > 1e6) {
    out.fill(NaN);
    return;
  }
  const gx = (ax + bx + cx) / 3, gz = (az + bz + cz) / 3;
  const pad = 1e-3;
  out[0] = gx + scale * (Math.min(ax, bx, cx) - gx) - pad;
  out[1] = gz + scale * (Math.min(az, bz, cz) - gz) - pad;
  out[2] = gx + scale * (Math.max(ax, bx, cx) - gx) + pad;
  out[3] = gz + scale * (Math.max(az, bz, cz) - gz) + pad;
}

/** The sub-cell index (0 .. n - 1) along one axis of the cell starting at `origin`, for coordinate `value`. */
function subIndex(value: number, origin: number, inverseWidth: number, n: number): number {
  const index = Math.floor((value - origin) * inverseWidth);
  return index < 0 ? 0 : index >= n ? n - 1 : index;
}

/** The sub-cell lists of {@link GroundGridData}: each cell's triangles split by {@link triangleQueryBounds}, in order. */
function buildSubCells(
  t: Float64Array, cellSize: number, n: number, cellX: Float64Array, cellZ: Float64Array, cellStart: Uint32Array,
  cellTriangles: Uint32Array,
): { subStart: Uint32Array; subTriangles: Uint32Array } {
  const cells = cellX.length, perCell = n * n;
  const inverseWidth = n / cellSize;
  // Each listed triangle's sub-cell range in its cell: [left, near, right, far].
  const ranges = new Uint8Array(cellTriangles.length * 4);
  const bounds = new Float64Array(4);
  const counts = new Uint32Array(cells * perCell + 1);
  for (let k = 0; k < cells; k++) {
    const originX = cellX[k]! * cellSize, originZ = cellZ[k]! * cellSize;
    for (let j = cellStart[k]!; j < cellStart[k + 1]!; j++) {
      triangleQueryBounds(t, cellTriangles[j]! * 12, bounds);
      const whole = Number.isNaN(bounds[0]!);
      const left = whole ? 0 : subIndex(bounds[0]!, originX, inverseWidth, n);
      const near = whole ? 0 : subIndex(bounds[1]!, originZ, inverseWidth, n);
      const right = whole ? n - 1 : subIndex(bounds[2]!, originX, inverseWidth, n);
      const far = whole ? n - 1 : subIndex(bounds[3]!, originZ, inverseWidth, n);
      ranges[j * 4] = left; ranges[j * 4 + 1] = near; ranges[j * 4 + 2] = right; ranges[j * 4 + 3] = far;
      for (let sx = left; sx <= right; sx++) {
        for (let sz = near; sz <= far; sz++) counts[k * perCell + sx * n + sz]!++;
      }
    }
  }
  const subStart = new Uint32Array(cells * perCell + 1);
  for (let q = 0; q < cells * perCell; q++) subStart[q + 1] = subStart[q]! + counts[q]!;
  const subTriangles = new Uint32Array(subStart[cells * perCell]!);
  const next = subStart.slice(0, cells * perCell);
  for (let k = 0; k < cells; k++) {
    for (let j = cellStart[k]!; j < cellStart[k + 1]!; j++) {
      const triangle = cellTriangles[j]!;
      for (let sx = ranges[j * 4]!; sx <= ranges[j * 4 + 2]!; sx++) {
        for (let sz = ranges[j * 4 + 1]!; sz <= ranges[j * 4 + 3]!; sz++) subTriangles[next[k * perCell + sx * n + sz]!++] = triangle;
      }
    }
  }
  return { subStart, subTriangles };
}

/**
 * Looks up the cells of a {@link GroundGridData}: a dense table over the cells' bounding rectangle (a `Map` per column
 * when that rectangle is huge), then the sub-cell of the point in its cell.
 */
class GroundGrid {
  readonly triangles: Float64Array;
  readonly subTriangles: Uint32Array;
  readonly oversized: Uint32Array;
  private readonly subStart: Uint32Array;
  private readonly size: number;
  private readonly n: number;
  private readonly inverseWidth: number;
  /** Each cell's X and Z origin. */
  private readonly originX: Float64Array;
  private readonly originZ: Float64Array;
  /** Cell index + 1 (0: none) at `(x - left) * depth + (z - near)`, when the table is dense. */
  private readonly table: Int32Array | undefined;
  private readonly left: number;
  private readonly near: number;
  private readonly width: number;
  private readonly depth: number;
  /** Cell index by X index, then by Z index, when the table is not dense. */
  private readonly cells = new Map<number, Map<number, number>>();
  /** The sub-cell list `[from, to)` of the last {@link find}. */
  from = 0;
  to = 0;

  constructor(data: GroundGridData) {
    this.triangles = data.triangles;
    this.subTriangles = data.subTriangles;
    this.oversized = data.oversized;
    this.subStart = data.subStart;
    this.size = data.cellSize;
    this.n = data.subdivisions;
    this.inverseWidth = data.subdivisions / data.cellSize;
    const count = data.cellX.length;
    this.originX = new Float64Array(count);
    this.originZ = new Float64Array(count);
    let left = Infinity, near = Infinity, right = -Infinity, far = -Infinity;
    for (let k = 0; k < count; k++) {
      const x = data.cellX[k]!, z = data.cellZ[k]!;
      this.originX[k] = x * this.size;
      this.originZ[k] = z * this.size;
      left = Math.min(left, x); near = Math.min(near, z); right = Math.max(right, x); far = Math.max(far, z);
    }
    const width = count ? right - left + 1 : 0, depth = count ? far - near + 1 : 0;
    this.left = left;
    this.near = near;
    this.width = width;
    this.depth = depth;
    if (count && width * depth <= Math.max(1 << 16, count * 16)) {
      const table = new Int32Array(width * depth);
      for (let k = 0; k < count; k++) table[(data.cellX[k]! - left) * depth + (data.cellZ[k]! - near)] = k + 1;
      this.table = table;
    } else {
      for (let k = 0; k < count; k++) {
        const x = data.cellX[k]!;
        let column = this.cells.get(x);
        if (!column) this.cells.set(x, column = new Map());
        column.set(data.cellZ[k]!, k);
      }
    }
  }

  /** The cell containing (x, z), or -1 when no triangle touches it. */
  cell(x: number, z: number): number {
    const cx = Math.floor(x / this.size), cz = Math.floor(z / this.size);
    const table = this.table;
    if (table) {
      const i = cx - this.left, j = cz - this.near;
      return i >= 0 && i < this.width && j >= 0 && j < this.depth ? table[i * this.depth + j]! - 1 : -1;
    }
    return this.cells.get(cx)?.get(cz) ?? -1;
  }

  /**
   * Sets [`from`, `to`) to the `subTriangles` that can hold (x, z): the sub-cell of (x, z) in the cell containing it
   * (an empty range when there is none). They are, in order, every triangle of that cell's list whose test can pass.
   */
  find(x: number, z: number): void {
    const cell = this.cell(x, z);
    if (cell < 0) {
      this.from = this.to = 0;
      return;
    }
    const n = this.n;
    const q = cell * n * n + subIndex(x, this.originX[cell]!, this.inverseWidth, n) * n
      + subIndex(z, this.originZ[cell]!, this.inverseWidth, n);
    this.from = this.subStart[q]!;
    this.to = this.subStart[q + 1]!;
  }
}

export interface WorldSphere {
  center: Readonly<Vec3>;
  radius: number;
}

export interface GroundHit {
  hit: boolean;
  height: number;
  normal: Vec3;
  surfaceName: string;
  surface: SurfaceRecord | undefined;
}

export interface TrackProgress {
  interpolant: number;
  segmentIndex: number;
  distanceAlongTrack: number;
  lateralOffset: number;
  halfWidth: number;
  point: Vec3;
  forward: Vec3;
  right: Vec3;
  curvatureRadius: number;
}

export interface BarrierContact {
  sphereIndex: number;
  point: Vec3;
  /** Points into the permitted side of the boundary. */
  normal: Vec3;
  penetration: number;
}

export interface TrackSpatialOptions {
  surfaces?: Database<SurfaceRecord>;
  defaultSurfaceName?: string;
  /** Optional material join for track bundles that carry an external slot-to-surface table. */
  surfaceNameForPart?: (part: SpatialPart, slot: SpatialSlot) => string | undefined;
  cellSize?: number;
  /** parseXbx applies the serialized X/Z sector offsets by default. */
  slotOffsetsApplied?: boolean;
  /** Corridor width override, in world units added to either side. */
  corridorMargin?: number;
  /** Boundary type table from the scene's BININFO, indexed by each root boundary's first word. */
  boundaryTypes?: readonly string[];
}

type Segment = { x: number; z: number; dx: number; dz: number; length: number; nx: number; nz: number };

class Grid<T> {
  /** Cells by X index, then by Z index (numeric keys, so a lookup builds no string). */
  private readonly cells = new Map<number, Map<number, T[]>>();
  /** Every cell in creation order: the order `near` walks when its window is unbounded. */
  private readonly allCells: T[][] = [];
  /** Values whose bounds span too many cells to index; every query lists them. */
  readonly oversized: T[] = [];
  /** `near` lists each value once per query: a value's id indexes the query that last listed it. */
  private readonly ids = new Map<T, number>();
  private readonly listedBy: number[] = [];
  private query = 0;

  constructor(private readonly size: number) {}

  insert(minX: number, minZ: number, maxX: number, maxZ: number, value: T): void {
    if (!this.ids.has(value)) {
      this.ids.set(value, this.listedBy.length);
      this.listedBy.push(0);
    }
    const [left, near, right, far] = [minX, minZ, maxX, maxZ].map(n => Math.floor(n / this.size)) as [number, number, number, number];
    if (![left, near, right, far].every(Number.isSafeInteger) || (right - left + 1) * (far - near + 1) > 1024) {
      this.oversized.push(value);
      return;
    }
    for (let x = left; x <= right; x++) {
      let column = this.cells.get(x);
      if (!column) this.cells.set(x, column = new Map());
      for (let z = near; z <= far; z++) {
        const cell = column.get(z);
        if (cell) {
          cell.push(value);
        } else {
          const created = [value];
          column.set(z, created);
          this.allCells.push(created);
        }
      }
    }
  }

  /** The values indexed in the cell containing (x, z), without `oversized`. */
  cell(x: number, z: number): readonly T[] | undefined {
    return this.cells.get(Math.floor(x / this.size))?.get(Math.floor(z / this.size));
  }

  /**
   * Write the distinct values within `radius` of (x, z) into `out`, oversized values first and then cell by cell
   * (X outer, Z inner), each value at its first occurrence, and return how many. `out` is the caller's reused buffer;
   * entries past the returned count are stale.
   */
  near(x: number, z: number, radius: number, out: T[]): number {
    const args = this.nearArgs;
    args[0] = x;
    args[1] = z;
    args[2] = radius;
    return this.nearOfArgs(out);
  }

  /**
   * `near(nearArgs[0], nearArgs[1], nearArgs[2], out)`. The per-substep queries pass their numbers this way: V8 boxed
   * each number passed to a call it did not inline in a fresh heap number.
   */
  readonly nearArgs = new Float64Array(3);

  nearOfArgs(out: T[]): number {
    const x = this.nearArgs[0]!, z = this.nearArgs[1]!, radius = this.nearArgs[2]!;
    const query = ++this.query;
    let count = this.list(this.oversized, query, out, 0);
    const left = Math.floor((x - radius) / this.size), right = Math.floor((x + radius) / this.size);
    const near = Math.floor((z - radius) / this.size), far = Math.floor((z + radius) / this.size);
    if (!(Number.isSafeInteger(left) && Number.isSafeInteger(near) && Number.isSafeInteger(right) && Number.isSafeInteger(far))
      || (right - left + 1) * (far - near + 1) > 1024) {
      for (let i = 0; i < this.allCells.length; i++) count = this.list(this.allCells[i]!, query, out, count);
      return count;
    }
    for (let cx = left; cx <= right; cx++) {
      const column = this.cells.get(cx);
      if (!column) continue;
      for (let cz = near; cz <= far; cz++) {
        const cell = column.get(cz);
        if (cell) count = this.list(cell, query, out, count);
      }
    }
    return count;
  }

  private list(values: readonly T[], query: number, out: T[], count: number): number {
    for (let i = 0; i < values.length; i++) {
      const value = values[i]!;
      const id = this.ids.get(value)!;
      if (this.listedBy[id] === query) continue;
      this.listedBy[id] = query;
      out[count++] = value;
    }
    return count;
  }
}

const unit = (x: number, y: number, z: number): Vec3 => {
  const length = hypot3(x, y, z);
  return length > 1e-9 ? [x / length, y / length, z / length] : [0, 1, 0];
};
const wrap = (value: number, count: number) => ((value % count) + count) % count;
/** `unit(v[0], v[1], v[2])` written into `v`. It takes no numbers, so a call V8 does not inline boxes none. */
function unitInPlace(out: Vec3): Vec3 {
  const x = out[0], y = out[1], z = out[2];
  const length = hypot3(x, y, z);
  if (length > 1e-9) {
    out[0] = x / length;
    out[1] = y / length;
    out[2] = z / length;
  } else {
    out[0] = 0;
    out[1] = 1;
    out[2] = 0;
  }
  return out;
}

export class TrackSpatial {
  private readonly ground: GroundGrid;
  /** Each ground triangle's surface index. */
  private readonly groundSurfaces: Uint16Array;
  /** Each ground surface's name and record, by its index in the grid's `surfaceNames`. */
  private readonly surfaceNames: readonly string[];
  private readonly surfaceRecords: readonly (SurfaceRecord | undefined)[];
  private readonly barriers: Grid<Segment>;
  private readonly segments: Grid<number>;
  private readonly positions: readonly Vec3[];
  private readonly segmentCount: number;
  private readonly length: number;
  private readonly defaultSurfaceName: string;
  private readonly defaultSurface: SurfaceRecord | undefined;
  private readonly corridorMargin: number;
  private readonly cellSize: number;
  private hasSceneBarriers = false;
  /** Reused `Grid.near` buffers (valid until the next query of the same grid). */
  private readonly nearSegments: number[] = [];
  /** The spline sample queryProgress refines its nearest point with (only the final sample is returned). */
  private readonly curveScratch: { point: Vec3; tangent: Vec3 } = { point: [0, 0, 0], tangent: [0, 0, 0] };
  /** The progress the ground and barrier queries read and drop (valid until the next such query). */
  private readonly progressScratch: TrackProgress = {
    interpolant: 0, segmentIndex: 0, distanceAlongTrack: 0, point: [0, 0, 0], forward: [0, 0, 0], right: [0, 0, 0],
    lateralOffset: 0, halfWidth: 0, curvatureRadius: 0,
  };
  /** The result of `queryTransientProgress`. */
  private readonly transientProgress: TrackProgress = {
    interpolant: 0, segmentIndex: 0, distanceAlongTrack: 0, point: [0, 0, 0], forward: [0, 0, 0], right: [0, 0, 0],
    lateralOffset: 0, halfWidth: 0, curvatureRadius: 0,
  };
  private readonly nearBarriers: Segment[] = [];
  /**
   * The point of the current ground, progress or barrier query: [x, y, z, spline t]. The queries pass their numbers
   * to their helpers through it, because V8 boxes each number passed to a call it does not inline in a fresh heap number.
   */
  private readonly q = new Float64Array(4);
  /** `meshGround` scan state, so the per-triangle loop allocates nothing. */
  /** The best triangle's index in the ground grid, or -1. */
  private bestTriangle = -1;
  private bestHeight = 0;
  private bestGap = Infinity;

  /**
   * `model` is the track's meshes, or their ground grid built ahead (in the geometry worker: see {@link buildGroundGrid},
   * whose options then replace `cellSize`, `slotOffsetsApplied` and `surfaceNameForPart` here).
   */
  constructor(
    model: readonly SpatialSlot[] | GroundGridData,
    scene: SceneDatabase | undefined,
    readonly racingLine: RacingLine,
    options: TrackSpatialOptions = {},
  ) {
    const grid = Array.isArray(model) ? buildGroundGrid(model as readonly SpatialSlot[], options) : model as GroundGridData;
    this.cellSize = grid.cellSize;
    this.ground = new GroundGrid(grid);
    this.groundSurfaces = grid.surfaces;
    this.barriers = new Grid(this.cellSize);
    this.segments = new Grid(this.cellSize);
    this.corridorMargin = options.corridorMargin ?? 0;
    this.defaultSurfaceName = options.defaultSurfaceName ?? "";
    this.defaultSurface = options.surfaces?.get(this.defaultSurfaceName.toLowerCase());
    this.surfaceNames = grid.surfaceNames.map(name => name ?? this.defaultSurfaceName);
    this.surfaceRecords = this.surfaceNames.map(name => options.surfaces?.get(name.toLowerCase()));

    const ground: GroundHit = { hit: false, height: 0, normal: [0, 1, 0], surfaceName: "", surface: undefined };
    this.positions = racingLine.points.map(({ position: [x, y, z] }) => [x, this.meshGround(x, y, z, ground) ? ground.height : y, z]);
    this.segmentCount = this.positions.length === 2 ? 1 : this.positions.length;
    let geometricLength = 0;
    for (let i = 0; i < this.segmentCount; i++) {
      const a = this.position(i);
      const b = this.position(i + 1);
      geometricLength += hypot2(b[0] - a[0], b[2] - a[2]);
      this.segments.insert(Math.min(a[0], b[0]), Math.min(a[2], b[2]), Math.max(a[0], b[0]), Math.max(a[2], b[2]), i);
    }
    this.length = racingLine.length > 0 ? racingLine.length : geometricLength;
    if (scene) this.addSceneBarriers(scene, options.boundaryTypes);
  }

  private position(index: number): Vec3 {
    return this.positions[wrap(index, this.positions.length)]!;
  }

  /**
   * The ground height under each racing-line point, in line order: the heights `queryProgress` interpolates. The
   * authored line points carry no usable height (JUNGA's sit near y = 0 while its road falls from 4 m to −45 m), so this
   * is the line's real vertical profile.
   */
  lineHeights(): number[] {
    return this.positions.map(position => position[1]);
  }

  /**
   * The closest upward mesh triangle under (x, z) to height y (ties to the higher), written into `out`. Returns false,
   * leaving `out` untouched, when no triangle covers (x, z).
   */
  private meshGround(x: number, y: number, z: number, out: GroundHit, below = false): boolean {
    this.q[0] = x;
    this.q[1] = y;
    this.q[2] = z;
    return this.meshGroundAtQuery(out, below);
  }

  /** `meshGround(q[0], q[1], q[2], out, below)`. */
  private meshGroundAtQuery(out: GroundHit, below: boolean): boolean {
    const x = this.q[0]!, z = this.q[2]!;
    const ground = this.ground;
    this.bestTriangle = -1;
    this.bestHeight = 0;
    this.bestGap = Infinity;
    ground.find(x, z);
    const list = ground.subTriangles, oversized = ground.oversized;
    if (below) {
      if (ground.to > ground.from) this.scanTrianglesBelow(list, ground.from, ground.to);
      if (oversized.length) this.scanTrianglesBelow(oversized, 0, oversized.length);
    } else {
      if (ground.to > ground.from) this.scanTriangles(list, ground.from, ground.to);
      if (oversized.length) this.scanTriangles(oversized, 0, oversized.length);
    }
    const best = this.bestTriangle;
    if (best < 0) return false;
    const triangles = ground.triangles, at = best * 12;
    out.hit = true;
    out.height = this.bestHeight;
    out.normal[0] = triangles[at + 9]!;
    out.normal[1] = triangles[at + 10]!;
    out.normal[2] = triangles[at + 11]!;
    const surface = this.groundSurfaces[best]!;
    out.surfaceName = this.surfaceNames[surface]!;
    out.surface = this.surfaceRecords[surface];
    this.bestTriangle = -1;
    return true;
  }

  /** Scan the triangles `list[from .. to]` for the closest to height q[1] under (q[0], q[2]). */
  private scanTriangles(list: Uint32Array, from: number, to: number): void {
    const x = this.q[0]!, y = this.q[1]!, z = this.q[2]!;
    const t = this.ground.triangles;
    for (let k = from; k < to; k++) {
      const triangle = list[k]!, i = triangle * 12;
      const ax = t[i]!, ay = t[i + 1]!, az = t[i + 2]!;
      const bx = t[i + 3]!, bz = t[i + 5]!;
      const cx = t[i + 6]!, cz = t[i + 8]!;
      // edgeSide(a, b), edgeSide(b, c), edgeSide(c, a).
      if ((bx - ax) * (z - az) - (bz - az) * (x - ax) > 1e-7
        || (cx - bx) * (z - bz) - (cz - bz) * (x - bx) > 1e-7
        || (ax - cx) * (z - cz) - (az - cz) * (x - cx) > 1e-7) continue;
      const height = ay + ((ax - x) * t[i + 9]! + (az - z) * t[i + 11]!) / t[i + 10]!;
      const gap = Math.abs(y - height);
      if (gap < this.bestGap || (gap === this.bestGap && height > (this.bestTriangle >= 0 ? this.bestHeight : -Infinity))) {
        this.bestTriangle = triangle;
        this.bestHeight = height;
        this.bestGap = gap;
      }
    }
  }

  /** `scanTriangles` for `meshGround(..., below = true)`: the highest triangle at or below `top` (q[1]). */
  private scanTrianglesBelow(list: Uint32Array, from: number, to: number): void {
    const x = this.q[0]!, top = this.q[1]!, z = this.q[2]!;
    const t = this.ground.triangles;
    for (let k = from; k < to; k++) {
      const triangle = list[k]!, i = triangle * 12;
      const ax = t[i]!, ay = t[i + 1]!, az = t[i + 2]!;
      const bx = t[i + 3]!, bz = t[i + 5]!;
      const cx = t[i + 6]!, cz = t[i + 8]!;
      if ((bx - ax) * (z - az) - (bz - az) * (x - ax) > 1e-7
        || (cx - bx) * (z - bz) - (cz - bz) * (x - bx) > 1e-7
        || (ax - cx) * (z - cz) - (az - cz) * (x - cx) > 1e-7) continue;
      const height = ay + ((ax - x) * t[i + 9]! + (az - z) * t[i + 11]!) / t[i + 10]!;
      if (height <= top && (this.bestTriangle < 0 || height > this.bestHeight)) {
        this.bestTriangle = triangle;
        this.bestHeight = height;
      }
    }
  }

  queryGround(x: number, y: number, z: number): GroundHit {
    return this.queryGroundInto(x, y, z, { hit: false, height: 0, normal: [0, 1, 0], surfaceName: "", surface: undefined });
  }

  /**
   * `queryGround` written into `out` (its `normal` array is overwritten in place), for per-substep callers that reuse
   * one hit record.
   */
  /**
   * The ground a ray cast straight down from height `top` meets first at (x, z): the highest upward mesh triangle at or
   * below `top`, written into `out`. Where no triangle lies below `top`, it is `queryGroundInto(x, top, z, out)`.
   *
   * `queryGroundInto` picks the triangle closest to its height, which is ambiguous where a sector stacks two ground
   * surfaces a few tenths of a metre apart (DESDR's gravel at (625, 80): a hidden layer 0.14–0.41 m under the visible
   * one, issue #157). A point that has sunk past half the gap snaps to the hidden layer. A wheel casts from its
   * suspension mount instead, so it always stands on the top surface.
   */
  queryGroundBelowInto(x: number, top: number, z: number, out: GroundHit): GroundHit {
    const q = this.q;
    q[0] = x;
    q[1] = top;
    q[2] = z;
    return this.groundBelowAtQuery(out);
  }

  /** `queryGroundBelowInto(point[0], point[1], point[2], out)`, for per-substep callers (it takes no numbers). */
  queryGroundBelowAt(point: Readonly<Vec3>, out: GroundHit): GroundHit {
    const q = this.q;
    q[0] = point[0];
    q[1] = point[1];
    q[2] = point[2];
    return this.groundBelowAtQuery(out);
  }

  private groundBelowAtQuery(out: GroundHit): GroundHit {
    if (this.meshGroundAtQuery(out, true)) return out;
    return this.groundAtQuery(out);
  }

  queryGroundInto(x: number, y: number, z: number, out: GroundHit): GroundHit {
    const q = this.q;
    q[0] = x;
    q[1] = y;
    q[2] = z;
    return this.groundAtQuery(out);
  }

  /** `queryGroundInto(point[0], point[1], point[2], out)`, for per-substep callers (it takes no numbers). */
  queryGroundAt(point: Readonly<Vec3>, out: GroundHit): GroundHit {
    const q = this.q;
    q[0] = point[0];
    q[1] = point[1];
    q[2] = point[2];
    return this.groundAtQuery(out);
  }

  /** `queryGroundInto(q[0], q[1], q[2], out)`. */
  private groundAtQuery(out: GroundHit): GroundHit {
    if (this.meshGroundAtQuery(out, false)) return out;
    const x = this.q[0]!, y = this.q[1]!, z = this.q[2]!;
    const progress = this.progressAtQuery(undefined, this.progressScratch);
    const distance = hypot2(x - progress.point[0], z - progress.point[2]);
    const hit = this.positions.length > 0 && distance <= this.corridorHalfWidth(progress) + 2;
    const { forward, point } = progress;
    out.hit = hit;
    out.height = hit ? point[1] : y;
    if (hit) {
      const normal = out.normal;
      normal[0] = -forward[0] * forward[1];
      normal[1] = 1 - forward[1] ** 2;
      normal[2] = -forward[2] * forward[1];
      unitInPlace(normal);
    } else {
      out.normal[0] = 0;
      out.normal[1] = 1;
      out.normal[2] = 0;
    }
    out.surfaceName = hit ? this.defaultSurfaceName : "";
    out.surface = hit ? this.defaultSurface : undefined;
    return out;
  }

  private corridorHalfWidth(progress: TrackProgress): number {
    const edge = this.racingLine.edgeModifier > 0 ? this.racingLine.edgeModifier : 1;
    return Math.max(0, progress.halfWidth * edge + this.corridorMargin);
  }

  /**
   * The Catmull-Rom point and tangent of segment i at t = q[3], written into `point` and `tangent` (the per-axis arithmetic is
   * unchanged from the closure-and-tuple form this replaced, so results are bit-identical).
   */
  private curveAtQuery(i: number, point: Vec3, tangent: Vec3): void {
    const t = this.q[3]!;
    const pa = this.position(i - 1), pb = this.position(i), pc = this.position(i + 1), pd = this.position(i + 2);
    for (let axis = 0; axis < 3; axis++) {
      const a = pa[axis]!, b = pb[axis]!, c = pc[axis]!, d = pd[axis]!;
      const m1 = (c - a) / 2, m2 = (d - b) / 2;
      const q = 3 * (c - b) - 2 * m1 - m2;
      const r = 2 * (b - c) + m1 + m2;
      point[axis] = b + t * (m1 + t * (q + t * r));
      tangent[axis] = m1 + t * (2 * q + t * 3 * r);
    }
  }

  /**
   * The racing-line position nearest (x, z). With `out`, the result is written into it (its vectors included) instead
   * of a new object: for the per-substep ground and barrier queries, which read it at once and keep nothing.
   */
  /**
   * `queryProgress(x, z)` into one progress this spatial reuses: valid only until the next `queryTransientProgress`.
   * For a caller that reads the result straight away and keeps none of it.
   */
  queryTransientProgress(x: number, z: number): TrackProgress {
    this.q[0] = x;
    this.q[2] = z;
    return this.progressAtQuery(undefined, this.transientProgress);
  }

  queryProgress(x: number, z: number, hintIndex?: number, out?: TrackProgress): TrackProgress {
    this.q[0] = x;
    this.q[2] = z;
    return this.progressAtQuery(hintIndex, out);
  }

  /** `queryProgress(q[0], q[2], hintIndex, out)`. */
  private progressAtQuery(hintIndex: number | undefined, out: TrackProgress | undefined): TrackProgress {
    const x = this.q[0]!, z = this.q[2]!;
    const count = this.positions.length;
    const segmentCount = this.segmentCount;
    let segmentIndex = 0, t = 0, best = Infinity;
    if (count) {
      // The nearest chord: the hinted segment, then the grid's nearby segments, then (if none is within a cell) all of
      // them. Written as one loop rather than a closure, whose captured best/t/segmentIndex were boxed on every write.
      const hasHint = hintIndex !== undefined && Number.isFinite(hintIndex);
      const hint = hasHint ? wrap(Math.trunc(hintIndex), segmentCount) : 0;
      const nearby = this.nearSegments;
      let nearCount = 0;
      for (let pass = 0; pass < 3; pass++) {
        if (pass === 1) {
          const args = this.segments.nearArgs;
          args[0] = x;
          args[1] = z;
          args[2] = this.cellSize;
          nearCount = this.segments.nearOfArgs(nearby);
        }
        if (pass === 2 && !(best > this.cellSize ** 2)) break;
        const n = pass === 0 ? (hasHint ? 1 : 0) : pass === 1 ? nearCount : segmentCount;
        for (let k = 0; k < n; k++) {
          const i = pass === 0 ? hint : pass === 1 ? nearby[k]! : k;
          const a = this.position(i), b = this.position(i + 1);
          const dx = b[0] - a[0], dz = b[2] - a[2];
          const lengthSq = dx * dx + dz * dz;
          const fraction = lengthSq > 0 ? clamp(((x - a[0]) * dx + (z - a[2]) * dz) / lengthSq, 0, 1) : 0;
          const distance = (x - a[0] - dx * fraction) ** 2 + (z - a[2] - dz * fraction) ** 2;
          if (distance < best) {
            best = distance;
            segmentIndex = i;
            t = fraction;
          }
        }
      }
    }
    if (count >= 3) {
      // Compare the adjacent cubics too: the closest chord may sit on the
      // opposite side of a join from the closest spline point.
      const initialIndex = segmentIndex, initialT = t;
      best = Infinity;
      const { point, tangent } = this.curveScratch;
      for (let candidate = 0; candidate < 3; candidate++) {
        const i = candidate === 0 ? initialIndex : wrap(initialIndex + (candidate === 1 ? -1 : 1), count);
        let fraction = candidate === 0 ? initialT : candidate === 1 ? 1 : 0;
        for (let iteration = 0; iteration < 4; iteration++) {
          this.q[3] = fraction;
          this.curveAtQuery(i, point, tangent);
          const dx = tangent[0], dz = tangent[2];
          const lengthSq = dx * dx + dz * dz;
          if (lengthSq < 1e-9) break;
          const next = clamp(fraction + ((x - point[0]) * dx + (z - point[2]) * dz) / lengthSq, 0, 1);
          if (Math.abs(next - fraction) < 1e-6) break;
          fraction = next;
        }
        this.q[3] = fraction;
        this.curveAtQuery(i, point, tangent);
        const distance = (x - point[0]) ** 2 + (z - point[2]) ** 2;
        if (distance < best) {
          best = distance;
          segmentIndex = i;
          t = fraction;
        }
      }
    }
    if (count >= 3 && t >= 1) {
      segmentIndex = wrap(segmentIndex + 1, count);
      t = 0;
    }

    const a = this.racingLine.points[segmentIndex];
    const b = this.racingLine.points[wrap(segmentIndex + 1, count)];
    const progress = out ?? {
      // The same key order as before, for anything that serialises a progress.
      interpolant: 0, segmentIndex: 0, distanceAlongTrack: 0, point: [0, 0, 0], forward: [0, 0, 0], right: [0, 0, 0],
      lateralOffset: 0, halfWidth: 0, curvatureRadius: 0,
    } as TrackProgress;
    const point = progress.point, tangent = this.curveScratch.tangent;
    if (count >= 3) {
      this.q[3] = t;
      this.curveAtQuery(segmentIndex, point, tangent);
    }
    else {
      const start = count ? this.position(segmentIndex) : undefined;
      const sx = start ? start[0] : x, sy = start ? start[1] : 0, sz = start ? start[2] : z;
      const end = this.positions[1] ?? start;
      const ex = end ? end[0] : x, ey = end ? end[1] : 0, ez = end ? end[2] : z;
      point[0] = lerp(sx, ex, t);
      point[1] = lerp(sy, ey, t);
      point[2] = lerp(sz, ez, t);
      tangent[0] = ex - sx;
      tangent[1] = ey - sy;
      tangent[2] = ez - sz;
    }
    const fallback = a?.forward;
    const useTangent = hypot2(tangent[0], tangent[2]) > 1e-9;
    const dx = useTangent ? tangent[0] : fallback ? fallback[0] : 0;
    const dy = useTangent ? tangent[1] : fallback ? fallback[1] : 0;
    const dz = useTangent ? tangent[2] : fallback ? fallback[2] : 1;
    const forward = progress.forward, right = progress.right;
    if (hypot2(dx, dz) > 1e-9) {
      forward[0] = dx;
      forward[1] = dy;
      forward[2] = dz;
      unitInPlace(forward);
    } else {
      forward[0] = 0;
      forward[1] = 0;
      forward[2] = 1;
    }
    right[0] = forward[2];
    right[1] = 0;
    right[2] = -forward[0];
    unitInPlace(right);
    const interpolant = segmentCount ? (segmentIndex + t) / segmentCount : 0;
    progress.interpolant = interpolant;
    progress.segmentIndex = segmentIndex;
    progress.distanceAlongTrack = interpolant * this.length;
    progress.lateralOffset = (x - point[0]) * right[0] + (z - point[2]) * right[2];
    // lerp(a?.width ?? 0, b?.width ?? a?.width ?? 0, t), and the same for the curvature radius, as branches: merging a
    // point's number with the default boxed it in a fresh heap number.
    let aWidth = 0, aRadius = 0;
    if (a) {
      aWidth = a.width;
      aRadius = a.curvatureRadius;
    }
    let bWidth = aWidth, bRadius = aRadius;
    if (b) {
      bWidth = b.width;
      bRadius = b.curvatureRadius;
    }
    progress.halfWidth = Math.max(0, (aWidth + (bWidth - aWidth) * t) / 2);
    progress.curvatureRadius = aRadius + (bRadius - aRadius) * t;
    return progress;
  }

  private addSceneBarriers(scene: SceneDatabase, boundaryTypes: readonly string[] | undefined): void {
    const seen = new Set<string>();
    const keyFor = (x: number, z: number, endX: number, endZ: number) =>
      `${Math.round(x * 100)},${Math.round(z * 100)}:${Math.round(endX * 100)},${Math.round(endZ * 100)}`;
    const add = (x: number, z: number, endX: number, endZ: number) => {
      const length = hypot2(endX - x, endZ - z);
      if (!Number.isFinite(length) || length < 1e-5) return;
      const key = keyFor(x, z, endX, endZ);
      if (seen.has(key)) return;
      seen.add(key);
      if (this.crossesRacingLine(x, z, endX, endZ)) return;
      const dx = (endX - x) / length, dz = (endZ - z) / length;
      const nx = -dz, nz = dx;
      this.barriers.insert(Math.min(x, endX), Math.min(z, endZ), Math.max(x, endX), Math.max(z, endZ),
        { x, z, dx, dz, length, nx, nz });
      this.hasSceneBarriers = true;
    };
    // fr3.exe loads these directed X/Z segments at 0x439673 and resolves their
    // first word against the per-track boundary type table (0x43e180).
    // The physics lookup at 0x45e560 reads the active track sector's list.
    // The separate mode records at 0x43999e have a different field layout.
    for (const root of scene.roots) {
      for (const raw of root.boundaries) {
        const data = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
        const typeIndex = data.getUint32(0, true);
        const type = boundaryTypes?.[typeIndex]?.toUpperCase();
        // Installed tracks put telegraph links on object placement lists.
        // The cut-up roots also carry default boundaries, so retain index 0.
        if (type?.startsWith("TELEGRAPH_LINK_TYPE_")
          || (type === undefined && typeIndex !== 0 && root.secondaryRecords.length > 0)) continue;
        const x = data.getFloat32(4, true), z = data.getFloat32(8, true);
        const length = data.getFloat32(20, true);
        add(x, z, x + data.getFloat32(12, true) * length, z + data.getFloat32(16, true) * length);
      }
    }
  }

  private crossesRacingLine(x: number, z: number, endX: number, endZ: number): boolean {
    // A wall has infinite height in this index. Reject projected crossings
    // such as ENGBF's stone spans and telegraph links with no type table.
    const dx = endX - x, dz = endZ - z;
    const candidates = this.nearSegments;
    const count = this.segments.near((x + endX) / 2, (z + endZ) / 2, Math.max(Math.abs(dx), Math.abs(dz)) / 2, candidates);
    for (let k = 0; k < count; k++) {
      const i = candidates[k]!;
      const [ax, , az] = this.position(i);
      const [bx, , bz] = this.position(i + 1);
      const sideA = dx * (az - z) - dz * (ax - x);
      const sideB = dx * (bz - z) - dz * (bx - x);
      if (sideA * sideB >= 0) continue;
      const sideStart = (bx - ax) * (z - az) - (bz - az) * (x - ax);
      const sideEnd = (bx - ax) * (endZ - az) - (bz - az) * (endX - ax);
      if (sideStart * sideEnd < 0) return true;
    }
    return false;
  }

  queryBarrierContacts(spheres: readonly WorldSphere[]): BarrierContact[] {
    const contacts: BarrierContact[] = [];
    const nearby = this.nearBarriers;
    for (let sphereIndex = 0; sphereIndex < spheres.length; sphereIndex++) {
      const { center, radius } = spheres[sphereIndex]!;
      const x = center[0], y = center[1], z = center[2];
      if (!(radius > 0) || !Number.isFinite(x + y + z + radius)) continue;
      const args = this.barriers.nearArgs;
      args[0] = x;
      args[1] = z;
      args[2] = radius;
      for (let k = 0, count = this.barriers.nearOfArgs(nearby); k < count; k++) {
        const s = nearby[k]!;
        const deltaX = x - s.x, deltaZ = z - s.z;
        const along = deltaX * s.dx + deltaZ * s.dz;
        const signed = deltaX * s.nx + deltaZ * s.nz;
        if (along >= -1e-5 && along <= s.length + 1e-5) {
          if (signed > -radius && signed < radius) {
            contacts.push({
              sphereIndex, point: [x - signed * s.nx, y, z - signed * s.nz],
              penetration: radius - signed, normal: [s.nx, 0, s.nz],
            });
          }
        } else if (signed >= 0 && signed < radius) {
          const clamped = clamp(along, 0, s.length);
          const px = s.x + s.dx * clamped, pz = s.z + s.dz * clamped;
          const rx = x - px, rz = z - pz;
          const distSq = rx * rx + rz * rz;
          if (distSq < radius * radius) {
            const dist = Math.sqrt(distSq);
            const nx = dist > 1e-9 ? rx / dist : s.nx;
            const nz = dist > 1e-9 ? rz / dist : s.nz;
            contacts.push({
              sphereIndex, point: [px, y, pz],
              penetration: radius - dist, normal: [nx, 0, nz],
            });
          }
        }
      }

      if (this.hasSceneBarriers || !this.positions.length) continue;
      this.q[0] = x;
      this.q[2] = z;
      const progress = this.progressAtQuery(undefined, this.progressScratch);
      const { point, right, lateralOffset } = progress;
      const halfWidth = this.corridorHalfWidth(progress);
      const side = lateralOffset < 0 ? -1 : 1;
      const penetration = Math.abs(lateralOffset) + radius - halfWidth;
      if (penetration > 0 && halfWidth > 0) {
        contacts.push({
          sphereIndex, point: [point[0] + side * halfWidth * right[0], y, point[2] + side * halfWidth * right[2]],
          normal: [-side * right[0], 0, -side * right[2]], penetration,
        });
      }
    }
    return contacts;
  }
}
