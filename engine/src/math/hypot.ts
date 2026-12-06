// Allocation-free twins of `Math.hypot` for two, three and four arguments.
//
// V8's `Math.hypot` is a variadic builtin: every call allocates a FixedDoubleArray for its arguments' absolute values
// (and a heap number for the result when the caller is not optimised), which made it one of the largest sources of
// per-frame garbage in a race. These functions run the same algorithm on locals, so they return bit-for-bit the same
// value as `Math.hypot` for every input (tests/hypot.test.ts checks this against V8 directly):
//
//   1. any infinite argument gives +Infinity, else any NaN gives NaN, else a largest magnitude of 0 gives +0;
//   2. otherwise each magnitude is divided by the largest one, squared, and the squares summed in argument order with
//      Kahan compensation; the result is sqrt(sum) * largest.
//
// The Rust port reproduces the same algorithm as `js_hypot` (rust/crates/fr3-formats/src/xbx.rs).

// The first term needs no compensation (it is added to a zero sum with a zero compensation, both exact), so it is
// written as a plain square; that keeps the functions small enough for V8 to inline into the per-substep code, where a
// call it did not inline boxed every argument and the result in fresh heap numbers.

/**
 * `NaN` read from a typed array. A global `NaN` in a branch that has never run is a generic global load in V8's
 * optimised code, and merging it with the computed result boxed every result in a fresh heap number. Holds the same
 * canonical quiet NaN that `Math.hypot` returns.
 */
const canonicalNaN = new Float64Array([NaN]);

export function hypot2(a: number, b: number): number {
  const x = Math.abs(a), y = Math.abs(b);
  let max = x > 0 ? x : 0;
  if (y > max) max = y;
  const n = x / max, m = y / max;
  const result = Math.sqrt(n * n + m * m) * max;
  return max === Infinity ? max : x !== x || y !== y ? canonicalNaN[0]! : max === 0 ? 0 : result;
}

export function hypot3(a: number, b: number, c: number): number {
  const x = Math.abs(a), y = Math.abs(b), z = Math.abs(c);
  let max = x > 0 ? x : 0;
  if (y > max) max = y;
  if (z > max) max = z;
  const n = x / max, m = y / max, o = z / max;
  const first = n * n, second = m * m, sum = first + second;
  const result = Math.sqrt(sum + (o * o - ((sum - first) - second))) * max;
  return max === Infinity ? max : x !== x || y !== y || z !== z ? canonicalNaN[0]! : max === 0 ? 0 : result;
}

export function hypot4(a: number, b: number, c: number, d: number): number {
  const x = Math.abs(a), y = Math.abs(b), z = Math.abs(c), w = Math.abs(d);
  let max = x > 0 ? x : 0;
  if (y > max) max = y;
  if (z > max) max = z;
  if (w > max) max = w;
  const n = x / max, m = y / max, o = z / max, p = w / max;
  const first = n * n, second = m * m;
  let sum = first + second;
  let compensation = (sum - first) - second;
  const third = o * o - compensation, partial = sum + third;
  compensation = (partial - sum) - third;
  sum = partial;
  const result = Math.sqrt(sum + (p * p - compensation)) * max;
  return max === Infinity ? max : x !== x || y !== y || z !== z || w !== w ? canonicalNaN[0]! : max === 0 ? 0 : result;
}

/**
 * `hypot3(v[0], v[1], v[2])`, with the same operations. It takes no numbers, so a call V8 does not inline boxes at most
 * its result, where a `hypot3` call it did not inline boxed all three arguments as well.
 */
export function hypot3Of(v: Readonly<ArrayLike<number>>): number {
  const x = Math.abs(v[0]!), y = Math.abs(v[1]!), z = Math.abs(v[2]!);
  let max = x > 0 ? x : 0;
  if (y > max) max = y;
  if (z > max) max = z;
  const n = x / max, m = y / max, o = z / max;
  const first = n * n, second = m * m, sum = first + second;
  const result = Math.sqrt(sum + (o * o - ((sum - first) - second))) * max;
  return max === Infinity ? max : x !== x || y !== y || z !== z ? canonicalNaN[0]! : max === 0 ? 0 : result;
}
