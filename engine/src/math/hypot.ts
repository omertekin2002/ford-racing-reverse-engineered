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

export function hypot2(a: number, b: number): number {
  const x = Math.abs(a), y = Math.abs(b);
  let max = 0;
  if (x > max) max = x;
  if (y > max) max = y;
  if (max === Infinity) return Infinity;
  if (x !== x || y !== y) return NaN;
  if (max === 0) return 0;
  let sum = 0, compensation = 0;
  let n = x / max, summand = n * n - compensation, preliminary = sum + summand;
  compensation = (preliminary - sum) - summand;
  sum = preliminary;
  n = y / max;
  summand = n * n - compensation;
  sum = sum + summand;
  return Math.sqrt(sum) * max;
}

export function hypot3(a: number, b: number, c: number): number {
  const x = Math.abs(a), y = Math.abs(b), z = Math.abs(c);
  let max = 0;
  if (x > max) max = x;
  if (y > max) max = y;
  if (z > max) max = z;
  if (max === Infinity) return Infinity;
  if (x !== x || y !== y || z !== z) return NaN;
  if (max === 0) return 0;
  let sum = 0, compensation = 0;
  let n = x / max, summand = n * n - compensation, preliminary = sum + summand;
  compensation = (preliminary - sum) - summand;
  sum = preliminary;
  n = y / max;
  summand = n * n - compensation;
  preliminary = sum + summand;
  compensation = (preliminary - sum) - summand;
  sum = preliminary;
  n = z / max;
  summand = n * n - compensation;
  sum = sum + summand;
  return Math.sqrt(sum) * max;
}

export function hypot4(a: number, b: number, c: number, d: number): number {
  const x = Math.abs(a), y = Math.abs(b), z = Math.abs(c), w = Math.abs(d);
  let max = 0;
  if (x > max) max = x;
  if (y > max) max = y;
  if (z > max) max = z;
  if (w > max) max = w;
  if (max === Infinity) return Infinity;
  if (x !== x || y !== y || z !== z || w !== w) return NaN;
  if (max === 0) return 0;
  let sum = 0, compensation = 0;
  let n = x / max, summand = n * n - compensation, preliminary = sum + summand;
  compensation = (preliminary - sum) - summand;
  sum = preliminary;
  n = y / max;
  summand = n * n - compensation;
  preliminary = sum + summand;
  compensation = (preliminary - sum) - summand;
  sum = preliminary;
  n = z / max;
  summand = n * n - compensation;
  preliminary = sum + summand;
  compensation = (preliminary - sum) - summand;
  sum = preliminary;
  n = w / max;
  summand = n * n - compensation;
  sum = sum + summand;
  return Math.sqrt(sum) * max;
}
