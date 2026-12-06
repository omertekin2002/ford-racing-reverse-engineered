import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import test from "node:test";
import { constants, deflateSync, inflateSync } from "node:zlib";

import { adler32Update, inflateZlibStream } from "../src/vfs/inflateStream.js";

const DEMO_BKGNDS = new URL("../../game/GRAPHICS/GAME/BKGNDS/graphics.pcg", import.meta.url);

async function inflateAll(stream: Uint8Array, options?: Parameters<typeof inflateZlibStream>[2]): Promise<Buffer> {
  const parts: Buffer[] = [];
  await inflateZlibStream(stream, chunk => { parts.push(Buffer.from(chunk)); }, options);
  return Buffer.concat(parts);
}

test("the streaming inflater matches zlib on stored, fixed, dynamic, RLE and Huffman-only streams", async () => {
  let seed = 7;
  const random = Buffer.alloc(300_000).map(() => (seed = (seed * 1103515245 + 12345) >>> 0) >>> 24);
  const text = Buffer.from("the quick brown fox jumps over the lazy dog ".repeat(20_000));
  // RGBA-like runs: short-distance overlapping matches (distance 4) and long ones.
  const pixels = Buffer.alloc(1 << 20).map((_, i) => (i % 4 === 3 ? 255 : (i >> 12) & 0xff));
  for (const [name, data] of [["random", random], ["text", text], ["pixels", pixels], ["empty", Buffer.alloc(0)]] as const) {
    for (const strategy of [constants.Z_DEFAULT_STRATEGY, constants.Z_FIXED, constants.Z_HUFFMAN_ONLY, constants.Z_RLE]) {
      for (const level of [0, 1, 6, 9]) {
        const stream = new Uint8Array(deflateSync(data, { level, strategy }));
        assert.ok((await inflateAll(stream)).equals(data), `${name} strategy ${strategy} level ${level}`);
      }
    }
  }
});

test("the streaming inflater stops when the sink says so, pauses on schedule and rejects bad streams", async () => {
  const data = Buffer.alloc(4 << 20).map((_, i) => (i * 31) >>> 7);
  const stream = new Uint8Array(deflateSync(data, { level: 1 }));
  // Chunks are views into one reused buffer, never larger than ~256 KiB.
  const seen: Uint8Array[] = [];
  let pauses = 0;
  const total = await inflateZlibStream(stream, chunk => { seen.push(chunk); }, {
    yieldEvery: 1 << 20, pause: async () => { pauses++; },
  });
  assert.equal(total, data.length);
  assert.ok(seen.every(chunk => chunk.byteLength <= 1 << 18 && chunk.buffer === seen[0]!.buffer));
  assert.ok(pauses >= 3 && pauses <= 4, `${pauses} pauses`);
  let calls = 0;
  const stopped = await inflateZlibStream(stream, () => ++calls < 3);
  assert.equal(calls, 3);
  assert.ok(stopped < data.length);

  await assert.rejects(inflateAll(stream, { maxOutput: data.length - 1 }), /exceeds declared size/);
  const badAdler = stream.slice();
  badAdler[badAdler.length - 1] = badAdler[badAdler.length - 1]! ^ 1;
  await assert.rejects(inflateAll(badAdler), /Adler-32/);
  await assert.rejects(inflateAll(stream.slice(0, stream.length >> 1)), /truncated|code/);
  await assert.rejects(inflateAll(new Uint8Array([0x78, 0x9c, 0xff, 0xff])), /block type 3|code|truncated/);
  await assert.rejects(inflateAll(new Uint8Array([0x12, 0x34, 0, 0])), /zlib header/);
  // Junk after the Adler-32 trailer is ignored, as the PCG files' stale sizes require.
  const junk = new Uint8Array([...stream, 1, 2, 3, 4, 5]);
  assert.ok((await inflateAll(junk)).equals(data));
  assert.equal(adler32Update(1, new Uint8Array(0)), 1);
});

test("the streaming inflater reproduces BKGNDS byte for byte", { skip: !existsSync(DEMO_BKGNDS) }, async () => {
  const file = new Uint8Array(readFileSync(DEMO_BKGNDS));
  const expected = inflateSync(file.subarray(4));
  let offset = 0;
  let same = true;
  await inflateZlibStream(file.subarray(4), chunk => {
    same &&= expected.subarray(offset, offset + chunk.length).equals(chunk);
    offset += chunk.length;
  });
  assert.equal(offset, expected.length);
  assert.ok(same);
});
