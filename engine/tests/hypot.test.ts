import assert from "node:assert/strict";
import { test } from "node:test";

import { hypot2, hypot3, hypot3Of, hypot4 } from "../src/math/hypot.js";

const scratch = new Float64Array(1);
const words = new BigUint64Array(scratch.buffer);
const bits = (value: number) => {
  scratch[0] = value;
  return words[0]!;
};

/** A deterministic mix of special values, ordinary magnitudes, extreme exponents and raw bit patterns. */
function* samples(count: number): Generator<number> {
  const specials = [0, -0, 1, -1, NaN, Infinity, -Infinity, 5e-324, -5e-324, Number.MAX_VALUE, 1e-300, 1e300, 3, 4,
    0.1, 1e-9, 2 ** -1074, 2 ** 1023];
  let seed = 0x2545f491;
  const next = () => (seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) / 2 ** 32;
  for (let i = 0; i < count; i++) {
    const kind = next();
    if (kind < 0.1) yield specials[Math.floor(next() * specials.length)]!;
    else if (kind < 0.5) yield (next() - 0.5) * 200;
    else if (kind < 0.8) yield (next() - 0.5) * 10 ** (next() * 40 - 20);
    else {
      words[0] = BigInt(Math.floor(next() * 2 ** 32)) << 32n | BigInt(Math.floor(next() * 2 ** 32));
      yield scratch[0]!;
    }
  }
}

test("hypot2/3/4 return Math.hypot's exact bits for every input", () => {
  const values = [...samples(4 * 200_000)];
  for (let i = 0; i + 3 < values.length; i += 4) {
    const a = values[i]!, b = values[i + 1]!, c = values[i + 2]!, d = values[i + 3]!;
    // assert only on a mismatch: 600k assert calls would dominate the run.
    if (bits(hypot2(a, b)) !== bits(Math.hypot(a, b))) assert.fail(`hypot2(${a}, ${b})`);
    if (bits(hypot3(a, b, c)) !== bits(Math.hypot(a, b, c))) assert.fail(`hypot3(${a}, ${b}, ${c})`);
    if (bits(hypot3Of([a, b, c])) !== bits(Math.hypot(a, b, c))) assert.fail(`hypot3Of([${a}, ${b}, ${c}])`);
    if (bits(hypot4(a, b, c, d)) !== bits(Math.hypot(a, b, c, d))) assert.fail(`hypot4(${a}, ${b}, ${c}, ${d})`);
  }
  // V8's Kahan-compensated sum is not the correctly rounded result; the Rust port pins the same two cases.
  assert.equal(bits(hypot3(-127, -127, -119)), 0x406aee6c0e4dc1b9n);
  assert.equal(bits(hypot3(-127, -127, -118)), 0x406adccc9c019e92n);
  assert.equal(hypot3(-3, 4, 0), 5);
  assert.ok(Object.is(hypot3(-0, -0, -0), 0));
  assert.equal(hypot2(NaN, Infinity), Infinity);
  assert.ok(Number.isNaN(hypot4(1, NaN, 2, 3)));
});
