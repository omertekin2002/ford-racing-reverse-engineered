import type { TextureArchive } from "../formats/dxt.js";
import type { BinInfo, MeshPartGeometry, MeshSlot, SceneChild, SceneDatabase, SceneRoot } from "../formats/xbx.js";
import {
  clamp, fromEulerYXZ, identity, invert, lookAtLH, mat3NormalFromMat4, multiply, perspectiveLH, transformPoint,
  type Mat3, type Mat4, type Vec3,
} from "../math/mat4.js";
import { GlContext } from "./glContext.js";
import { hypot3 } from "../math/hypot.js";

type XbxModel = readonly MeshSlot<MeshPartGeometry>[];
type Rgb = readonly [number, number, number];
type Rgba = readonly [number, number, number, number];
export type RenderPass = "opaque" | "cutout" | "alpha" | "shadow";
export interface ViewportRect { x: number; y: number; width: number; height: number }
export interface Bounds { min: Vec3; max: Vec3 }

export interface ModelNode {
  id: number;
  name: string;
  aliases: readonly string[];
  parent: number | null;
  meshSlotId: number;
  localTransform: Mat4;
  worldTransform: Mat4;
}

export interface RenderMaterial {
  textureIndex: number | null;
  detailTextureIndex: number | null;
  darkTextureIndex?: number;
  colour: Rgba;
  prelit: boolean;
  shine: number;
  pass: RenderPass;
  additive?: boolean;
}
export interface GeometryBatch {
  nodeId: number;
  material: RenderMaterial;
  firstIndex: number;
  indexCount: number;
  center: Vec3;
  halfExtent: Vec3;
}
/** A world-space batch drawn with an identity model matrix; see {@link StaticGeometry}. */
export interface StaticBatch {
  material: RenderMaterial;
  /** Offset into the combined index buffer: {@link CompiledGeometry.indices} followed by {@link StaticGeometry.indices}. */
  firstIndex: number;
  indexCount: number;
  /** World-space culling box. */
  center: Vec3;
  halfExtent: Vec3;
}
/**
 * The opaque and cutout batches of every non-shadow node, merged by material and XZ grid cell for drawing the model at
 * its own static pose (no instance transform, node overrides or hidden nodes). Vertices of nodes whose world transform
 * is the identity are shared with the per-node batches; other nodes get world-space copies here.
 */
export interface StaticGeometry {
  /** World-space vertex copies, appended after {@link CompiledGeometry.vertices} in the same layout. */
  vertices: Float32Array;
  /** Dark-stage UVs for those copies, present whenever {@link CompiledGeometry.darkUvs} is. */
  darkUvs?: Float32Array;
  /** Indices into the combined vertex buffer, appended after {@link CompiledGeometry.indices}. */
  indices: Uint32Array;
  batches: StaticBatch[];
}
export interface CompiledGeometry {
  /** Interleaved position, normal, RGBA, UV0 and UV1 in that order. */
  vertices: Float32Array;
  /** Separate UVs for the subtractive stage when present. */
  darkUvs?: Float32Array;
  indices: Uint32Array;
  batches: GeometryBatch[];
  nodes: ModelNode[];
  subObjects: ReadonlyMap<string, readonly ModelNode[]>;
  bounds: Bounds;
  /** Merged opaque and cutout batches for the static pose, when the model has any. */
  static?: StaticGeometry;
}
export interface CompileOptions {
  rootNames?: readonly string[];
  livery?: string | number;
  /**
   * Also build {@link CompiledGeometry.static}, for a model drawn at its own static pose such as a track. Cars and other
   * transformed models never use it, so it is off by default.
   */
  mergeStatic?: boolean;
  /** Edge of the XZ grid cells static batches are merged within, in world units (default {@link STATIC_CELL_SIZE}). */
  staticCellSize?: number;
}

/** Default XZ cell edge for merging static batches: coarse enough to merge, fine enough to frustum-cull. */
export const STATIC_CELL_SIZE = 512;

const STRIDE = 14;
const WHITE: Rgba = [1, 1, 1, 1];
const LIGHTS = /^(HEADLIGHTS|BRAKE_LIGHTS|REVERSE_LIGHTS)_(ON|OFF)$/;
const WHEEL = /^WHEEL_(FRONT|BACK)_(LEFT|RIGHT)$/;
const HUB = /^HUB_(FRONT|BACK)_(LEFT|RIGHT)$/;
const EXHAUST = /^(LEFT|RIGHT)_EXHAUST_/;

function pose(values: ArrayLike<number>): Mat4 {
  // Attachment records contain XYZ translation followed by yaw, pitch and roll.
  const matrix = fromEulerYXZ(values[3]!, values[4]!, values[5]!);
  matrix[12] = values[0]!;
  matrix[13] = values[1]!;
  matrix[14] = values[2]!;
  return matrix;
}

function expandBounds(bounds: Bounds, point: Readonly<Vec3>): void {
  for (const axis of [0, 1, 2] as const) {
    bounds.min[axis] = Math.min(bounds.min[axis], point[axis]);
    bounds.max[axis] = Math.max(bounds.max[axis], point[axis]);
  }
}

function emptyBounds(): Bounds {
  return { min: [Infinity, Infinity, Infinity], max: [-Infinity, -Infinity, -Infinity] };
}

function centerOf({ min, max }: Bounds): Vec3 {
  return [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2];
}

function decodeArgb(word: number): Rgba {
  return [(word >>> 16 & 255) / 255, (word >>> 8 & 255) / 255, (word & 255) / 255, (word >>> 24) / 255];
}

function textureSelectors(archive: TextureArchive, livery: number): (index: number | null) => number | null {
  const defaults = new Map<string, number>();
  const variants = new Map<string, number>();
  for (const [i, texture] of archive.textures.entries()) {
    if (texture.kind === "reference") continue;
    const name = texture.name.toUpperCase();
    const variantId = texture.flags >>> 24;
    if (variantId === 0) {
      if (!defaults.has(name) || (texture.flags & 0xff0000) !== 0) defaults.set(name, i);
    } else if (variantId === livery) {
      variants.set(name, i);
    }
  }

  return index => {
    if (index === null) return null;
    const texture = archive.textures[index];
    if (!texture) return null;
    const name = texture.name.toUpperCase();
    if (texture.kind === "reference") return variants.get(name) ?? defaults.get(name) ?? null;
    if (livery > 0) {
      // fr3.exe (0x43db54) stores the variant count in bits 16..23 and matches bits 24..31 against the livery index.
      const variantCount = (texture.flags >>> 16) & 0xff;
      for (let offset = 1; offset <= variantCount && index + offset < archive.textures.length; offset++) {
        const candidate = archive.textures[index + offset];
        if (candidate?.kind === "texture" && (candidate.flags >>> 24) === livery
          && candidate.name.toUpperCase() === name) {
          return index + offset;
        }
      }
      const byName = variants.get(name);
      if (byName !== undefined) return byName;
    }
    return index;
  };
}

/** An append-only typed array that doubles its capacity; {@link finish} returns an exact-length copy. */
class GrowableArray<T extends Float32Array | Uint32Array> {
  data: T;
  length = 0;
  constructor(private readonly make: (length: number) => T, capacity = 1024) {
    this.data = make(capacity);
  }
  /** Make room for `count` more values and return the offset to write them at (advancing the length). */
  claim(count: number): number {
    const at = this.length;
    const needed = at + count;
    if (needed > this.data.length) {
      const grown = this.make(Math.max(needed, this.data.length * 2));
      grown.set(this.data.subarray(0, at));
      this.data = grown;
    }
    this.length = needed;
    return at;
  }
  push(value: number): void {
    this.data[this.claim(1)] = value;
  }
  finish(): T {
    return this.data.slice(0, this.length) as T;
  }
}
const floats = (capacity?: number) => new GrowableArray(length => new Float32Array(length), capacity);
const uints = (capacity?: number) => new GrowableArray(length => new Uint32Array(length), capacity);

/** Compile parsed meshes without DOM or WebGL dependencies. Select a root by name to place individual props. */
export function compileModelGeometry(
  model: XbxModel, archive: TextureArchive, names: BinInfo, scene: SceneDatabase, options: CompileOptions = {},
): CompiledGeometry {
  const requestedLivery = options.livery;
  const livery = typeof requestedLivery === "string"
    ? names.textureLiveries.findIndex(name => name.toUpperCase() === requestedLivery.toUpperCase())
    : requestedLivery ?? 0;
  const selectTexture = textureSelectors(archive, livery);
  const nodes: ModelNode[] = [];
  const subObjects = new Map<string, ModelNode[]>();
  const batches: GeometryBatch[] = [];
  // Typed builders: number[] pushes boxed every value and grew a JS array per model (≈280 MB of garbage per track).
  const vertices = floats(1 << 16);
  let darkUvs: GrowableArray<Float32Array> | undefined;
  const indices = uints(1 << 15);
  const bounds = emptyBounds();

  function addNode(
    meshSlotId: number, parent: ModelNode | null, localTransform: Mat4, aliases: string[], shadow: boolean,
  ): ModelNode {
    const worldTransform = parent ? multiply(parent.worldTransform, localTransform) : localTransform;
    const node: ModelNode = {
      id: nodes.length, parent: parent?.id ?? null, meshSlotId, localTransform, worldTransform,
      aliases, name: aliases[0] ?? `mesh:${meshSlotId}`,
    };
    nodes.push(node);
    for (const alias of new Set(aliases)) {
      const handles = subObjects.get(alias) ?? [];
      handles.push(node);
      subObjects.set(alias, handles);
    }
    const mesh = model[meshSlotId];
    if (!mesh || meshSlotId === 0) return node;

    const groups = new Map<string, { material: RenderMaterial; parts: MeshPartGeometry[] }>();
    for (const [groupIndex, group] of mesh.groups.entries()) {
      for (const part of group) {
        if (!part.indices.length) continue;
        let extra = (part.g & 8 ? 5 : 0) + (part.g & 1);
        const colour = part.primaryTexture === null || part.f & 6
          ? decodeArgb(part.descriptorExtension[extra++] ?? 0xffffffff) : WHITE;
        const shine = part.f & 8 ? (part.descriptorExtension[extra++]! >>> 24) / 255 : 0;
        if (part.f & 16) extra++;
        // fr3.exe's prelit renderer uses SUBTRACT for 0x80 (0x457d33)
        // and BLENDTEXTUREALPHA for 0x40 (0x457dd7), in that order.
        const darkLayer = part.f & 0x80 ? part.descriptorExtension[extra++] : undefined;
        const detailLayer = part.f & 0x40 ? part.descriptorExtension[extra] : undefined;
        const darkTextureIndex = darkLayer !== undefined && part.uv1 ? selectTexture(darkLayer >>> 16) : null;
        const detailUvs = part.f & 0x80 ? part.uv2 : part.uv1;
        const detailTextureIndex = detailLayer !== undefined && detailUvs ? selectTexture(detailLayer >>> 16) : null;
        const textureIndex = selectTexture(part.primaryTexture);
        const record = textureIndex === null ? undefined : archive.textures[textureIndex];
        const textureClass = record?.kind === "texture" ? record.formatClass : 1;
        const prelit = Boolean(part.g & 4) || (part.g & 0x30) === 0 && part.colors[3] !== 0;
        // fr3.exe sets both framebuffer blend factors to ONE for this flag (0x45629b).
        const additive = !shadow && Boolean(part.f & 1);
        const pass: RenderPass = shadow ? "shadow"
          : additive || groupIndex > 0 || textureClass === 3 || colour[3] < 1 ? "alpha"
          : textureClass === 2 ? "cutout" : "opaque";
        const material = { textureIndex, detailTextureIndex, colour, shine, prelit, pass,
          ...(darkTextureIndex !== null && { darkTextureIndex }), ...(additive && { additive }) };
        const key = JSON.stringify(material);
        const entry = groups.get(key) ?? { material, parts: [] };
        entry.parts.push(part);
        groups.set(key, entry);
      }
    }

    for (const { material, parts } of groups.values()) {
      const firstIndex = indices.length;
      const localBounds = emptyBounds();
      const point: Vec3 = [0, 0, 0];
      const world: Vec3 = [0, 0, 0];
      for (const part of parts) {
        const base = vertices.length / STRIDE;
        const detail = part.f & 0x80 ? part.uv2 : part.uv1;
        const dark = material.darkTextureIndex === undefined ? undefined : part.uv1;
        if (dark && !darkUvs) {
          // Zero UVs for every vertex before the first one that has them.
          darkUvs = floats(Math.max(1024, base * 4));
          darkUvs.claim(base * 2);
        }
        let at = vertices.claim(part.vertexCount * STRIDE);
        let darkAt = darkUvs ? darkUvs.claim(part.vertexCount * 2) : 0;
        const data = vertices.data;
        const uv0 = part.uv0;
        for (let v = 0; v < part.vertexCount; v++, at += STRIDE) {
          const p = v * 3, c = v * 4, uv = v * 2;
          point[0] = part.positions[p]!;
          point[1] = part.positions[p + 1]!;
          point[2] = part.positions[p + 2]!;
          expandBounds(localBounds, point);
          if (!shadow) expandBounds(bounds, transformPoint(worldTransform, point, world));
          data[at] = point[0];
          data[at + 1] = point[1];
          data[at + 2] = point[2];
          data[at + 3] = part.normals[p]!;
          data[at + 4] = part.normals[p + 1]!;
          data[at + 5] = part.normals[p + 2]!;
          data[at + 6] = part.colors[c]! / 255;
          data[at + 7] = part.colors[c + 1]! / 255;
          data[at + 8] = part.colors[c + 2]! / 255;
          data[at + 9] = part.colors[c + 3]! / 255;
          data[at + 10] = uv0?.[uv] ?? 0;
          data[at + 11] = uv0?.[uv + 1] ?? 0;
          data[at + 12] = detail?.[uv] ?? 0;
          data[at + 13] = detail?.[uv + 1] ?? 0;
          if (darkUvs) {
            darkUvs.data[darkAt++] = dark?.[uv] ?? 0;
            darkUvs.data[darkAt++] = dark?.[uv + 1] ?? 0;
          }
        }
        const partIndices = part.indices;
        let indexAt = indices.claim(partIndices.length);
        const indexData = indices.data;
        for (let i = 0; i < partIndices.length; i++) indexData[indexAt++] = base + partIndices[i]!;
      }
      const { min, max } = localBounds;
      batches.push({
        nodeId: node.id, material, firstIndex, indexCount: indices.length - firstIndex, center: centerOf(localBounds),
        halfExtent: [(max[0] - min[0]) / 2, (max[1] - min[1]) / 2, (max[2] - min[2]) / 2],
      });
    }
    return node;
  }

  function childNames(pairs: SceneChild["pairs"], child: number): string[] {
    return pairs.flatMap(([nameIndex, childIndex]) => {
      const name = names.subObjects[nameIndex];
      return childIndex === child && name ? [name.toUpperCase()] : [];
    });
  }

  function visitChild(child: SceneChild, parent: ModelNode, aliases: string[], shadow: boolean): void {
    const node = addNode(child.meshSlotId, parent, pose(child.transform), aliases, shadow);
    child.children.forEach((nested, index) => visitChild(nested, node, childNames(child.pairs, index), shadow));
  }

  function visitRoot(root: SceneRoot, parent: ModelNode | null, transform: Mat4, ancestors: ReadonlySet<number>): void {
    if (ancestors.has(root.shapeId)) throw new Error(`Cyclic XBX scene reference at shape ${root.shapeId}`);
    const name = names.shapes[root.shapeId]?.toUpperCase() ?? `SHAPE:${root.shapeId}`;
    const shadow = name.endsWith("_SHADOW");
    const node = addNode(root.meshSlotId, parent, transform, [name], shadow);

    if (root.children.kind === "inline") {
      const children = root.lodValues.length > 1 ? root.children.nodes.slice(0, 1) : root.children.nodes;
      children.forEach((child, index) => {
        const aliases = childNames(root.meshPairs, index);
        if (index === 0 && root.lodValues.length > 1 && !shadow && children[0]?.pairs.length) aliases.push("BODY");
        visitChild(child, node, aliases, shadow);
      });
    } else {
      const refs = root.lodValues.length > 1 ? root.children.references.subarray(0, 1) : root.children.references;
      refs.forEach((meshId, index) => {
        if (meshId) addNode(meshId, node, identity(), childNames(root.meshPairs, index), shadow);
      });
    }

    if (!root.secondaryRecords.length) return;
    const chain = new Set(ancestors).add(root.shapeId);
    for (const record of root.secondaryRecords) {
      const view = new DataView(record.buffer, record.byteOffset, record.byteLength);
      const target = scene.roots[view.getUint32(0, true)];
      if (!target) continue;
      // Cut-up sector vertices already include the XBX slot's X/Z origin.
      const local = name.endsWith("_CUT_UP") ? identity()
        : pose(Float32Array.from([
          view.getFloat32(8, true), view.getFloat32(12, true), view.getFloat32(16, true),
          -view.getFloat32(20, true), -view.getFloat32(24, true), -view.getFloat32(28, true),
        ]));
      visitRoot(target, node, local, chain);
    }
  }

  const requested = options.rootNames?.map(name => name.toUpperCase());
  const cutUp = names.shapes.find(name => name.toUpperCase().endsWith("_CUT_UP"));
  const defaults = cutUp ? [cutUp.toUpperCase(), cutUp.toUpperCase().replace(/_CUT_UP$/, "_OBJECTS")] : undefined;
  const active = requested ?? defaults;
  for (const root of scene.roots) {
    const name = names.shapes[root.shapeId]?.toUpperCase();
    if (!active || name && active.includes(name)) visitRoot(root, null, identity(), new Set());
  }
  const modelBounds = Number.isFinite(bounds.min[0]) ? bounds : { min: [0, 0, 0] as Vec3, max: [0, 0, 0] as Vec3 };
  const geometry: CompiledGeometry = {
    vertices: vertices.finish(), indices: indices.finish(), batches, nodes, subObjects, bounds: modelBounds,
    ...(darkUvs && { darkUvs: darkUvs.finish() }),
  };
  const merged = options.mergeStatic ? mergeStaticBatches(geometry, options.staticCellSize ?? STATIC_CELL_SIZE) : undefined;
  if (merged) geometry.static = merged;
  return geometry;
}

function isIdentity(m: Mat4): boolean {
  for (let i = 0; i < 16; i++) if (m[i] !== (i % 5 === 0 ? 1 : 0)) return false;
  return true;
}

/**
 * Merge the opaque and cutout batches of non-shadow nodes by material and XZ grid cell (see {@link StaticGeometry}).
 * Each group keeps its batches' triangles in their original order. Nodes with a non-identity world transform get
 * world-space vertex copies; a mirroring transform also swaps each triangle's winding, so the faces culled with an
 * identity model matrix are the ones the per-node draw culls. Batches whose transform has no normal matrix are left
 * out, as the per-node draw skips them too.
 */
export function mergeStaticBatches(geometry: CompiledGeometry, cellSize = STATIC_CELL_SIZE): StaticGeometry | undefined {
  const { nodes, batches, indices, vertices, darkUvs, bounds } = geometry;
  const groups = new Map<string, { material: RenderMaterial; batches: GeometryBatch[]; bounds: Bounds }>();
  const corner: Vec3 = [0, 0, 0];
  for (const batch of batches) {
    const { pass } = batch.material;
    if (pass !== "opaque" && pass !== "cutout") continue;
    const world = nodes[batch.nodeId]!.worldTransform;
    if (!mat3NormalFromMat4(world)) continue;
    const center = transformPoint(world, batch.center);
    const cellX = Math.floor((center[0] - bounds.min[0]) / cellSize);
    const cellZ = Math.floor((center[2] - bounds.min[2]) / cellSize);
    const key = `${cellX},${cellZ}|${JSON.stringify(batch.material)}`;
    let group = groups.get(key);
    if (!group) groups.set(key, group = { material: batch.material, batches: [], bounds: emptyBounds() });
    group.batches.push(batch);
    for (let i = 0; i < 8; i++) {
      for (const axis of [0, 1, 2] as const) {
        corner[axis] = batch.center[axis] + (i >> axis & 1 ? 1 : -1) * batch.halfExtent[axis];
      }
      expandBounds(group.bounds, transformPoint(world, corner));
    }
  }
  if (!groups.size) return undefined;

  const baseVertex = vertices.length / STRIDE;
  const baked = floats(1 << 16);
  const bakedDark = darkUvs ? floats(1 << 13) : undefined;
  const merged = uints(Math.max(1024, indices.length));
  const normalOut: Vec3 = [0, 0, 0];
  const out: StaticBatch[] = [];
  const point: Vec3 = [0, 0, 0];
  const position: Vec3 = [0, 0, 0];
  for (const group of groups.values()) {
    const firstIndex = indices.length + merged.length;
    for (const batch of group.batches) {
      const world = nodes[batch.nodeId]!.worldTransform;
      const end = batch.firstIndex + batch.indexCount;
      if (isIdentity(world)) {
        merged.claim(batch.indexCount);
        merged.data.set(indices.subarray(batch.firstIndex, end), merged.length - batch.indexCount);
        continue;
      }
      let low = Infinity, high = -Infinity;
      for (let i = batch.firstIndex; i < end; i++) {
        low = Math.min(low, indices[i]!);
        high = Math.max(high, indices[i]!);
      }
      const normal = mat3NormalFromMat4(world)!;
      const offset = baseVertex + baked.length / STRIDE - low;
      let out = baked.claim((high - low + 1) * STRIDE);
      let darkOut = bakedDark ? bakedDark.claim((high - low + 1) * 2) : 0;
      const data = baked.data;
      for (let v = low; v <= high; v++, out += STRIDE) {
        const at = v * STRIDE;
        point[0] = vertices[at]!;
        point[1] = vertices[at + 1]!;
        point[2] = vertices[at + 2]!;
        transformPoint(world, point, position);
        transformNormal(normal, vertices[at + 3]!, vertices[at + 4]!, vertices[at + 5]!, normalOut);
        data[out] = position[0];
        data[out + 1] = position[1];
        data[out + 2] = position[2];
        data[out + 3] = normalOut[0];
        data[out + 4] = normalOut[1];
        data[out + 5] = normalOut[2];
        data.set(vertices.subarray(at + 6, at + STRIDE), out + 6);
        if (bakedDark) {
          bakedDark.data[darkOut++] = darkUvs![v * 2]!;
          bakedDark.data[darkOut++] = darkUvs![v * 2 + 1]!;
        }
      }
      const mirrored = matrixHandedness(world) < 0;
      let indexAt = merged.claim(batch.indexCount);
      const indexData = merged.data;
      for (let i = batch.firstIndex; i < end; i += 3) {
        const a = indices[i]! + offset, b = indices[i + 1]! + offset, c = indices[i + 2]! + offset;
        indexData[indexAt++] = a;
        indexData[indexAt++] = mirrored ? c : b;
        indexData[indexAt++] = mirrored ? b : c;
      }
    }
    const { min, max } = group.bounds;
    out.push({
      material: group.material, firstIndex, indexCount: indices.length + merged.length - firstIndex,
      center: centerOf(group.bounds), halfExtent: [(max[0] - min[0]) / 2, (max[1] - min[1]) / 2, (max[2] - min[2]) / 2],
    });
  }
  return {
    vertices: baked.finish(), indices: merged.finish(), batches: out,
    ...(bakedDark && { darkUvs: bakedDark.finish() }),
  };
}

/** `normalMatrix * normal` as the vertex shader computes it (column-major 3×3). */
function transformNormal(m: Mat3, x: number, y: number, z: number, out: Vec3): Vec3 {
  out[0] = m[0]! * x + m[3]! * y + m[6]! * z;
  out[1] = m[1]! * x + m[4]! * y + m[7]! * z;
  out[2] = m[2]! * x + m[5]! * y + m[8]! * z;
  return out;
}

const MESH_VERTEX = `#version 300 es
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec4 color;
layout(location=3) in vec2 uv0;
layout(location=4) in vec2 uv1;
layout(location=5) in vec2 darkUv;
uniform mat4 model, view, projection;
uniform mat3 normalMatrix;
uniform bool projectShadow;
uniform float groundY;
out vec3 worldPosition, worldNormal;
out vec4 vertexColor;
out vec2 baseUV, detailUV, darkUV;
out float depth;
void main() {
  vec4 world = model * vec4(position, 1.0);
  if (projectShadow) world.y = groundY;
  vec4 eye = view * world;
  gl_Position = projection * eye;
  worldPosition = world.xyz;
  worldNormal = normalMatrix * normal;
  vertexColor = color;
  baseUV = uv0;
  detailUV = uv1;
  darkUV = darkUv;
  depth = eye.z;
}`;

function meshFragment(vehicle: boolean): string {
  return `#version 300 es
precision highp float;
#define VEHICLE ${vehicle ? 1 : 0}
in vec3 worldPosition, worldNormal;
in vec4 vertexColor;
in vec2 baseUV, detailUV, darkUV;
in float depth;
uniform sampler2D baseTexture, detailTexture, darkTexture;
uniform bool prelit, hasDetail, hasDark, projectShadow, additive;
uniform vec4 colour;
uniform vec3 camera, sun, tint, emissive, fogColour;
uniform float cutoff, shine;
uniform vec4 fogRange;
out vec4 pixel;
void main() {
  vec4 base = texture(baseTexture, baseUV) * colour;
  if (projectShadow) {
    pixel = vec4(0.03, 0.03, 0.04, base.a * 0.56);
    return;
  }
  if (prelit) base *= vertexColor;
  if (base.a <= cutoff) discard;
  if (hasDark) base.rgb = max(vec3(0.0), base.rgb - texture(darkTexture, darkUV).rgb);
  if (hasDetail) {
    vec4 detail = texture(detailTexture, detailUV);
    base.rgb = mix(base.rgb, detail.rgb, detail.a);
  }
  vec3 n = length(worldNormal) > 0.001 ? normalize(worldNormal) : vec3(0.0, 1.0, 0.0);
  float diffuse = max(0.0, dot(n, sun));
  vec3 hemi = mix(vec3(0.28, 0.25, 0.21), vec3(0.62, 0.68, 0.78), n.y * 0.5 + 0.5);
  vec3 lit = base.rgb * (prelit ? vec3(1.0) : hemi + diffuse * vec3(0.57, 0.54, 0.48));
#if VEHICLE
  vec3 toEye = normalize(camera - worldPosition);
  vec3 reflected = reflect(-toEye, n);
  float facing = max(0.0, dot(n, toEye));
  float fresnel = 0.08 + 0.58 * pow(1.0 - facing, 4.0);
  vec3 skyReflection = mix(fogColour, vec3(0.48, 0.68, 0.93), smoothstep(-0.08, 0.78, reflected.y));
  float specular = pow(max(0.0, dot(n, normalize(sun + toEye))), mix(16.0, 96.0, shine));
  lit = lit * mix(vec3(1.0), tint, smoothstep(0.0, 0.35, shine));
  lit = mix(lit, skyReflection, shine * fresnel) + vec3(specular * shine) + emissive * base.rgb;
#endif
  float travel = max(0.0, depth - fogRange.x);
  float extent = max(fogRange.y - fogRange.x, 0.001);
  float haze = fogRange.w > 0.5 ? 1.0 - exp(-fogRange.z * travel / extent)
    : fogRange.z * clamp(travel / extent, 0.0, 1.0);
  pixel = vec4(mix(lit, additive ? vec3(0.0) : fogColour, clamp(haze, 0.0, 1.0)), base.a);
}`;
}

const SKY_VERTEX = `#version 300 es
out vec2 ndc;
void main() {
  ndc = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2) * 2.0 - 1.0;
  gl_Position = vec4(ndc, 1.0, 1.0);
}`;
const SKY_FRAGMENT = `#version 300 es
precision highp float;
in vec2 ndc;
uniform mat4 inverseViewProjection;
uniform vec3 camera, horizon, zenith;
out vec4 pixel;
void main() {
  vec4 farPoint = inverseViewProjection * vec4(ndc, 1.0, 1.0);
  vec3 ray = normalize(farPoint.xyz - camera * farPoint.w);
  pixel = vec4(mix(horizon, zenith, smoothstep(-0.035, 0.72, ray.y)), 1.0);
}`;
const SHADOW_VERTEX = `#version 300 es
uniform mat4 model, viewProjection;
out vec2 uv;
void main() {
  uv = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0 - 1.0;
  gl_Position = viewProjection * model * vec4(uv.x, 0.0, uv.y, 1.0);
}`;
const SHADOW_FRAGMENT = `#version 300 es
precision highp float;
in vec2 uv;
out vec4 pixel;
void main() {
  pixel = vec4(0.02, 0.02, 0.03, 0.50 * (1.0 - smoothstep(0.30, 1.0, length(uv))));
}`;

/** Most vertices a {@link SceneRibbon} may hold (the ribbon program reads them from a uniform array). */
export const MAX_RIBBON_VERTICES = 96;
const RIBBON_VERTEX = `#version 300 es
uniform mat4 viewProjection;
uniform vec3 points[${MAX_RIBBON_VERTICES}];
void main() {
  gl_Position = viewProjection * vec4(points[gl_VertexID], 1.0);
}`;
const RIBBON_FRAGMENT = `#version 300 es
precision highp float;
uniform vec4 colour;
out vec4 pixel;
void main() {
  pixel = colour;
}`;

/**
 * A flat-coloured strip on the road, drawn after the opaque world and before alpha geometry: world-space triangle-strip
 * vertices (left, right, left, right, ...) as x, y, z triples, at most {@link MAX_RIBBON_VERTICES} of them. The RACELINE
 * racing-line marker (`buildRibbonStrip`).
 */
export interface SceneRibbon {
  readonly vertices: Float32Array;
  /** Linear RGBA in 0..1; alpha blends over the road. */
  readonly colour: Rgba;
}

/** RGB read from the environment config, in byte units. */
export type FogConfig = ({ color: Rgb } | { colour: Rgb }) & {
  density: number;
  mode?: "linear" | "exp";
  start?: number;
  end?: number;
  sunDirection?: Rgb;
  skyColor?: Rgb;
};

/** Read a FOG: density r g b directive. */
export function parseFogConfig(config: string): FogConfig | null {
  const fields = /^\s*FOG\s*:\s*([^\r\n]+)/im.exec(config)?.[1]?.trim().split(/\s+/).slice(0, 4).map(Number);
  if (!fields || fields.length < 4 || !fields.every(Number.isFinite)) return null;
  return { density: Math.max(0, fields[0]!), color: [fields[1]!, fields[2]!, fields[3]!] };
}

let nextModelId = 0;

export class CompiledModel {
  private disposed = false;
  /** Orders the opaque draws of different models. */
  readonly id = nextModelId++;

  constructor(
    readonly geometry: CompiledGeometry,
    readonly vao: WebGLVertexArrayObject,
    readonly textures: readonly (WebGLTexture | null)[],
    private readonly cleanup: () => void,
  ) {}

  get isDisposed(): boolean { return this.disposed; }
  get bounds(): Bounds { return this.geometry.bounds; }
  get subObjects(): CompiledGeometry["subObjects"] { return this.geometry.subObjects; }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.cleanup();
  }
}

/**
 * The per-node batches a model draws at its own static pose (no instance transform, node overrides or hidden nodes,
 * not a car), in batch order: each with its node's world transform and its world-space centre. `collect` walked every
 * node and transformed every batch centre on every frame to arrive at this same list; it depends only on the model.
 */
interface StaticPoseDraws {
  readonly batches: GeometryBatch[];
  readonly transforms: Mat4[];
  readonly centers: Vec3[];
}
const staticPoseDrawCache = new WeakMap<CompiledGeometry, StaticPoseDraws>();

/** {@link StaticPoseDraws} of `geometry`, built on first use. */
function staticPoseDraws(geometry: CompiledGeometry): StaticPoseDraws {
  let cached = staticPoseDrawCache.get(geometry);
  if (cached) return cached;
  const { nodes, batches } = geometry;
  // As collect's node walk with no car, no overrides and no hidden nodes: a node is drawn at its world transform when
  // its parent was reached earlier in the walk (every parent precedes its children, so that is every node).
  const transforms: (Mat4 | undefined)[] = [];
  for (const node of nodes) {
    transforms[node.id] = undefined;
    const parent = node.parent === null ? BASE_TRANSFORM : transforms[node.parent];
    if (parent) transforms[node.id] = node.worldTransform;
  }
  const merged = geometry.static !== undefined;
  cached = { batches: [], transforms: [], centers: [] };
  for (const batch of batches) {
    const transform = transforms[batch.nodeId];
    const { pass } = batch.material;
    if (!transform || pass === "shadow" || merged && (pass === "opaque" || pass === "cutout")) continue;
    cached.batches.push(batch);
    cached.transforms.push(transform);
    cached.centers.push(transformPoint(transform, batch.center, [0, 0, 0]));
  }
  staticPoseDrawCache.set(geometry, cached);
  return cached;
}

export interface ModelInstance {
  model: CompiledModel;
  transform?: Mat4;
  /** Additional local poses for named or otherwise animated nodes, keyed by node ID. */
  nodeTransforms?: ReadonlyMap<number, Mat4>;
  hiddenNodes?: ReadonlySet<number>;
}
export interface CarInstance extends ModelInstance {
  wheelSpeed?: number;
  wheelMovingThreshold?: number;
  wheelSpin?: number;
  steeringAngle?: number;
  headlights?: boolean;
  braking?: boolean;
  reversing?: boolean;
  paintTint?: Rgb;
  exhaust?: boolean;
  /** World-space ground height under the car. */
  groundY?: number;
}

function matrixHandedness(m: Mat4): number {
  const a = m[0]!, b = m[4]!, c = m[8]!;
  return a * (m[5]! * m[10]! - m[9]! * m[6]!) - b * (m[1]! * m[10]! - m[9]! * m[2]!)
    + c * (m[1]! * m[6]! - m[5]! * m[2]!);
}

type Plane = [number, number, number, number];

/** The six clip planes of a view-projection matrix, written into `out` (six reused planes). */
function frustumPlanes(matrix: Mat4, out: Plane[]): Plane[] {
  // Clip-space limits are -w <= x, y, z <= w.
  for (let axis = 0; axis < 3; axis++) {
    for (let side = 0; side < 2; side++) {
      const sign = side === 0 ? 1 : -1;
      const plane = out[axis * 2 + side] ??= [0, 0, 0, 0];
      plane[0] = matrix[3]! + sign * matrix[axis]!;
      plane[1] = matrix[7]! + sign * matrix[axis + 4]!;
      plane[2] = matrix[11]! + sign * matrix[axis + 8]!;
      plane[3] = matrix[15]! + sign * matrix[axis + 12]!;
    }
  }
  out.length = 6;
  return out;
}

function outsideFrustum(planes: readonly Rgba[], world: Mat4, center: Vec3, halfExtent: Vec3): boolean {
  for (let i = 0; i < planes.length; i++) {
    const plane = planes[i]!;
    const x = plane[0], y = plane[1], z = plane[2], w = plane[3];
    const distance = x * center[0] + y * center[1] + z * center[2] + w;
    const radius = Math.abs(x * world[0]! + y * world[1]! + z * world[2]!) * halfExtent[0]
      + Math.abs(x * world[4]! + y * world[5]! + z * world[6]!) * halfExtent[1]
      + Math.abs(x * world[8]! + y * world[9]! + z * world[10]!) * halfExtent[2];
    if (distance < -radius) return true;
  }
  return false;
}

/** A 0–255 colour as 0–1 floats, written into `out`. */
function byteRgbInto(rgb: Rgb, out: Float32Array): void {
  out[0] = clamp(rgb[0] / 255, 0, 1);
  out[1] = clamp(rgb[1] / 255, 0, 1);
  out[2] = clamp(rgb[2] / 255, 0, 1);
}

const DEFAULT_SKY: Rgb = [81, 140, 202];
const EMPTY_INSTANCES: readonly ModelInstance[] = [];

/** Alpha draws back to front: `b.depth - a.depth` as -1, 0 or 1, the same order (a whole number is never boxed). */
function compareFarthestFirst(a: SceneDraw, b: SceneDraw): number {
  return b.depth > a.depth ? 1 : b.depth < a.depth ? -1 : 0;
}

const DEFAULT_FOG: FogConfig = { density: 0, color: [179, 191, 209] };
const SUN: Rgb = [-0.46, 0.74, -0.49];
const WHITE_RGB: Rgb = [1, 1, 1];
const BLACK: Rgb = [0, 0, 0];
const BASE_TRANSFORM = identity();
const BRAKE_LIGHT_EMISSIVE: Rgb = [1.1, 0.15, 0.07];
const LAMP_EMISSIVE: Rgb = [0.85, 0.81, 0.65];

/** A car node name parsed as a light switch (`HEADLIGHTS_ON`), with the name of its opposite state. */
interface LightNode {
  kind: string;
  on: boolean;
  opposite: string;
}
/** Parsed light names by node name (null: not a light), so a frame runs no regex match per car node. */
const lightNodes = new Map<string, LightNode | null>();
function lightNode(name: string): LightNode | null {
  let light = lightNodes.get(name);
  if (light === undefined) {
    const match = LIGHTS.exec(name);
    light = match ? { kind: match[1]!, on: match[2] === "ON", opposite: `${match[1]}_${match[2] === "ON" ? "OFF" : "ON"}` } : null;
    lightNodes.set(name, light);
  }
  return light;
}

const MESH_UNIFORMS = [
  "model", "view", "projection", "normalMatrix", "projectShadow", "groundY", "baseTexture", "detailTexture",
  "prelit", "hasDetail", "colour", "camera", "sun", "tint", "emissive", "fogColour", "cutoff", "shine", "fogRange",
  "additive", "darkTexture", "hasDark",
] as const;
type Pipeline<T extends string> = { program: WebGLProgram; uniforms: Record<T, WebGLUniformLocation | null> };
type MeshPipeline = Pipeline<typeof MESH_UNIFORMS[number]>;
interface SceneDraw {
  model: CompiledModel;
  batch: Pick<GeometryBatch, "material" | "firstIndex" | "indexCount">;
  transform: Mat4;
  car?: CarInstance;
  emissive: Rgb;
  depth: number;
}

/**
 * Per-frame buffers `drawFrame` reuses: the draw records, the pass lists, the node matrices of cars and nodes with
 * overrides, and the collect bookkeeping. Each is valid for one frame; `drawFrame` resets them at its start and drops
 * the draw records' references when it ends.
 */
class FrameScratch {
  readonly draws: SceneDraw[] = [];
  drawCount = 0;
  readonly opaque: SceneDraw[] = [];
  readonly alpha: SceneDraw[] = [];
  readonly shadow: SceneDraw[] = [];
  /** Merge space for sorting the sections. */
  readonly sortBuffer: SceneDraw[] = [];
  private readonly matrices: Mat4[] = [];
  private matrixCount = 0;
  readonly planes: Plane[] = [];
  readonly transforms: (Mat4 | undefined)[] = [];
  readonly emissions: Rgb[] = [];
  readonly steered: boolean[] = [];
  readonly wheel = new Float32Array(16);
  readonly normal = new Float32Array(9);
  readonly shadowModel = new Float32Array(16);
  /** The value argument of `setScalar`. */
  readonly scalarArg = new Float64Array(1);
  readonly shadowCenter: Vec3 = [0, 0, 0];
  readonly shadowFootprint: Vec3 = [0, 0, 0];
  readonly center: Vec3 = [0, 0, 0];

  /** The frame's view and projection, and scratch for its derived matrices, camera and per-frame uniform vectors. */
  view: Mat4 = new Float32Array(16);
  projection: Mat4 = new Float32Array(16);
  readonly inverseView = new Float32Array(16);
  readonly viewProjection = new Float32Array(16);
  readonly inverseViewProjection = new Float32Array(16);
  readonly camera: Vec3 = [0, 0, 0];
  readonly cameraUniform = new Float32Array(3);
  readonly horizon = new Float32Array(3);
  readonly zenith = new Float32Array(3);
  readonly sun = new Float32Array(3);
  readonly fogRange = new Float32Array(4);
  /** One float, three and four for per-draw uniforms: uniform*fv from a typed array passes WebGL no numbers to box. */
  readonly uniform1 = new Float32Array(1);
  readonly uniform3 = new Float32Array(3);
  readonly uniform4 = new Float32Array(4);
  /** The bare track model of `drawFrame(…, track: CompiledModel)`, as the one-instance list `collect` walks. */
  readonly trackInstance: { model: CompiledModel } = { model: null as unknown as CompiledModel };
  readonly trackInstances: readonly ModelInstance[] = [this.trackInstance];

  begin(): void {
    this.drawCount = this.matrixCount = 0;
  }

  /** A node matrix distinct from every other one handed out this frame (draws compare transforms by identity). */
  matrix(): Mat4 {
    return this.matrices[this.matrixCount++] ??= new Float32Array(16);
  }

  /** The `depth` argument of `draw`, passed through this array so the number is not boxed on each call. */
  readonly depthArg = new Float64Array(1);

  /** Record a draw at view depth `depthArg[0]`. */
  draw(model: CompiledModel, batch: SceneDraw["batch"], transform: Mat4, car: CarInstance | undefined, emissive: Rgb): SceneDraw {
    const depth = this.depthArg[0]!;
    const draw = this.draws[this.drawCount++] ??= { model, batch, transform, car, depth, emissive };
    draw.model = model;
    draw.batch = batch;
    draw.transform = transform;
    draw.car = car;
    draw.depth = depth;
    draw.emissive = emissive;
    return draw;
  }

  /** Drop references from the draw records so they cannot keep a disposed model or a stale car alive. */
  end(): void {
    for (let i = 0; i < this.drawCount; i++) {
      const draw = this.draws[i]!;
      draw.car = undefined;
      (draw as { model: CompiledModel | null }).model = null;
      (draw as { batch: SceneDraw["batch"] | null }).batch = null;
    }
    (this.trackInstance as { model: CompiledModel | null }).model = null;
    // Keep the backing stores for the next frame (the sections are overwritten, not emptied: emptying an array drops
    // its backing store, and every frame then regrew it); only drop the matrices they reference.
    // A plain loop: Array.prototype.fill allocated on every call here (~3 MB per bench run).
    const transforms = this.transforms;
    for (let i = 0, n = transforms.length; i < n; i++) transforms[i] = undefined;
  }
}

/** Per-program uniform values set by the current frame's draws, to skip unchanged ones. */
interface UniformState {
  transform: Mat4 | undefined;
  prelit: boolean | undefined;
  additive: boolean | undefined;
  projectShadow: boolean | undefined;
  groundY: number;
  colour: Rgba | undefined;
  tint: Rgb | undefined;
  emissive: Rgb | undefined;
  shine: number;
  cutoff: number;
  hasDetail: boolean | undefined;
  hasDark: boolean | undefined;
}

/**
 * Every field present (numbers as NaN, so the first draw still sets them): one stable shape whose number fields are
 * stored unboxed.
 */
function newUniformState(): UniformState {
  return {
    transform: undefined, prelit: undefined, additive: undefined, projectShadow: undefined, groundY: NaN,
    colour: undefined, tint: undefined, emissive: undefined, shine: NaN, cutoff: NaN, hasDetail: undefined,
    hasDark: undefined,
  };
}

/** Forget every value, as at the start of a frame. */
function resetUniformState(set: UniformState): void {
  set.transform = undefined;
  set.prelit = undefined;
  set.additive = undefined;
  set.projectShadow = undefined;
  set.groundY = set.shine = set.cutoff = canonicalNaN[0]!;
  set.colour = undefined;
  set.tint = undefined;
  set.emissive = undefined;
  set.hasDetail = undefined;
  set.hasDark = undefined;
}
const canonicalNaN = new Float64Array([NaN]);
/** GL bindings set by the current frame's draws. */
interface DrawState {
  vao: WebGLVertexArrayObject | null;
  frontFace: GLenum;
  textures: (WebGLTexture | null | undefined)[];
  /**
   * The per-draw uniform values each mesh pipeline holds. Kept across frames; reset on the pipeline's first draw of a
   * frame (its `…Used` flag still false), so every value is set again then, as with a fresh object.
   */
  worldUniforms: UniformState;
  vehicleUniforms: UniformState;
  worldUsed: boolean;
  vehicleUsed: boolean;
  /** Per-frame uniforms, set on each mesh pipeline's first draw of the frame. */
  frame: FrameScratch | undefined;
}

function sameValues(a: ArrayLike<number> | undefined, b: ArrayLike<number>): boolean {
  if (!a || a.length !== b.length) return false;
  for (let i = 0; i < b.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

const NO_FLOATS = new Float32Array(0);
const NO_INDICES = new Uint32Array(0);

/**
 * The drawing layout of an uploaded geometry: the same nodes, batches, sub-objects and bounds, with empty vertex,
 * index and dark-UV arrays, so the CPU copies (≈10–20 MB for a track) can be collected once the GPU has them.
 */
function withoutBuffers(geometry: CompiledGeometry): CompiledGeometry {
  const { darkUvs: _dark, static: merged, ...rest } = geometry;
  const layout: CompiledGeometry = { ...rest, vertices: NO_FLOATS, indices: NO_INDICES };
  if (merged) {
    const { darkUvs: _mergedDark, ...mergedRest } = merged;
    layout.static = { ...mergedRest, vertices: NO_FLOATS, indices: NO_INDICES };
  }
  return layout;
}

/** Opaque draws in pipeline, model and texture order, so consecutive draws share bindings. */
/**
 * Sort `items[0..count)` in place, stably (equal items keep their order, as with Array.prototype.sort), using `buffer`
 * as merge space. Insertion-sorts runs of 8, then merges bottom-up; allocates only when `buffer` must grow.
 */
export function stableSort<T>(items: T[], count: number, compare: (a: T, b: T) => number, buffer: T[]): void {
  const RUN = 8;
  for (let start = 0; start < count; start += RUN) {
    const end = Math.min(start + RUN, count);
    for (let i = start + 1; i < end; i++) {
      const item = items[i]!;
      let j = i - 1;
      while (j >= start && compare(items[j]!, item) > 0) {
        items[j + 1] = items[j]!;
        j--;
      }
      items[j + 1] = item;
    }
  }
  let from = items, to = buffer;
  for (let width = RUN; width < count; width *= 2) {
    for (let left = 0; left < count; left += 2 * width) {
      const middle = Math.min(left + width, count), right = Math.min(left + 2 * width, count);
      let i = left, j = middle, k = left;
      while (i < middle && j < right) to[k++] = compare(from[j]!, from[i]!) < 0 ? from[j++]! : from[i++]!;
      while (i < middle) to[k++] = from[i++]!;
      while (j < right) to[k++] = from[j++]!;
    }
    const swap = from;
    from = to;
    to = swap;
  }
  if (from !== items) for (let i = 0; i < count; i++) items[i] = from[i]!;
}

function compareOpaque(a: SceneDraw, b: SceneDraw): number {
  const ma = a.batch.material, mb = b.batch.material;
  return Number(Boolean(a.car)) - Number(Boolean(b.car)) || a.model.id - b.model.id
    || (ma.textureIndex ?? -1) - (mb.textureIndex ?? -1) || (ma.detailTextureIndex ?? -1) - (mb.detailTextureIndex ?? -1)
    || (ma.darkTextureIndex ?? -1) - (mb.darkTextureIndex ?? -1);
}

export class SceneRenderer {
  private readonly world: MeshPipeline;
  private readonly vehicle: MeshPipeline;
  private readonly sky: Pipeline<"inverseViewProjection" | "camera" | "horizon" | "zenith">;
  private readonly shadow: Pipeline<"model" | "viewProjection">;
  /** Built on the first ribbon draw, so races without one compile nothing extra. */
  private ribbon?: Pipeline<"viewProjection" | "points" | "colour">;
  private readonly white: WebGLTexture;
  private readonly emptyVao: WebGLVertexArrayObject;
  private readonly models = new Set<CompiledModel>();
  private disposed = false;
  private readonly state: DrawState = {
    vao: null, frontFace: 0, textures: [], worldUniforms: newUniformState(), vehicleUniforms: newUniformState(),
    worldUsed: false, vehicleUsed: false, frame: undefined,
  };
  /** The handedness of the current frame's view matrix (`matrixHandedness(view)`). */
  private viewSign = 1;
  private readonly frame = new FrameScratch();

  constructor(private readonly context: GlContext) {
    const owned: WebGLProgram[] = [];
    try {
      const make = <T extends string>(vertex: string, fragment: string, names: readonly T[]): Pipeline<T> => {
        const program = context.createProgram(vertex, fragment);
        owned.push(program);
        return { program, uniforms: Object.fromEntries(names.map(name =>
          [name, context.gl.getUniformLocation(program, name)])) as Pipeline<T>["uniforms"] };
      };
      this.world = make(MESH_VERTEX, meshFragment(false), MESH_UNIFORMS);
      this.vehicle = make(MESH_VERTEX, meshFragment(true), MESH_UNIFORMS);
      this.sky = make(SKY_VERTEX, SKY_FRAGMENT, ["inverseViewProjection", "camera", "horizon", "zenith"]);
      this.shadow = make(SHADOW_VERTEX, SHADOW_FRAGMENT, ["model", "viewProjection"]);
      this.emptyVao = context.createVertexArray();
      try {
        this.white = context.uploadRgba(1, 1, new Uint8Array([255, 255, 255, 255]));
      } catch (error) {
        context.release(this.emptyVao);
        throw error;
      }
    } catch (error) {
      owned.forEach(program => context.release(program));
      throw error;
    }
  }

  compileModel(model: XbxModel, textures: TextureArchive, names: BinInfo, scene: SceneDatabase, options?: CompileOptions): CompiledModel {
    return this.uploadModel(compileModelGeometry(model, textures, names, scene, options), textures);
  }

  uploadModel(geometry: CompiledGeometry, archive: TextureArchive): CompiledModel {
    if (this.disposed) throw new Error("Scene renderer has been disposed");
    const gl = this.context.gl;
    const vao = this.context.createVertexArray();
    const owned: (WebGLBuffer | WebGLTexture | WebGLVertexArrayObject)[] = [vao];
    const release = () => owned.forEach(resource => this.context.release(resource));
    try {
      const vertexBuffer = this.context.createBuffer();
      owned.push(vertexBuffer);
      const indexBuffer = this.context.createBuffer();
      owned.push(indexBuffer);
      const merged = geometry.static;
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, vertexBuffer);
      this.context.bufferParts(gl.ARRAY_BUFFER, geometry.vertices, merged?.vertices, gl.STATIC_DRAW);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indexBuffer);
      this.context.bufferParts(gl.ELEMENT_ARRAY_BUFFER, geometry.indices, merged?.indices, gl.STATIC_DRAW);
      let offset = 0;
      [3, 3, 4, 2, 2].forEach((size, location) => {
        gl.enableVertexAttribArray(location);
        gl.vertexAttribPointer(location, size, gl.FLOAT, false, STRIDE * 4, offset * 4);
        offset += size;
      });
      if (geometry.darkUvs) {
        const darkUvBuffer = this.context.createBuffer();
        owned.push(darkUvBuffer);
        gl.bindBuffer(gl.ARRAY_BUFFER, darkUvBuffer);
        this.context.bufferParts(gl.ARRAY_BUFFER, geometry.darkUvs, merged?.darkUvs, gl.STATIC_DRAW);
        gl.enableVertexAttribArray(5);
        gl.vertexAttribPointer(5, 2, gl.FLOAT, false, 0, 0);
      }
      const textures: (WebGLTexture | null)[] = Array.from({ length: archive.textures.length }, () => null);
      const used = new Set(geometry.batches.flatMap(({ material }) =>
        [material.textureIndex, material.detailTextureIndex, material.darkTextureIndex ?? null]));
      for (const index of used) {
        if (index === null || !archive.textures[index]) continue;
        const texture = this.context.uploadTexture(archive.textures[index]!);
        textures[index] = texture;
        if (texture) owned.push(texture);
      }
      // The GPU holds the vertex and index data now: the model keeps only what drawing reads (nodes, batches, bounds).
      // A lost context reloads the page, so nothing re-uploads from these copies.
      const compiled = new CompiledModel(withoutBuffers(geometry), vao, textures, () => {
        release();
        this.models.delete(compiled);
      });
      this.models.add(compiled);
      return compiled;
    } catch (error) {
      release();
      throw error;
    } finally {
      gl.bindVertexArray(null);
      gl.bindBuffer(gl.ARRAY_BUFFER, null);
    }
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    for (const model of this.models) model.dispose();
    for (const pipeline of [this.world, this.vehicle, this.sky, this.shadow]) this.context.release(pipeline.program);
    if (this.ribbon) this.context.release(this.ribbon.program);
    this.context.release(this.white);
    this.context.release(this.emptyVao);
  }

  private collect(instance: ModelInstance, view: Mat4, planes: readonly Rgba[], car?: CarInstance): void {
    const { model } = instance;
    if (model.isDisposed) return;
    const frame = this.frame;
    const { nodes, batches, subObjects } = model.geometry;
    // Indexed by node id. Every node's entries are written (or cleared) before any child reads them, so the arrays are
    // overwritten rather than emptied per instance: truncating them dropped their backing stores, and every instance
    // then regrew all three.
    const { transforms, emissions, steered } = frame;
    const moving = Math.abs(car?.wheelSpeed ?? 0) >= (car?.wheelMovingThreshold ?? 12);
    const hasWheelAlternative = subObjects.has("WHEEL_STATIC") && subObjects.has("WHEEL_MOVING");
    const rootMatrix = instance.transform ?? BASE_TRANSFORM;
    const useStaticPoses = !car && rootMatrix === BASE_TRANSFORM && !instance.nodeTransforms;
    if (useStaticPoses && !instance.hiddenNodes) {
      this.collectStaticPose(model, view, planes);
      return;
    }
    for (let n = 0; n < nodes.length; n++) {
      const node = nodes[n]!;
      transforms[node.id] = undefined;
      const parent = node.parent === null ? rootMatrix : transforms[node.parent];
      if (!parent || instance.hiddenNodes?.has(node.id)) continue;
      let local = node.localTransform;
      let emissive = node.parent === null ? BLACK : emissions[node.parent] ?? BLACK;
      let parentSteered = node.parent !== null && Boolean(steered[node.parent]);
      if (car) {
        const name = node.name;
        if (hasWheelAlternative && (name === "WHEEL_STATIC" && moving || name === "WHEEL_MOVING" && !moving)) continue;
        if (EXHAUST.test(name) && !car.exhaust) continue;
        const light = lightNode(name);
        if (light) {
          const enabled = light.kind === "HEADLIGHTS" ? car.headlights : light.kind === "BRAKE_LIGHTS" ? car.braking : car.reversing;
          const on = light.on;
          if (Boolean(enabled) !== on && subObjects.has(light.opposite)) continue;
          if (on && enabled) emissive = light.kind === "BRAKE_LIGHTS" ? BRAKE_LIGHT_EMISSIVE : LAMP_EMISSIVE;
        }
        if (WHEEL.test(name) || HUB.test(name)) {
          const spin = WHEEL.test(name) ? car.wheelSpin ?? 0 : 0;
          const steer = !parentSteered && name.includes("_FRONT_") ? car.steeringAngle ?? 0 : 0;
          if (spin || steer) local = multiply(local, fromEulerYXZ(steer, spin, 0, frame.wheel), frame.matrix());
          parentSteered ||= steer !== 0;
        }
      }
      const override = instance.nodeTransforms?.get(node.id);
      if (override) local = multiply(local, override, frame.matrix());
      transforms[node.id] = useStaticPoses ? node.worldTransform : multiply(parent, local, frame.matrix());
      emissions[node.id] = emissive;
      steered[node.id] = parentSteered;
    }
    const center = frame.center;
    for (let b = 0; b < batches.length; b++) {
      const batch = batches[b]!;
      const transform = transforms[batch.nodeId];
      const { pass } = batch.material;
      if (!transform || pass === "shadow" && !car) continue;
      transformPoint(transform, batch.center, center);
      if (batch.material.pass !== "shadow" && outsideFrustum(planes, transform, center, batch.halfExtent)) continue;
      frame.depthArg[0] = view[2]! * center[0] + view[6]! * center[1] + view[10]! * center[2] + view[14]!;
      frame.draw(model, batch, transform, car, emissions[batch.nodeId] ?? BLACK);
    }
  }

  /**
   * {@link collect} for a model at its own static pose: the merged batches, then the per-node ones its cached
   * {@link StaticPoseDraws} lists, recorded exactly as the general walk records them.
   */
  private collectStaticPose(model: CompiledModel, view: Mat4, planes: readonly Rgba[]): void {
    const frame = this.frame;
    const merged = model.geometry.static;
    if (merged) {
      const mergedBatches = merged.batches;
      for (let b = 0; b < mergedBatches.length; b++) {
        const batch = mergedBatches[b]!;
        if (outsideFrustum(planes, BASE_TRANSFORM, batch.center, batch.halfExtent)) continue;
        frame.depthArg[0] = view[2]! * batch.center[0] + view[6]! * batch.center[1] + view[10]! * batch.center[2] + view[14]!;
        frame.draw(model, batch, BASE_TRANSFORM, undefined, BLACK);
      }
    }
    const { batches, transforms, centers } = staticPoseDraws(model.geometry);
    for (let b = 0; b < batches.length; b++) {
      const batch = batches[b]!, transform = transforms[b]!, center = centers[b]!;
      if (outsideFrustum(planes, transform, center, batch.halfExtent)) continue;
      frame.depthArg[0] = view[2]! * center[0] + view[6]! * center[1] + view[10]! * center[2] + view[14]!;
      frame.draw(model, batch, transform, undefined, BLACK);
    }
  }

  /** Render to a pixel rectangle measured from the drawing buffer's top-left corner. */
  renderScene(
    viewMat: Mat4, projMat: Mat4, track: CompiledModel | ModelInstance | readonly ModelInstance[] | null,
    cars: readonly CarInstance[], fogConfig: FogConfig = DEFAULT_FOG, viewport?: ViewportRect, ribbon?: SceneRibbon,
  ): void {
    const gl = this.context.gl;
    this.drawFrame(viewMat, projMat, track, cars, fogConfig,
      viewport ?? { x: 0, y: 0, width: gl.drawingBufferWidth, height: gl.drawingBufferHeight }, gl.drawingBufferHeight,
      true, ribbon);
  }

  private drawFrame(
    view: Mat4, projection: Mat4, track: CompiledModel | ModelInstance | readonly ModelInstance[] | null,
    cars: readonly CarInstance[], fog: FogConfig, viewport: ViewportRect, canvasHeight: number, sky = true,
    ribbon?: SceneRibbon,
  ): void {
    if (this.disposed) throw new Error("Scene renderer has been disposed");
    const gl = this.context.gl;
    const x = Math.round(viewport.x), top = Math.round(viewport.y);
    const width = Math.round(viewport.x + viewport.width) - x;
    const height = Math.round(viewport.y + viewport.height) - top;
    if (width <= 0 || height <= 0) return;
    const y = canvasHeight - top - height;
    const frame = this.frame;
    const inverseView = invert(view, frame.inverseView);
    const viewProjection = multiply(projection, view, frame.viewProjection);
    const inverseViewProjection = invert(viewProjection, frame.inverseViewProjection);
    if (!inverseView || !inverseViewProjection) throw new Error("Scene view and projection must be invertible");
    const camera = frame.camera;
    camera[0] = inverseView[12]!;
    camera[1] = inverseView[13]!;
    camera[2] = inverseView[14]!;
    frame.cameraUniform.set(camera);
    frame.view = view;
    frame.projection = projection;
    this.viewSign = matrixHandedness(view);
    byteRgbInto("color" in fog ? fog.color : fog.colour, frame.horizon);
    byteRgbInto(fog.skyColor ?? DEFAULT_SKY, frame.zenith);
    const sun = fog.sunDirection ?? SUN;
    const sunLength = hypot3(sun[0], sun[1], sun[2]) || 1;
    frame.sun[0] = sun[0] / sunLength;
    frame.sun[1] = sun[1] / sunLength;
    frame.sun[2] = sun[2] / sunLength;
    const fogRange = frame.fogRange;
    fogRange[0] = fog.start ?? 45;
    fogRange[1] = fog.end ?? 550;
    fogRange[2] = fog.density;
    fogRange[3] = fog.mode === "exp" ? 1 : 0;
    frame.begin();
    let world: readonly ModelInstance[] = EMPTY_INSTANCES;
    if (track instanceof CompiledModel) {
      frame.trackInstance.model = track;
      world = frame.trackInstances;
    } else if (track) {
      world = "model" in track ? [track] : track;
    }
    const planes = frustumPlanes(viewProjection, frame.planes);
    for (let i = 0; i < world.length; i++) this.collect(world[i]!, view, planes);
    for (let i = 0; i < cars.length; i++) this.collect(cars[i]!, view, planes, cars[i]);

    const { opaque, alpha, shadow } = frame;
    let opaqueCount = 0, alphaCount = 0, shadowCount = 0;
    for (let i = 0; i < frame.drawCount; i++) {
      const draw = frame.draws[i]!;
      const pass = draw.batch.material.pass;
      if (pass === "opaque" || pass === "cutout") opaque[opaqueCount++] = draw;
      else if (pass === "alpha") alpha[alphaCount++] = draw;
      else shadow[shadowCount++] = draw;
    }
    // The sections keep stale tail entries past their counts (truncating them dropped their backing stores), and are
    // sorted with a stable merge sort into a reused buffer: Array.prototype.sort copied each array on every call. Both
    // are stable, so the order is the one sort() gave.
    stableSort(opaque, opaqueCount, compareOpaque, frame.sortBuffer);
    stableSort(alpha, alphaCount, compareFarthestFirst, frame.sortBuffer);
    const state = this.state;
    state.vao = null;
    state.frontFace = 0;
    // Overwritten, not truncated (truncating dropped the backing store, regrown every frame).
    for (let i = 0; i < state.textures.length; i++) state.textures[i] = undefined;
    state.worldUsed = false;
    state.vehicleUsed = false;
    state.frame = frame;

    const context = this.context;
    const previousViewport = context.currentViewport(), previousScissor = context.currentScissor();
    const viewportX = previousViewport[0]!, viewportY = previousViewport[1]!;
    const viewportWidth = previousViewport[2]!, viewportHeight = previousViewport[3]!;
    const scissorX = previousScissor[0]!, scissorY = previousScissor[1]!;
    const scissorWidth = previousScissor[2]!, scissorHeight = previousScissor[3]!;
    const scissorEnabled = gl.isEnabled(gl.SCISSOR_TEST);
    context.viewport(x, y, width, height);
    gl.enable(gl.SCISSOR_TEST);
    context.scissor(x, y, width, height);
    gl.colorMask(true, true, true, true);
    gl.depthMask(true);
    gl.clearDepth(1);
    gl.clear(gl.DEPTH_BUFFER_BIT);

    try {
      gl.disable(gl.DEPTH_TEST);
      gl.disable(gl.CULL_FACE);
      gl.disable(gl.BLEND);
      gl.bindVertexArray(this.emptyVao);
      // The sky pass paints every pixel of the viewport; overlays (the CAR.UI turntable) skip it so the UI
      // already drawn underneath stays visible.
      if (sky) {
        this.context.useProgram(this.sky.program);
        gl.uniformMatrix4fv(this.sky.uniforms.inverseViewProjection, false, inverseViewProjection);
        gl.uniform3fv(this.sky.uniforms.camera, frame.cameraUniform);
        gl.uniform3fv(this.sky.uniforms.horizon, frame.horizon);
        gl.uniform3fv(this.sky.uniforms.zenith, frame.zenith);
        this.context.drawArrays(gl.TRIANGLES, 0, 3);
      }

      gl.enable(gl.DEPTH_TEST);
      gl.depthFunc(gl.LEQUAL);
      gl.enable(gl.CULL_FACE);
      gl.cullFace(gl.BACK);
      for (let i = 0; i < opaqueCount; i++) this.drawMesh(opaque[i]!);

      gl.enable(gl.BLEND);
      gl.blendEquation(gl.FUNC_ADD);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.disable(gl.CULL_FACE);
      for (let i = 0; i < shadowCount; i++) this.drawMesh(shadow[i]!);
      for (let c = 0; c < cars.length; c++) {
        const car = cars[c]!;
        if (car.model.isDisposed) continue;
        let projected = false;
        for (let i = 0; i < shadowCount && !projected; i++) projected = shadow[i]!.car === car;
        if (!projected) this.drawContactShadow(car, viewProjection);
      }
      if (ribbon && ribbon.vertices.length >= 9) this.drawRibbon(ribbon, viewProjection);
      this.state.vao = null;

      gl.enable(gl.CULL_FACE);
      let additiveBlend = false;
      for (let i = 0; i < alphaCount; i++) {
        const draw = alpha[i]!;
        const additive = draw.batch.material.additive === true;
        if (additive !== additiveBlend) {
          if (additive) gl.blendFunc(gl.ONE, gl.ONE);
          else gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
          additiveBlend = additive;
        }
        this.drawMesh(draw);
      }
    } finally {
      gl.depthMask(true);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindVertexArray(null);
      context.viewport(viewportX, viewportY, viewportWidth, viewportHeight);
      context.scissor(scissorX, scissorY, scissorWidth, scissorHeight);
      if (!scissorEnabled) gl.disable(gl.SCISSOR_TEST);
      frame.end();
    }
  }

  private drawMesh(draw: SceneDraw): void {
    const { model, batch, transform, car, emissive } = draw;
    const gl = this.context.gl;
    const pipeline = car ? this.vehicle : this.world;
    const u = pipeline.uniforms;
    const { material } = batch;
    const state = this.state;
    const set = car ? state.vehicleUniforms : state.worldUniforms;
    const used = car ? state.vehicleUsed : state.worldUsed;
    let normal: Mat3 | null = null;
    if (!used || set.transform !== transform) {
      // Uploaded below before the next draw reuses the buffer.
      normal = mat3NormalFromMat4(transform, this.frame.normal);
      if (!normal) return;
    }
    this.context.useProgram(pipeline.program);
    if (!used) {
      // The first draw with this program in the frame sets its per-frame uniforms, saving a separate program switch.
      const frame = state.frame!;
      gl.uniformMatrix4fv(u.view, false, frame.view);
      gl.uniformMatrix4fv(u.projection, false, frame.projection);
      gl.uniform3fv(u.camera, frame.cameraUniform);
      gl.uniform3fv(u.sun, frame.sun);
      gl.uniform3fv(u.fogColour, frame.horizon);
      gl.uniform4fv(u.fogRange, frame.fogRange);
      gl.uniform1i(u.baseTexture, 0);
      gl.uniform1i(u.detailTexture, 1);
      gl.uniform1i(u.darkTexture, 2);
      resetUniformState(set);
      if (car) state.vehicleUsed = true;
      else state.worldUsed = true;
    }
    // Positive-depth views show outward-facing XBX triangles clockwise.
    const frontFace = this.mirrored(transform) ? gl.CCW : gl.CW;
    if (state.frontFace !== frontFace) gl.frontFace(state.frontFace = frontFace);
    if (state.vao !== model.vao) gl.bindVertexArray(state.vao = model.vao);
    if (normal) {
      gl.uniformMatrix4fv(u.model, false, transform);
      gl.uniformMatrix3fv(u.normalMatrix, false, normal);
      set.transform = transform;
    }
    this.setFlag(pipeline, set, "prelit", material.prelit);
    this.setFlag(pipeline, set, "additive", Boolean(material.additive));
    this.setFlag(pipeline, set, "projectShadow", material.pass === "shadow");
    const scalar = this.frame.scalarArg;
    if (car) this.setGroundY(pipeline, set, car);
    else {
      scalar[0] = 0 + 0.025;
      this.setScalar(pipeline, set, "groundY");
    }
    if (!sameValues(set.colour, material.colour)) this.uniform4(u.colour, set.colour = material.colour);
    const tint = car?.paintTint ?? WHITE_RGB;
    if (!sameValues(set.tint, tint)) this.uniform3(u.tint, set.tint = tint);
    if (!sameValues(set.emissive, emissive)) this.uniform3(u.emissive, set.emissive = emissive);
    scalar[0] = material.shine;
    this.setScalar(pipeline, set, "shine");
    scalar[0] = material.pass === "cutout" ? 0.45 : 0;
    this.setScalar(pipeline, set, "cutoff");
    const base = material.textureIndex === null ? this.white : model.textures[material.textureIndex] ?? this.white;
    const detail = material.detailTextureIndex === null ? null : model.textures[material.detailTextureIndex];
    const dark = material.darkTextureIndex === undefined ? null : model.textures[material.darkTextureIndex];
    this.setFlag(pipeline, set, "hasDetail", Boolean(detail));
    this.setFlag(pipeline, set, "hasDark", Boolean(dark));
    this.bindTexture(0, gl.TEXTURE0, base);
    this.bindTexture(1, gl.TEXTURE1, detail ?? this.white);
    this.bindTexture(2, gl.TEXTURE2, dark ?? this.white);
    this.context.drawElements(gl.TRIANGLES, batch.indexCount, gl.UNSIGNED_INT, batch.firstIndex * 4);
  }

  private setFlag(
    pipeline: MeshPipeline, set: UniformState, name: "prelit" | "additive" | "projectShadow" | "hasDetail" | "hasDark",
    value: boolean,
  ): void {
    if (set[name] !== value) this.context.gl.uniform1i(pipeline.uniforms[name], Number(set[name] = value));
  }

  /** Set a float uniform to `frame.scalarArg[0]` (passed through the array, so the number is never boxed). */
  private setScalar(pipeline: MeshPipeline, set: UniformState, name: "groundY" | "shine" | "cutoff"): void {
    const value = this.frame.scalarArg[0]!;
    // Named stores (a keyed `set[name] = value` stored a boxed number).
    if (name === "groundY") {
      if (set.groundY === value) return;
      set.groundY = value;
    } else if (name === "shine") {
      if (set.shine === value) return;
      set.shine = value;
    } else {
      if (set.cutoff === value) return;
      set.cutoff = value;
    }
    const scratch = this.frame.uniform1;
    scratch[0] = value;
    this.context.gl.uniform1fv(pipeline.uniforms[name], scratch);
  }

  /** The car's contact-shadow height uniform, `(groundY ?? transform[13] ?? 0) + 0.025`. Passes no numbers. */
  private setGroundY(pipeline: MeshPipeline, set: UniformState, car: CarInstance): void {
    const groundY = car.groundY, transform = car.transform;
    let y = 0;
    if (groundY !== undefined) y = groundY;
    else if (transform !== undefined && transform[13] !== undefined) y = transform[13];
    this.frame.scalarArg[0] = y + 0.025;
    this.setScalar(pipeline, set, "groundY");
  }

  /** `uniform3f(location, ...values)` through a typed array (the same float32 values, no numbers to box). */
  private uniform3(location: WebGLUniformLocation | null, values: ArrayLike<number>): void {
    const scratch = this.frame.uniform3;
    scratch[0] = values[0]!;
    scratch[1] = values[1]!;
    scratch[2] = values[2]!;
    this.context.gl.uniform3fv(location, scratch);
  }

  /** `uniform4f(location, ...values)` through a typed array. */
  private uniform4(location: WebGLUniformLocation | null, values: ArrayLike<number>): void {
    const scratch = this.frame.uniform4;
    scratch[0] = values[0]!;
    scratch[1] = values[1]!;
    scratch[2] = values[2]!;
    scratch[3] = values[3]!;
    this.context.gl.uniform4fv(location, scratch);
  }

  /** Whether `transform` flips the handedness the current view gives outward-facing triangles. Passes no numbers. */
  private mirrored(transform: Mat4): boolean {
    // matrixHandedness spelled out: its number result was boxed whenever the call was not inlined.
    const m = transform;
    const handedness = m[0]! * (m[5]! * m[10]! - m[9]! * m[6]!) - m[4]! * (m[1]! * m[10]! - m[9]! * m[2]!)
      + m[8]! * (m[1]! * m[6]! - m[5]! * m[2]!);
    return handedness * this.viewSign < 0;
  }

  private bindTexture(unit: number, target: GLenum, texture: WebGLTexture): void {
    if (this.state.textures[unit] === texture) return;
    this.context.gl.activeTexture(target);
    this.context.gl.bindTexture(this.context.gl.TEXTURE_2D, this.state.textures[unit] = texture);
  }

  private drawRibbon(ribbon: SceneRibbon, viewProjection: Mat4): void {
    const gl = this.context.gl;
    const count = Math.min(MAX_RIBBON_VERTICES, Math.floor(ribbon.vertices.length / 3));
    if (!this.ribbon) {
      const program = this.context.createProgram(RIBBON_VERTEX, RIBBON_FRAGMENT);
      this.ribbon = { program, uniforms: {
        viewProjection: gl.getUniformLocation(program, "viewProjection"),
        points: gl.getUniformLocation(program, "points"),
        colour: gl.getUniformLocation(program, "colour"),
      } };
    }
    this.context.useProgram(this.ribbon.program);
    gl.bindVertexArray(this.emptyVao);
    gl.uniformMatrix4fv(this.ribbon.uniforms.viewProjection, false, viewProjection);
    gl.uniform3fv(this.ribbon.uniforms.points, ribbon.vertices, 0, count * 3);
    gl.uniform4f(this.ribbon.uniforms.colour, ...ribbon.colour);
    // Pull the strip toward the camera in depth so it never fights the road surface it lies on.
    gl.enable(gl.POLYGON_OFFSET_FILL);
    gl.polygonOffset(-2, -4);
    try {
      this.context.drawArrays(gl.TRIANGLE_STRIP, 0, count);
    } finally {
      gl.disable(gl.POLYGON_OFFSET_FILL);
    }
  }

  private drawContactShadow(car: CarInstance, viewProjection: Mat4): void {
    const gl = this.context.gl;
    const { min, max } = car.model.bounds;
    const model = multiply(car.transform ?? BASE_TRANSFORM, BASE_TRANSFORM, this.frame.shadowModel);
    const footprint = this.frame.shadowFootprint;
    footprint[0] = (min[0] + max[0]) / 2;
    footprint[1] = 0;
    footprint[2] = (min[2] + max[2]) / 2;
    const center = transformPoint(model, footprint, this.frame.shadowCenter);
    const halfWidth = (max[0] - min[0]) * 0.64;
    const halfLength = (max[2] - min[2]) * 0.59;
    model[0] = model[0]! * halfWidth;
    model[2] = model[2]! * halfWidth;
    model[5] = 1;
    model[8] = model[8]! * halfLength;
    model[10] = model[10]! * halfLength;
    model[1] = model[4] = model[6] = model[9] = 0;
    model[12] = center[0];
    model[13] = (car.groundY ?? car.transform?.[13] ?? 0) + 0.025;
    model[14] = center[2];
    this.context.useProgram(this.shadow.program);
    gl.bindVertexArray(this.emptyVao);
    gl.uniformMatrix4fv(this.shadow.uniforms.model, false, model);
    gl.uniformMatrix4fv(this.shadow.uniforms.viewProjection, false, viewProjection);
    this.context.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /**
   * Render the car within a normalized UI rectangle over the UI already in the framebuffer: only depth is cleared
   * in the viewport and no sky/colour pass runs, so the `CAR.PSD` background shows around the car and pixels
   * outside the rectangle stay intact. `clearColor` restores the old opaque sky-filled box.
   */
  renderCarTurntable(
    carModel: CompiledModel, angleRad: number, viewportRect: ViewportRect, canvasWidth: number, canvasHeight: number,
    clearColor = false,
  ): void {
    const rect = {
      x: viewportRect.x * canvasWidth, y: viewportRect.y * canvasHeight,
      width: viewportRect.width * canvasWidth, height: viewportRect.height * canvasHeight,
    };
    if (rect.width <= 0 || rect.height <= 0) return;
    const { min, max } = carModel.bounds;
    const center = centerOf(carModel.bounds);
    const radius = Math.max(0.1, hypot3(max[0] - min[0], max[1] - min[1], max[2] - min[2]) / 2);
    const fov = 1.13446;
    const aspect = rect.width / rect.height;
    const halfAngle = Math.min(fov / 2, Math.atan(Math.tan(fov / 2) * aspect));
    const distance = radius * 1.1 / Math.sin(halfAngle);
    const view = lookAtLH(
      [center[0], center[1] + 0.29 * distance, center[2] - 0.957 * distance], center, [0, 1, 0],
    );
    const rotation = fromEulerYXZ(angleRad, 0, 0);
    const rotated = transformPoint(rotation, center);
    rotation[12] = center[0] - rotated[0];
    rotation[14] = center[2] - rotated[2];
    this.drawFrame(view, perspectiveLH(fov, aspect, 0.05, distance + radius * 4), null,
      [{ model: carModel, transform: rotation, groundY: min[1] }], DEFAULT_FOG, rect, canvasHeight, clearColor);
  }
}
