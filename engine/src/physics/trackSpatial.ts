import type { Database, RacingLine, SurfaceRecord } from "../formats/databases";
import type { MeshPartGeometry, MeshSlot, SceneDatabase } from "../formats/xbx";
import { clamp, lerp, type Vec3 } from "../math/mat4";
import { hypot2, hypot3 } from "../math/hypot";

export type XbxModel = readonly MeshSlot<MeshPartGeometry>[];

/** The part fields the collision grid reads: its ground flag, world-space positions and triangle indices. */
export type SpatialPart = Pick<MeshPartGeometry, "g" | "positions" | "indices">;
/** The slot fields the collision grid reads. A parsed {@link XbxModel} slot is one; see {@link spatialSourceModel}. */
export interface SpatialSlot {
  readonly flags: number;
  readonly offsetX: number;
  readonly offsetZ: number;
  readonly groups: readonly (readonly SpatialPart[])[];
}

/**
 * Only the slots and parts {@link TrackSpatial} reads from `model`, each trimmed to {@link SpatialSlot} /
 * {@link SpatialPart}: the sector slots (every slot when there are none) and, when any of them tags ground parts, only
 * those. A grid built from it is the grid built from `model`. The geometry worker sends this back instead of the
 * whole parsed track.
 */
export function spatialSourceModel(model: readonly SpatialSlot[]): SpatialSlot[] {
  const sectorSlots = model.filter(slot => slot.flags & 0x80);
  const slots = sectorSlots.length ? sectorSlots : model;
  const taggedGround = slots.some(slot => slot.groups.some(group => group.some(part => part.g & 2)));
  return slots.map(({ flags, offsetX, offsetZ, groups }) => ({
    flags, offsetX, offsetZ,
    groups: groups.map(group => group
      .filter(part => !taggedGround || (part.g & 2))
      .map(({ g, positions, indices }) => ({ g, positions, indices }))),
  }));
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

type Triangle = {
  a: Vec3; b: Vec3; c: Vec3; normal: Vec3; surfaceName: string; surface?: SurfaceRecord;
};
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
/** Which side of the XZ edge p → q the point (x, z) lies on (positive: outside a counter-clockwise triangle). */
const edgeSide = (p: Readonly<Vec3>, q: Readonly<Vec3>, x: number, z: number) =>
  (q[0] - p[0]) * (z - p[2]) - (q[2] - p[2]) * (x - p[0]);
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
  private readonly ground: Grid<Triangle>;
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
  private bestTriangle: Triangle | undefined;
  private bestHeight = 0;
  private bestGap = Infinity;

  constructor(
    model: readonly SpatialSlot[],
    scene: SceneDatabase | undefined,
    readonly racingLine: RacingLine,
    options: TrackSpatialOptions = {},
  ) {
    // The authored sector spacing comes from the distinct X/Z offsets of the cut-up meshes.
    const spacing = (axis: "offsetX" | "offsetZ") => {
      const values = [...new Set(model.filter(slot => slot.flags & 0x80).map(slot => slot[axis]))].sort((a, b) => a - b);
      return values.slice(1).reduce((min, value, i) => Math.min(min, value - values[i]!), Infinity);
    };
    const authored = Math.min(spacing("offsetX"), spacing("offsetZ"));
    this.cellSize = options.cellSize ?? (Number.isFinite(authored) && authored >= 1 ? authored : 64);
    if (!Number.isFinite(this.cellSize) || this.cellSize <= 0) throw new RangeError("Invalid track cell size");
    this.ground = new Grid(this.cellSize);
    this.barriers = new Grid(this.cellSize);
    this.segments = new Grid(this.cellSize);
    this.corridorMargin = options.corridorMargin ?? 0;
    this.defaultSurfaceName = options.defaultSurfaceName ?? "";
    this.defaultSurface = options.surfaces?.get(this.defaultSurfaceName.toLowerCase());

    // Sector vertices from parseXbx are in world space. Other scene meshes are
    // local props and can overlap the track origin before scene placement.
    const sectorSlots = model.filter(slot => slot.flags & 0x80);
    const slots = sectorSlots.length ? sectorSlots : model;
    const taggedGround = slots.some(slot => slot.groups.some(group => group.some(part => part.g & 2)));
    for (const slot of slots) {
      const x = options.slotOffsetsApplied === false && (slot.flags & 0x80) ? slot.offsetX : 0;
      const z = options.slotOffsetsApplied === false && (slot.flags & 0x80) ? slot.offsetZ : 0;
      for (const group of slot.groups) {
        for (const part of group) {
          if (taggedGround && !(part.g & 2)) continue;
          const surfaceName = options.surfaceNameForPart?.(part, slot) ?? this.defaultSurfaceName;
          const surface = options.surfaces?.get(surfaceName.toLowerCase());
          const vertex = (i: number): Vec3 => [part.positions[i * 3]! + x, part.positions[i * 3 + 1]!, part.positions[i * 3 + 2]! + z];
          for (let i = 0; i + 2 < part.indices.length; i += 3) {
            const a = vertex(part.indices[i]!);
            const b = vertex(part.indices[i + 1]!);
            const c = vertex(part.indices[i + 2]!);
            const [abx, aby, abz] = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            const [acx, acy, acz] = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            const ny = abz * acx - abx * acz;
            if (!(ny > 1e-8) || !Number.isFinite(aby + acy + ny)) continue;
            const normal = unit(aby * acz - abz * acy, ny, abx * acy - aby * acx);
            if (normal[1] < 0.05) continue;
            this.ground.insert(Math.min(a[0], b[0], c[0]), Math.min(a[2], b[2], c[2]),
              Math.max(a[0], b[0], c[0]), Math.max(a[2], b[2], c[2]), { a, b, c, normal, surfaceName, surface });
          }
        }
      }
    }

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
    this.bestTriangle = undefined;
    this.bestHeight = 0;
    this.bestGap = Infinity;
    const cell = this.ground.cell(x, z);
    if (below) {
      if (cell) this.scanTrianglesBelow(cell);
      if (this.ground.oversized.length) this.scanTrianglesBelow(this.ground.oversized);
    } else {
      if (cell) this.scanTriangles(cell);
      if (this.ground.oversized.length) this.scanTriangles(this.ground.oversized);
    }
    // scanTriangles updated it; TypeScript still narrows the field to the undefined assigned above.
    const best = this.bestTriangle as Triangle | undefined;
    if (!best) return false;
    out.hit = true;
    out.height = this.bestHeight;
    out.normal[0] = best.normal[0];
    out.normal[1] = best.normal[1];
    out.normal[2] = best.normal[2];
    out.surfaceName = best.surfaceName;
    out.surface = best.surface;
    this.bestTriangle = undefined;
    return true;
  }

  /** Scan for the closest triangle to height q[1] under (q[0], q[2]). */
  private scanTriangles(triangles: readonly Triangle[]): void {
    const x = this.q[0]!, y = this.q[1]!, z = this.q[2]!;
    for (let i = 0; i < triangles.length; i++) {
      const { a, b, c, normal } = triangles[i]!;
      if (edgeSide(a, b, x, z) > 1e-7 || edgeSide(b, c, x, z) > 1e-7 || edgeSide(c, a, x, z) > 1e-7) continue;
      const height = a[1] + ((a[0] - x) * normal[0] + (a[2] - z) * normal[2]) / normal[1];
      const gap = Math.abs(y - height);
      if (gap < this.bestGap || (gap === this.bestGap && height > (this.bestTriangle ? this.bestHeight : -Infinity))) {
        this.bestTriangle = triangles[i];
        this.bestHeight = height;
        this.bestGap = gap;
      }
    }
  }

  /** `scanTriangles` for `meshGround(..., below = true)`: the highest triangle at or below `top` (q[1]). */
  private scanTrianglesBelow(triangles: readonly Triangle[]): void {
    const x = this.q[0]!, top = this.q[1]!, z = this.q[2]!;
    for (let i = 0; i < triangles.length; i++) {
      const { a, b, c, normal } = triangles[i]!;
      if (edgeSide(a, b, x, z) > 1e-7 || edgeSide(b, c, x, z) > 1e-7 || edgeSide(c, a, x, z) > 1e-7) continue;
      const height = a[1] + ((a[0] - x) * normal[0] + (a[2] - z) * normal[2]) / normal[1];
      if (height <= top && (!this.bestTriangle || height > this.bestHeight)) {
        this.bestTriangle = triangles[i];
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
