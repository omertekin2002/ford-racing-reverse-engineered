/**
 * Bit-exact state hashing for the golden tests that guard allocation-free rewrites of the race loop.
 *
 * `GoldenHash` folds every number by its IEEE-754 bits (so -0, NaN payloads and the last ulp all count), every string
 * by its UTF-16 code units, booleans, null/undefined, and arrays, typed arrays and plain objects recursively with
 * object keys sorted. Two runs hash equal only when every field they visited holds the same value.
 */
const bits = new Float64Array(1);
const words = new Uint32Array(bits.buffer);

export class GoldenHash {
  /** Two independent 32-bit FNV-1a lanes, so a 64-bit digest. */
  private a = 0x811c9dc5;
  private b = 0x01000193 ^ 0x5bd1e995;

  private word(value: number): void {
    for (let shift = 0; shift < 32; shift += 8) {
      const byte = (value >>> shift) & 0xff;
      this.a = Math.imul(this.a ^ byte, 0x01000193);
      this.b = Math.imul(this.b ^ byte, 0x5bd1e995) ^ (this.b >>> 15);
    }
  }

  add(value: unknown): this {
    if (typeof value === "number") {
      this.word(1);
      bits[0] = value;
      this.word(words[0]!);
      this.word(words[1]!);
    } else if (typeof value === "string") {
      this.word(2);
      this.word(value.length);
      for (let i = 0; i < value.length; i++) this.word(value.charCodeAt(i));
    } else if (typeof value === "boolean") {
      this.word(value ? 3 : 4);
    } else if (value === undefined || value === null) {
      this.word(value === null ? 5 : 6);
    } else if (Array.isArray(value) || ArrayBuffer.isView(value)) {
      const list = value as ArrayLike<unknown>;
      this.word(7);
      this.word(list.length);
      for (let i = 0; i < list.length; i++) this.add(list[i]);
    } else if (typeof value === "object") {
      const keys = Object.keys(value).sort();
      this.word(8);
      this.word(keys.length);
      for (const key of keys) {
        this.add(key);
        this.add((value as Record<string, unknown>)[key]);
      }
    } else {
      throw new TypeError(`Cannot hash a ${typeof value}`);
    }
    return this;
  }

  digest(): string {
    return (this.a >>> 0).toString(16).padStart(8, "0") + (this.b >>> 0).toString(16).padStart(8, "0");
  }
}

/** Hash of one value on its own. */
export function goldenHash(value: unknown): string {
  return new GoldenHash().add(value).digest();
}

/**
 * V8's major.minor version. Its Math.sin/cos/pow and friends can round differently from one V8 release to the next
 * (Node 22 and Node 24 disagree on these runs), so each golden is recorded per engine: CI's Node 22 and the local
 * Node 24. A golden only proves that a rewrite kept the operations the same on one engine.
 */
export const v8Version = process.versions.v8.split(".").slice(0, 2).join(".");

/** The golden recorded for this V8, or a skip reason for `test(..., { skip })`. */
export function goldenFor(table: Readonly<Record<string, readonly string[]>>): { golden: readonly string[]; skip: false }
  | { golden: undefined; skip: string } {
  const golden = table[v8Version];
  return golden ? { golden, skip: false }
    : { golden: undefined, skip: `no golden recorded for V8 ${v8Version} (recorded: ${Object.keys(table).join(", ")})` };
}
