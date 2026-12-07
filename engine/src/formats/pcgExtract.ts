import { inflateZlibStream } from "../vfs/inflateStream.js";
import { hasFr3Wrapper, unpackFr3Resource } from "../vfs/zlib.js";
import {
  PCG_ENTRY_HEADER_BYTES, parsePcg, parsePcgDirectory, parsePcgEntryHeader, pcgDirectoryBytes,
  type PcgDirectory, type PcgDirectoryItem, type PcgEntry,
} from "./pcg.js";

/** Inflated bytes between yields to the event loop, so a long pass does not hold frames back. */
const YIELD_EVERY_BYTES = 8 << 20;

/** Let the event loop run a turn (rendering, timers, the garbage collector's tasks). */
function yieldToEventLoop(): Promise<void> {
  const scheduler = (globalThis as { scheduler?: { yield?: () => Promise<void> } }).scheduler;
  if (typeof scheduler?.yield === "function") return scheduler.yield();
  return new Promise(resolve => setTimeout(resolve, 0));
}

/**
 * Texels kept past a cropped entry's logical size in each direction. UI textures clamp to edge and are sampled
 * with linear filtering at most up to `logical / stored`, which touches texel `logical` (weight ½) and never one
 * past it; one more is kept as margin.
 */
export const PCG_CROP_MARGIN_TEXELS = 2;

export interface PcgExtractOptions {
  /**
   * Keep only the part of each raw (BGR + inverted alpha) entry that can be sampled: its logical size plus
   * {@link PCG_CROP_MARGIN_TEXELS}. Shuffle's 1920×1080 backgrounds are stored as 2048×2048, so this halves them.
   */
  cropToLogical?: boolean;
  /** Inflated bytes between yields to the event loop (default 8 MiB). */
  yieldEveryBytes?: number;
}

/** The top-left region of a raw entry that `cropToLogical` keeps (the whole entry when nothing would be saved). */
export function pcgKeptRegion(entry: Pick<PcgEntry, "encoding" | "storedWidth" | "storedHeight" | "logicalWidth"
  | "logicalHeight">, crop: boolean): { width: number; height: number } {
  const whole = { width: entry.storedWidth, height: entry.storedHeight };
  if (!crop || entry.encoding !== "raw-bgr-inva") return whole;
  const width = Math.min(entry.storedWidth, entry.logicalWidth + PCG_CROP_MARGIN_TEXELS);
  const height = Math.min(entry.storedHeight, entry.logicalHeight + PCG_CROP_MARGIN_TEXELS);
  return width > 0 && height > 0 ? { width, height } : whole;
}

/** Index of the directory slot `findPcgEntry` would return for `name` (exact, then the 8-character fallback). */
function findItem(items: readonly { name: string }[], name: string): number {
  const target = name.toLowerCase();
  const exact = items.findIndex(item => item.name.toLowerCase() === target);
  if (exact >= 0) return exact;
  const shortTarget = target.slice(0, 8);
  return items.findIndex(item => item.name.toLowerCase().slice(0, 8) === shortTarget);
}

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (error: unknown) => void;
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  // Rejections are delivered to whoever awaits `promise`; an entry nobody awaits any more must not go unhandled.
  promise.catch(() => undefined);
  return { promise, resolve, reject };
}

/** One entry being copied out of the stream. */
interface Target {
  item: PcgDirectoryItem;
  header: Uint8Array;
  entry?: PcgEntry;
  /** Kept region (when `cropped`) and the payload row stride in the file. */
  cropped: boolean;
  keepWidth: number;
  keepHeight: number;
  rowBytes: number;
  payloadStart: number;
  payloadEnd: number;
  done: boolean;
  result: Deferred<PcgEntry>;
}

/** Copy an entry out of a whole inflated file (the fallback path), cropped the same way the stream crops. */
function copyEntry(source: PcgEntry, crop: boolean): PcgEntry {
  const { width, height } = pcgKeptRegion(source, crop);
  if (width === source.storedWidth && height === source.storedHeight) return { ...source, payload: source.payload.slice() };
  const payload = new Uint8Array(width * height * 4);
  const rowBytes = source.storedWidth * 4;
  for (let row = 0; row < height; row++) {
    payload.set(source.payload.subarray(row * rowBytes, row * rowBytes + width * 4), row * width * 4);
  }
  return { ...source, payload, payloadWidth: width, payloadHeight: height };
}

/**
 * One streaming pass over a PCG file (FR3's 4-byte size + zlib wrapper, or a bare PCG) that copies out only the
 * entries asked for, so a 22.9 MB `BKGNDS` file is never held inflated (307 MB). Entries can be asked for until
 * the stream has passed their start ({@link request} returns `undefined` after that: ask a new pass), and the
 * pass stops inflating once every entry asked for is complete. Each entry gets its own tight payload buffer;
 * `findPcgEntry` naming rules apply. The stream is inflated by `inflateZlibStream` into one reused window, so a
 * pass allocates little beyond the entries it keeps. If that inflater rejects the stream (a stale declared size,
 * say), the pass falls back to inflating the whole file with `unpackFr3Resource`.
 */
export class PcgStreamPass {
  private readonly byName = new Map<string, Promise<PcgEntry | undefined>>();
  /** Names asked for before the directory was read. */
  private readonly unresolved = new Map<string, Deferred<PcgEntry | undefined>>();
  private readonly targets = new Map<number, Target>();
  private directory?: PcgDirectory;
  private prefix = new Uint8Array(0);
  private prefixLength = 0;
  /** Inflated bytes consumed so far. */
  private position = 0;
  /** Set once the pass has stopped taking requests (its loop ended, or it failed). */
  private closed = false;
  private started = false;
  /** The inflated size the FR3 wrapper declares (0 for a bare PCG). */
  private declaredSize = 0;
  private file: Uint8Array = new Uint8Array(0);
  private readonly ended = deferred<void>();

  constructor(private readonly options: PcgExtractOptions = {}) {}

  /** True once the pass takes no more requests (every later request needs a new pass). */
  get done(): boolean { return this.closed; }

  /** Resolves when the pass has ended, however it ended. */
  get finished(): Promise<void> { return this.ended.promise; }

  /**
   * Ask for the entry `name`. Resolves to the entry, or `undefined` when the PCG has no such entry; returns
   * `undefined` itself when the stream has already passed the entry (or ended).
   */
  request(name: string): Promise<PcgEntry | undefined> | undefined {
    const key = name.toLowerCase();
    const known = this.byName.get(key);
    if (known) return known;
    if (this.closed) return undefined;
    let promise: Promise<PcgEntry | undefined> | undefined;
    if (!this.directory) {
      const waiter = deferred<PcgEntry | undefined>();
      this.unresolved.set(key, waiter);
      promise = waiter.promise;
    } else {
      promise = this.target(key);
      if (!promise) return undefined;
    }
    this.byName.set(key, promise);
    return promise;
  }

  /**
   * Run the pass over `file` (once) to its end. Entry promises settle as their bytes arrive; the returned promise
   * rejects only when the file cannot be read at all (every pending entry is rejected then too).
   */
  run(file: Uint8Array): Promise<void> {
    if (this.started) throw new Error("PcgStreamPass already started");
    this.started = true;
    this.file = file;
    return this.stream().catch(error => this.fallback(error)).then(() => this.finish(), error => {
      this.finish(error);
      throw error;
    });
  }

  /** End a pass that never started (its file could not be read): every request rejects with `error`. */
  abort(error: unknown): void {
    this.started = true;
    this.finish(error);
  }

  private target(key: string): Promise<PcgEntry | undefined> | undefined {
    const items = this.directory!.items;
    const index = findItem(items, key);
    if (index < 0) return Promise.resolve(undefined);
    const item = items[index]!;
    const existing = this.targets.get(index);
    if (existing) return existing.result.promise;
    if (item.start < this.position) return undefined;
    const target: Target = {
      item, header: new Uint8Array(PCG_ENTRY_HEADER_BYTES), cropped: false, keepWidth: 0, keepHeight: 0, rowBytes: 0,
      payloadStart: item.start + PCG_ENTRY_HEADER_BYTES, payloadEnd: Infinity, done: false, result: deferred(),
    };
    this.targets.set(index, target);
    return target.result.promise;
  }

  /** True while some entry still waits for bytes. */
  private get wanted(): boolean {
    if (this.unresolved.size) return true;
    for (const target of this.targets.values()) if (!target.done) return true;
    return false;
  }

  private async stream(): Promise<void> {
    if (!hasFr3Wrapper(this.file)) {
      this.closed = true;
      this.consume(this.file);
      this.end(this.file.length);
      return;
    }
    const declared = new DataView(this.file.buffer, this.file.byteOffset, this.file.byteLength).getUint32(0, true);
    this.declaredSize = declared;
    try {
      // Stop inflating as soon as nothing more is wanted.
      await inflateZlibStream(this.file.subarray(4), chunk => {
        this.consume(chunk);
        if (this.wanted) return true;
        this.closed = true;
        return false;
      }, { maxOutput: declared, yieldEvery: this.options.yieldEveryBytes ?? YIELD_EVERY_BYTES, pause: yieldToEventLoop });
    } finally {
      this.closed = true;
    }
    if (this.wanted) this.end(this.position);
  }

  /** The stream ended at `length` bytes: anything still unresolved is missing from the file. */
  private end(length: number): void {
    if (!this.directory) throw new Error(`PCG directory truncated at ${length} bytes`);
    for (const target of this.targets.values()) {
      if (!target.done) throw new Error(`PCG entry "${target.item.name}" truncated at ${length} bytes`);
    }
  }

  /** Directory bytes needed, given what has been gathered so far (16 until the entry count is known). */
  private directoryBytes(totalLength: number): number {
    if (this.prefixLength < 16) return 16;
    const count = new DataView(this.prefix.buffer, 0, 4).getUint32(0, true);
    const need = pcgDirectoryBytes(count);
    if (need > totalLength) throw new Error(`PCG directory extends past EOF (${need} > ${totalLength})`);
    return need;
  }

  /** Copy one chunk of inflated bytes (file offsets `[position, position + chunk.length)`) into the targets. */
  private consume(chunk: Uint8Array): void {
    const chunkStart = this.position;
    const chunkEnd = chunkStart + chunk.length;
    const totalLength = this.declaredSize || this.file.length;
    // The directory sits at the front of the file: gather bytes until it is complete, then resolve names.
    let offset = 0;
    while (!this.directory && offset < chunk.length) {
      const need = this.directoryBytes(totalLength);
      const take = Math.min(chunk.length - offset, need - this.prefixLength);
      if (this.prefix.length < need) {
        const grown = new Uint8Array(need);
        grown.set(this.prefix.subarray(0, this.prefixLength));
        this.prefix = grown;
      }
      this.prefix.set(chunk.subarray(offset, offset + take), this.prefixLength);
      this.prefixLength += take;
      offset += take;
      if (this.prefixLength >= 16 && this.prefixLength >= this.directoryBytes(totalLength)) {
        this.readDirectory(totalLength);
      }
    }
    for (const target of this.targets.values()) {
      if (target.done || chunkEnd <= target.item.start) continue;
      this.copyInto(target, chunk, chunkStart, chunkEnd);
    }
    this.position = chunkEnd;
  }

  private readDirectory(totalLength: number): void {
    this.directory = parsePcgDirectory(this.prefix.subarray(0, this.prefixLength), totalLength);
    this.prefix = new Uint8Array(0);
    for (const [key, waiter] of this.unresolved) {
      const promise = this.target(key);
      if (promise) promise.then(waiter.resolve, waiter.reject);
      else waiter.reject(new Error(`PCG entry "${key}" passed before the directory was read`));
    }
    this.unresolved.clear();
  }

  private copyInto(target: Target, chunk: Uint8Array, chunkStart: number, chunkEnd: number): void {
    const { item } = target;
    // Header bytes.
    const headerEnd = target.payloadStart;
    if (chunkStart < headerEnd) {
      const from = Math.max(chunkStart, item.start);
      const to = Math.min(chunkEnd, headerEnd);
      if (to > from) target.header.set(chunk.subarray(from - chunkStart, to - chunkStart), from - item.start);
      if (to === headerEnd) this.startPayload(target);
    }
    const entry = target.entry;
    if (!entry || chunkEnd <= target.payloadStart) return;
    const from = Math.max(chunkStart, target.payloadStart);
    const to = Math.min(chunkEnd, target.payloadEnd);
    if (to > from) {
      const { keepWidth, keepHeight, rowBytes } = target;
      const keptRow = keepWidth * 4;
      if (!target.cropped) {
        entry.payload.set(chunk.subarray(from - chunkStart, to - chunkStart), from - target.payloadStart);
      } else {
        // Copy each row's kept prefix that falls in this chunk.
        const a = from - target.payloadStart;
        const b = to - target.payloadStart;
        const lastRow = Math.min(Math.floor((b - 1) / rowBytes), keepHeight - 1);
        for (let row = Math.floor(a / rowBytes); row <= lastRow; row++) {
          const rowStart = row * rowBytes;
          const s = Math.max(a, rowStart);
          const e = Math.min(b, rowStart + keptRow);
          if (e > s) {
            entry.payload.set(
              chunk.subarray(s + target.payloadStart - chunkStart, e + target.payloadStart - chunkStart),
              row * keptRow + (s - rowStart),
            );
          }
        }
      }
    }
    if (chunkEnd >= target.payloadEnd) {
      target.done = true;
      target.result.resolve(entry);
    }
  }

  private startPayload(target: Target): void {
    const parsed = parsePcgEntryHeader(target.item, target.header, new Uint8Array(0));
    const { width, height } = pcgKeptRegion(parsed, this.options.cropToLogical === true);
    const cropped = width !== parsed.storedWidth || height !== parsed.storedHeight;
    target.cropped = cropped;
    target.keepWidth = width;
    target.keepHeight = height;
    target.rowBytes = parsed.storedWidth * 4;
    target.payloadEnd = target.payloadStart + parsed.declaredPayloadBytes;
    parsed.payload = new Uint8Array(cropped ? width * height * 4 : parsed.declaredPayloadBytes);
    if (cropped) {
      parsed.payloadWidth = width;
      parsed.payloadHeight = height;
    }
    target.entry = parsed;
  }

  /** The streaming inflater failed: inflate the whole file once and serve every unfinished request from it. */
  private async fallback(error: unknown): Promise<void> {
    this.closed = true;
    const pending = [...this.targets.values()].filter(target => !target.done);
    if (!pending.length && !this.unresolved.size) return;
    let collection;
    try {
      collection = parsePcg(await unpackFr3Resource(this.file));
    } catch {
      throw error;
    }
    const crop = this.options.cropToLogical === true;
    const items = collection.entries;
    for (const target of pending) {
      const source = items.find(entry => entry.offset === target.item.start && entry.name === target.item.name);
      if (source) {
        target.done = true;
        target.result.resolve(copyEntry(source, crop));
      }
    }
    for (const [key, waiter] of this.unresolved) {
      const index = findItem(collection.entries, key);
      waiter.resolve(index < 0 ? undefined : copyEntry(collection.entries[index]!, crop));
    }
    this.unresolved.clear();
  }

  private finish(error: unknown = new Error("PCG stream ended before the entry was read")): void {
    this.closed = true;
    this.ended.resolve();
    for (const target of this.targets.values()) if (!target.done) target.result.reject(error);
    for (const waiter of this.unresolved.values()) waiter.reject(error);
    this.unresolved.clear();
  }
}

/** Copy the named entries out of a PCG file in one pass (see {@link PcgStreamPass}). */
export async function extractPcgEntries(
  file: Uint8Array, names: Iterable<string>, options: PcgExtractOptions = {},
): Promise<Map<string, PcgEntry | undefined>> {
  const pass = new PcgStreamPass(options);
  const requests = [...names].map(name => [name, pass.request(name)!] as const);
  const run = pass.run(file);
  const out = new Map<string, PcgEntry | undefined>();
  try {
    for (const [name, promise] of requests) out.set(name, await promise);
  } finally {
    await run.catch(() => undefined); // The requests above carry the failure.
  }
  return out;
}
