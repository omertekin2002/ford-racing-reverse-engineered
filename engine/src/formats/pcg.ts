import { decodeDxt3, LITTLE_ENDIAN } from "./dxt";

export type PcgEncoding = "dxt3" | "raw-bgr-inva";

export interface PcgEntry {
  name: string;
  offset: number;
  spanSize: number;
  paletteSelector: number;
  encodingSelector: number;
  encoding: PcgEncoding;
  storedWidth: number;
  storedHeight: number;
  logicalWidth: number;
  logicalHeight: number;
  tileColumns: number;
  tileRows: number;
  alphaFlag: boolean;
  declaredPayloadBytes: number;
  extraBytes: number;
  /** Raw first-plane payload bytes (either DXT3 blocks or BGR+invA). */
  payload: Uint8Array;
  /**
   * Set when `payload` keeps only the top-left `payloadWidth × payloadHeight` texels of a raw entry, rows packed
   * at that width (see `extractPcgEntries`); the texture is still `storedWidth × storedHeight`, and the texels
   * left out are never sampled. Absent: `payload` covers the whole stored image.
   */
  payloadWidth?: number;
  payloadHeight?: number;
}

export interface PcgCollection {
  count: number;
  year: number;
  creationMeta: number;
  reserved: number;
  payloadBase: number;
  entries: PcgEntry[];
}

export interface UiTextureTarget {
  pcgPath: string;
  entryName: string;
  /** Canonical registered key (lowercased with forward slashes and .psd suffix). */
  registeredKey: string;
}

const ASCII_DECODER = new TextDecoder("ascii");

/** Size of a PCG entry's header; its first-plane payload follows. */
export const PCG_ENTRY_HEADER_BYTES = 0x80;

/** One directory slot: the entry's name and the span `[start, end)` it owns in the inflated file. */
export interface PcgDirectoryItem {
  name: string;
  start: number;
  end: number;
}

export interface PcgDirectory {
  count: number;
  year: number;
  creationMeta: number;
  reserved: number;
  payloadBase: number;
  /** Directory slots in file order (several may share one span). */
  items: PcgDirectoryItem[];
}

/** Bytes needed to read the directory of a PCG whose first 4 bytes (its entry count) are `count`. */
export function pcgDirectoryBytes(count: number): number {
  return 16 + count * 16;
}

/**
 * Parse a PCG's header and directory. `bytes` needs only the first {@link pcgDirectoryBytes} bytes; `totalLength`
 * is the whole file's length, which ends the last entry's span.
 */
export function parsePcgDirectory(bytes: Uint8Array, totalLength = bytes.length): PcgDirectory {
  if (bytes.length < 16 || totalLength < 16) {
    throw new Error(`PCG too small (${Math.min(bytes.length, totalLength)} bytes)`);
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const count = view.getUint32(0, true);
  const year = view.getUint32(4, true);
  const creationMeta = view.getUint32(8, true);
  const reserved = view.getUint32(12, true);

  const dirEnd = pcgDirectoryBytes(count);
  const payloadBase = (dirEnd + 127) & ~127;
  if (payloadBase > totalLength) {
    throw new Error(`PCG directory extends past EOF (${payloadBase} > ${totalLength})`);
  }
  if (dirEnd > bytes.length) throw new Error(`PCG directory needs ${dirEnd} bytes, got ${bytes.length}`);

  const rawDir: { relativeOffset: number; name: string }[] = [];
  for (let i = 0; i < count; i++) {
    const off = 16 + i * 16;
    const relativeOffset = view.getUint32(off, true);
    const nameSlice = bytes.subarray(off + 4, off + 16);
    const nul = nameSlice.indexOf(0);
    const name = ASCII_DECODER.decode(nul >= 0 ? nameSlice.subarray(0, nul) : nameSlice);
    rawDir.push({ relativeOffset, name });
  }

  const sortedOffsets = [...new Set(rawDir.map((d) => payloadBase + d.relativeOffset))].sort((a, b) => a - b);
  const nextOffsetMap = new Map<number, number>();
  for (let i = 0; i < sortedOffsets.length; i++) {
    const cur = sortedOffsets[i]!;
    const next = i + 1 < sortedOffsets.length ? sortedOffsets[i + 1]! : totalLength;
    nextOffsetMap.set(cur, next);
  }
  const items = rawDir.map(({ relativeOffset, name }) => {
    const start = payloadBase + relativeOffset;
    return { name, start, end: nextOffsetMap.get(start) ?? totalLength };
  });
  return { count, year, creationMeta, reserved, payloadBase, items };
}

/**
 * Parse and validate one entry's header. `header` holds the entry's first {@link PCG_ENTRY_HEADER_BYTES} bytes
 * (or more); `payload` is attached as given.
 */
export function parsePcgEntryHeader(item: PcgDirectoryItem, header: Uint8Array, payload: Uint8Array): PcgEntry {
  const { name, start, end } = item;
  if (start + PCG_ENTRY_HEADER_BYTES > end || header.length < PCG_ENTRY_HEADER_BYTES) {
    throw new Error(`PCG entry "${name}" out of bounds (${start}..${end})`);
  }
  const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
  const paletteSelector = view.getUint32(0x00, true);
  const encodingSelector = view.getUint32(0x04, true);
  const storedWidth = view.getUint32(0x08, true);
  const storedHeight = view.getUint32(0x0c, true);
  const logicalWidth = view.getUint32(0x10, true);
  const logicalHeight = view.getUint32(0x14, true);
  const tileColumns = view.getUint32(0x1c, true);
  const tileRows = view.getUint32(0x20, true);
  const alphaFlag = (view.getUint32(0x24, true) & 1) !== 0;
  const declaredPayloadBytes = view.getUint32(0x28, true);

  if (paletteSelector !== 0) {
    throw new Error(`Unsupported paletted PCG entry "${name}" (paletteSelector=${paletteSelector})`);
  }
  let encoding: PcgEncoding;
  let computedBytes: number;
  if (encodingSelector === 1) {
    encoding = "dxt3";
    computedBytes = 16 * Math.ceil(storedWidth / 4) * Math.ceil(storedHeight / 4);
  } else if (encodingSelector === 0) {
    encoding = "raw-bgr-inva";
    computedBytes = 4 * storedWidth * storedHeight;
  } else {
    throw new Error(`Unsupported PCG encoding selector ${encodingSelector} on "${name}"`);
  }

  if (computedBytes !== declaredPayloadBytes) {
    throw new Error(
      `PCG entry "${name}" size mismatch: computed ${computedBytes} != declared ${declaredPayloadBytes}`
    );
  }
  const payloadEnd = start + PCG_ENTRY_HEADER_BYTES + declaredPayloadBytes;
  if (payloadEnd > end) {
    throw new Error(`PCG entry "${name}" payload truncated (${payloadEnd} > ${end})`);
  }

  return {
    name,
    offset: start,
    spanSize: end - start,
    paletteSelector,
    encodingSelector,
    encoding,
    storedWidth,
    storedHeight,
    logicalWidth,
    logicalHeight,
    tileColumns,
    tileRows,
    alphaFlag,
    declaredPayloadBytes,
    extraBytes: end - payloadEnd,
    payload,
  };
}

export function parsePcg(bytes: Uint8Array): PcgCollection {
  const { items, ...header } = parsePcgDirectory(bytes);
  const entries = items.map(item => {
    if (item.start + PCG_ENTRY_HEADER_BYTES > item.end || item.end > bytes.length) {
      throw new Error(`PCG entry "${item.name}" out of bounds (${item.start}..${item.end})`);
    }
    const entry = parsePcgEntryHeader(item, bytes.subarray(item.start, item.start + PCG_ENTRY_HEADER_BYTES), bytes);
    const payloadStart = item.start + PCG_ENTRY_HEADER_BYTES;
    entry.payload = bytes.subarray(payloadStart, payloadStart + entry.declaredPayloadBytes);
    return entry;
  });
  return { ...header, entries };
}

/** Decode a PCG entry to tightly-packed RGBA8888 at its stored dimensions. */
export function decodePcgEntryRgba(entry: PcgEntry): Uint8Array {
  if (entry.encoding === "dxt3") {
    return decodeDxt3(entry.payload, entry.storedWidth, entry.storedHeight);
  }
  const src = entry.payload;
  const out = new Uint8Array(src.length);
  if (LITTLE_ENDIAN && src.length % 4 === 0) {
    // BGRA with inverted alpha to RGBA, a word at a time. Copied first: the payload sits inside the file's buffer and
    // need not be 4-byte aligned; the fresh copy is.
    out.set(src);
    const words = new Uint32Array(out.buffer);
    for (let i = 0; i < words.length; i++) {
      const word = words[i]!;
      words[i] = (word & 0x0000ff00 | (word >>> 16) & 0xff | (word & 0xff) << 16 | ~word & 0xff000000) >>> 0;
    }
    return out;
  }
  for (let i = 0; i < src.length; i += 4) {
    out[i] = src[i + 2]!;
    out[i + 1] = src[i + 1]!;
    out[i + 2] = src[i]!;
    out[i + 3] = 255 - src[i + 3]!;
  }
  return out;
}

/** Lookup an entry in a PCG collection (exact case-insensitive, then 8-char legacy fallback). */
export function findPcgEntry(collection: PcgCollection, name: string): PcgEntry | undefined {
  const target = name.toLowerCase();
  const exact = collection.entries.find((e) => e.name.toLowerCase() === target);
  if (exact) return exact;
  const shortTarget = target.slice(0, 8);
  return collection.entries.find((e) => e.name.toLowerCase().slice(0, 8) === shortTarget);
}

/**
 * Resolve a UI `:TEXTURE_ENUM` or `:CREATE_TEXTURE_GRAPHIC` path (e.g.
 * `GRAPHICS\GAME\STARTUS.PSD` or `GRAPHICS\GAME\BKGNDS\FORD`) to its PCG
 * collection path (`graphics/game/graphics.pcg`) and entry name (`startus`).
 */
export function resolveUiTextureRef(rawPath: string): UiTextureTarget | null {
  const cleaned = rawPath.trim().replace(/^"|"$/g, "").replace(/\\/g, "/").replace(/^\/+/, "");
  if (!cleaned || cleaned.toLowerCase() === "none") return null;

  const lower = cleaned.toLowerCase();
  const withoutExt = lower.endsWith(".psd") ? lower.slice(0, -4) : lower;
  const lastSlash = withoutExt.lastIndexOf("/");
  if (lastSlash < 0) {
    return {
      pcgPath: "graphics.pcg",
      entryName: withoutExt,
      registeredKey: `${withoutExt}.psd`,
    };
  }
  const dir = withoutExt.slice(0, lastSlash);
  const entryName = withoutExt.slice(lastSlash + 1);
  return {
    pcgPath: `${dir}/graphics.pcg`,
    entryName,
    registeredKey: `${withoutExt}.psd`,
  };
}
