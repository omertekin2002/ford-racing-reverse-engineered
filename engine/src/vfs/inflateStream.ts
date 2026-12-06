/**
 * A streaming zlib (RFC 1950/1951) inflater that writes into one fixed window and hands each filled stretch to a
 * sink, so inflating a large file allocates nothing per chunk. `DecompressionStream` returns a fresh 64 KiB
 * `ArrayBuffer` per chunk; for BKGNDS (307 MB inflated) that left ~170–220 MB of chunk garbage alive until the
 * garbage collector got round to it, even when every chunk was dropped at once.
 */

const LENGTH_BASE = new Uint16Array([
  3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
]);
const LENGTH_EXTRA = new Uint8Array([
  0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
]);
const DIST_BASE = new Uint16Array([
  1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097,
  6145, 8193, 12289, 16385, 24577,
]);
const DIST_EXTRA = new Uint8Array([
  0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
]);
const CODE_LENGTH_ORDER = new Uint8Array([16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]);

const WINDOW = 1 << 15;
/** Output buffer: the 32 KiB history plus room for output between flushes. */
const BUFFER_BYTES = 1 << 18;
/** Flush once less than one longest match is left (a match is at most 258 bytes). */
const FLUSH_AT = BUFFER_BYTES - 258;

/** Bit-reversal of 15-bit values, for turning canonical codes into LSB-first table indices. */
const REVERSE = (() => {
  const table = new Uint16Array(1 << 15);
  for (let i = 0; i < table.length; i++) {
    let x = ((i & 0xaaaa) >>> 1) | ((i & 0x5555) << 1);
    x = ((x & 0xcccc) >>> 2) | ((x & 0x3333) << 2);
    x = ((x & 0xf0f0) >>> 4) | ((x & 0x0f0f) << 4);
    table[i] = (((x & 0xff00) >>> 8) | ((x & 0x00ff) << 8)) >>> 1;
  }
  return table;
})();

interface Table {
  /** Entry `(symbol << 4) | length`, indexed by the next `bits` input bits (LSB first); 0 = invalid code. */
  map: Uint16Array;
  bits: number;
}

/** Build a decoding table for the code lengths `lengths[0..count)`; throws on an over-subscribed code. */
function buildTable(lengths: Uint8Array, count: number, scratch?: Uint16Array): Table {
  let maxBits = 0;
  const counts = new Uint16Array(16);
  for (let i = 0; i < count; i++) {
    const length = lengths[i]!;
    counts[length] = counts[length]! + 1;
    if (length > maxBits) maxBits = length;
  }
  counts[0] = 0;
  let left = 1;
  for (let length = 1; length <= 15; length++) {
    left = (left << 1) - counts[length]!;
    if (left < 0) throw new Error("Invalid deflate stream: over-subscribed Huffman code");
  }
  if (maxBits === 0) maxBits = 1;
  // Canonical first code of each length (RFC 1951 3.2.2).
  const next = new Uint16Array(16);
  for (let length = 1, code = 0; length <= 15; length++) {
    code = (code + counts[length - 1]!) << 1;
    next[length] = code;
  }
  const size = 1 << maxBits;
  const map = scratch && scratch.length >= size ? scratch.subarray(0, size) : new Uint16Array(size);
  map.fill(0);
  for (let symbol = 0; symbol < count; symbol++) {
    const length = lengths[symbol]!;
    if (!length) continue;
    const code = next[length]!++;
    const value = (symbol << 4) | length;
    // Reverse the code's `length` bits, then fill every index whose low `length` bits match.
    const reversed = REVERSE[code << (15 - length)]!;
    for (let index = reversed; index < size; index += 1 << length) map[index] = value;
  }
  return { map, bits: maxBits };
}

const FIXED_LITERALS = (() => {
  const lengths = new Uint8Array(288);
  lengths.fill(8, 0, 144);
  lengths.fill(9, 144, 256);
  lengths.fill(7, 256, 280);
  lengths.fill(8, 280, 288);
  return buildTable(lengths, 288);
})();
const FIXED_DISTANCES = buildTable(new Uint8Array(30).fill(5), 30);

/** Update a running Adler-32 (`(s2 << 16) | s1`) with `chunk`. */
export function adler32Update(adler: number, chunk: Uint8Array): number {
  let a = adler & 0xffff;
  let b = adler >>> 16;
  const length = chunk.length;
  let i = 0;
  while (i < length) {
    // zlib's NMAX: the longest run whose sums stay exact before the modulo.
    const stop = Math.min(length, i + 5552);
    for (const unrolled = stop - 15; i < unrolled; i += 16) {
      a += chunk[i]!; b += a; a += chunk[i + 1]!; b += a; a += chunk[i + 2]!; b += a; a += chunk[i + 3]!; b += a;
      a += chunk[i + 4]!; b += a; a += chunk[i + 5]!; b += a; a += chunk[i + 6]!; b += a; a += chunk[i + 7]!; b += a;
      a += chunk[i + 8]!; b += a; a += chunk[i + 9]!; b += a; a += chunk[i + 10]!; b += a; a += chunk[i + 11]!; b += a;
      a += chunk[i + 12]!; b += a; a += chunk[i + 13]!; b += a; a += chunk[i + 14]!; b += a; a += chunk[i + 15]!; b += a;
    }
    for (; i < stop; i++) {
      a += chunk[i]!;
      b += a;
    }
    a %= 65521;
    b %= 65521;
  }
  return ((b << 16) | a) >>> 0;
}

/** Inflater state shared between the block loop and the Huffman decoder (kept off closures for speed). */
interface State {
  data: Uint8Array;
  /** Bit position in `data`. */
  pos: number;
  out: Uint8Array;
  /** Write position in `out`. */
  at: number;
  /** Output bytes produced before `out[0]` (bytes before index `at` are history the stream may refer to). */
  base: number;
}

const BLOCK_END = 0;
const BUFFER_FULL = 1;

/**
 * Decode Huffman-coded symbols of one block until its end-of-block code or until `out` is nearly full.
 * Locals only in the hot loop; reads need at most 3 bytes past `pos` (a 15-bit code from any bit offset).
 */
function decodeSymbols(state: State, literals: Table, distances: Table): number {
  const data = state.data;
  const out = state.out;
  let pos = state.pos;
  let at = state.at;
  const base = state.base;
  const literalMap = literals.map;
  const literalMask = (1 << literals.bits) - 1;
  const distanceMap = distances.map;
  const distanceMask = (1 << distances.bits) - 1;
  const totalBits = data.length * 8;
  let status = BUFFER_FULL;
  while (at < FLUSH_AT) {
    let p = pos >>> 3;
    let entry = literalMap[((data[p]! | (data[p + 1]! << 8) | (data[p + 2]! << 16)) >>> (pos & 7)) & literalMask]!;
    if (entry === 0) throw new Error("Invalid deflate stream: literal/length code");
    pos += entry & 15;
    const symbol = entry >>> 4;
    if (symbol < 256) {
      out[at++] = symbol;
      continue;
    }
    if (symbol === 256) {
      status = BLOCK_END;
      break;
    }
    const index = symbol - 257;
    if (index >= 29) throw new Error("Invalid deflate stream: length symbol");
    let length = LENGTH_BASE[index]!;
    let extra = LENGTH_EXTRA[index]!;
    if (extra) {
      p = pos >>> 3;
      length += ((data[p]! | (data[p + 1]! << 8)) >>> (pos & 7)) & ((1 << extra) - 1);
      pos += extra;
    }
    p = pos >>> 3;
    entry = distanceMap[((data[p]! | (data[p + 1]! << 8) | (data[p + 2]! << 16)) >>> (pos & 7)) & distanceMask]!;
    if (entry === 0) throw new Error("Invalid deflate stream: distance code");
    pos += entry & 15;
    const distanceSymbol = entry >>> 4;
    if (distanceSymbol >= 30) throw new Error("Invalid deflate stream: distance symbol");
    let distance = DIST_BASE[distanceSymbol]!;
    extra = DIST_EXTRA[distanceSymbol]!;
    if (extra) {
      p = pos >>> 3;
      distance += ((data[p]! | (data[p + 1]! << 8) | (data[p + 2]! << 16)) >>> (pos & 7)) & ((1 << extra) - 1);
      pos += extra;
    }
    if (distance > base + at) throw new Error("Invalid deflate stream: distance too far back");
    let from = at - distance;
    if (distance >= length && length > 16) {
      out.copyWithin(at, from, from + length);
      at += length;
    } else {
      const stop = at + length;
      while (at < stop) out[at++] = out[from++]!;
    }
    if (pos > totalBits) throw new Error("Invalid deflate stream: truncated");
  }
  if (pos > totalBits) throw new Error("Invalid deflate stream: truncated");
  state.pos = pos;
  state.at = at;
  return status;
}

/**
 * Inflate a zlib stream (2-byte header, deflate blocks, Adler-32 trailer) and pass the output to `sink` in
 * stretches of up to ~224 KiB. Each stretch is a view into the inflater's own buffer, valid only during the call:
 * copy what is kept. `sink` returns `false` to stop early (the rest of the stream is not decoded). Every
 * `yieldEvery` output bytes the inflater awaits `pause()` (when given), so a long file does not hold the main
 * thread. Throws on a malformed stream, on output past `maxOutput`, and on an Adler-32 mismatch.
 * Returns the number of bytes inflated.
 */
export async function inflateZlibStream(
  input: Uint8Array,
  sink: (chunk: Uint8Array) => boolean | void,
  options: { maxOutput?: number; yieldEvery?: number; pause?: () => Promise<void> } = {},
): Promise<number> {
  const maxOutput = options.maxOutput ?? Infinity;
  const yieldEvery = options.yieldEvery ?? Infinity;
  if (input.length < 2) throw new Error("Invalid zlib stream: too short");
  const cmf = input[0]!;
  const flg = input[1]!;
  if ((cmf & 0x0f) !== 8 || (cmf >>> 4) > 7 || ((cmf << 8) | flg) % 31 !== 0) throw new Error("Invalid zlib header");
  if (flg & 0x20) throw new Error("Invalid zlib stream: preset dictionary");

  const state: State = { data: input, pos: 16, out: new Uint8Array(BUFFER_BYTES), at: 0, base: 0 };
  const end = input.length;
  const totalBits = end * 8;
  const bits = (count: number): number => {
    const p = state.pos >>> 3;
    const d = state.data;
    const value = ((d[p]! | (d[p + 1]! << 8) | (d[p + 2]! << 16) | (d[p + 3]! << 24)) >>> (state.pos & 7))
      & ((1 << count) - 1);
    state.pos += count;
    return value;
  };

  /** Bytes of `out` before this index were already handed to the sink. */
  let flushed = 0;
  let total = 0;
  let stopped = false;
  let adler = 1;
  let sinceYield = 0;
  const flush = () => {
    const out = state.out;
    if (state.at === flushed) return;
    const chunk = out.subarray(flushed, state.at);
    adler = adler32Update(adler, chunk);
    total += chunk.length;
    sinceYield += chunk.length;
    if (total > maxOutput) throw new Error(`Inflated data exceeds declared size ${maxOutput}`);
    if (sink(chunk) === false) stopped = true;
    flushed = state.at;
    if (state.at > WINDOW) {
      // Keep the last 32 KiB as history at the front of the buffer.
      out.copyWithin(0, state.at - WINDOW, state.at);
      state.base += state.at - WINDOW;
      state.at = WINDOW;
      flushed = WINDOW;
    }
  };

  const lengths = new Uint8Array(320);
  const literalScratch = new Uint16Array(1 << 15);
  const distanceScratch = new Uint16Array(1 << 15);
  const codeLengthScratch = new Uint16Array(1 << 7);
  let final = 0;
  while (!final && !stopped) {
    if (state.pos + 3 > totalBits) throw new Error("Invalid deflate stream: truncated");
    final = bits(1);
    const type = bits(2);
    if (type === 0) {
      let p = (state.pos + 7) >>> 3;
      if (p + 4 > end) throw new Error("Invalid deflate stream: truncated stored block");
      const length = input[p]! | (input[p + 1]! << 8);
      const inverse = input[p + 2]! | (input[p + 3]! << 8);
      if ((length ^ 0xffff) !== inverse) throw new Error("Invalid deflate stream: stored block length");
      p += 4;
      if (p + length > end) throw new Error("Invalid deflate stream: truncated stored block");
      for (let copied = 0; copied < length && !stopped;) {
        const take = Math.min(length - copied, FLUSH_AT - state.at);
        state.out.set(input.subarray(p + copied, p + copied + take), state.at);
        state.at += take;
        copied += take;
        if (state.at >= FLUSH_AT) flush();
      }
      state.pos = (p + length) * 8;
      continue;
    }
    let literals: Table;
    let distances: Table;
    if (type === 1) {
      literals = FIXED_LITERALS;
      distances = FIXED_DISTANCES;
    } else if (type === 2) {
      const literalCount = bits(5) + 257;
      const distanceCount = bits(5) + 1;
      const codeLengthCount = bits(4) + 4;
      if (literalCount > 286 || distanceCount > 30) throw new Error("Invalid deflate stream: code counts");
      lengths.fill(0, 0, 19);
      for (let i = 0; i < codeLengthCount; i++) lengths[CODE_LENGTH_ORDER[i]!] = bits(3);
      const codeLengths = buildTable(lengths, 19, codeLengthScratch);
      const all = literalCount + distanceCount;
      const decoded = new Uint8Array(all);
      for (let i = 0; i < all;) {
        const entry = codeLengths.map[bits(codeLengths.bits)]!;
        if (!entry) throw new Error("Invalid deflate stream: code length code");
        // `bits` consumed the whole table width: give back what the code did not use.
        state.pos -= codeLengths.bits - (entry & 15);
        const symbol = entry >>> 4;
        if (symbol < 16) {
          decoded[i++] = symbol;
        } else {
          let repeat: number;
          let value = 0;
          if (symbol === 16) {
            if (!i) throw new Error("Invalid deflate stream: repeat with no previous length");
            value = decoded[i - 1]!;
            repeat = 3 + bits(2);
          } else if (symbol === 17) {
            repeat = 3 + bits(3);
          } else {
            repeat = 11 + bits(7);
          }
          if (i + repeat > all) throw new Error("Invalid deflate stream: code lengths overflow");
          decoded.fill(value, i, i + repeat);
          i += repeat;
        }
        if (state.pos > totalBits) throw new Error("Invalid deflate stream: truncated");
      }
      if (!decoded[256]) throw new Error("Invalid deflate stream: no end-of-block code");
      literals = buildTable(decoded.subarray(0, literalCount), literalCount, literalScratch);
      distances = buildTable(decoded.subarray(literalCount), distanceCount, distanceScratch);
    } else {
      throw new Error("Invalid deflate stream: block type 3");
    }
    while (decodeSymbols(state, literals, distances) === BUFFER_FULL) {
      flush();
      if (stopped) break;
      if (sinceYield >= yieldEvery && options.pause) {
        sinceYield = 0;
        await options.pause();
      }
    }
  }
  if (!stopped) flush();
  if (stopped) return total;
  // Adler-32 trailer, big-endian, after the last block's byte.
  const p = (state.pos + 7) >>> 3;
  if (p + 4 > end) throw new Error("Invalid zlib stream: missing Adler-32");
  const expected = ((input[p]! << 24) | (input[p + 1]! << 16) | (input[p + 2]! << 8) | input[p + 3]!) >>> 0;
  if (adler !== expected) throw new Error("Invalid zlib stream: Adler-32 mismatch");
  return total;
}
