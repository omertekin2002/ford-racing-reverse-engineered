import assert from "node:assert/strict";
import test from "node:test";
import { deflateSync } from "node:zlib";

import { decodePcgEntryRgba, findPcgEntry, parsePcg, type PcgEntry } from "../src/formats/pcg.js";
import { extractPcgEntries, PCG_CROP_MARGIN_TEXELS, PcgStreamPass, pcgKeptRegion } from "../src/formats/pcgExtract.js";

interface SyntheticEntry { name: string; encoding: 0 | 1; stored: [number, number]; logical: [number, number]; extra?: number }

/** Build a PCG with each entry's payload filled with a position-dependent pattern (and optional trailing bytes). */
function buildPcg(entries: readonly SyntheticEntry[]): Uint8Array {
  const dirEnd = 16 + entries.length * 16;
  const payloadBase = (dirEnd + 127) & ~127;
  const spans = entries.map(({ encoding, stored: [w, h], extra = 0 }) => {
    const payload = encoding === 1 ? 16 * Math.ceil(w / 4) * Math.ceil(h / 4) : 4 * w * h;
    return 128 + payload + extra;
  });
  const total = payloadBase + spans.reduce((a, b) => a + b, 0);
  const bytes = new Uint8Array(total);
  const view = new DataView(bytes.buffer);
  view.setUint32(0, entries.length, true);
  view.setUint32(4, 2004, true);
  let relative = 0;
  entries.forEach((entry, index) => {
    view.setUint32(16 + index * 16, relative, true);
    bytes.set(new TextEncoder().encode(entry.name.slice(0, 12)), 16 + index * 16 + 4);
    const start = payloadBase + relative;
    const [w, h] = entry.stored;
    const payloadBytes = spans[index]! - 128 - (entry.extra ?? 0);
    view.setUint32(start + 0x04, entry.encoding, true);
    view.setUint32(start + 0x08, w, true);
    view.setUint32(start + 0x0c, h, true);
    view.setUint32(start + 0x10, entry.logical[0], true);
    view.setUint32(start + 0x14, entry.logical[1], true);
    view.setUint32(start + 0x1c, 1, true);
    view.setUint32(start + 0x20, 1, true);
    view.setUint32(start + 0x24, 1, true);
    view.setUint32(start + 0x28, payloadBytes, true);
    for (let i = 0; i < payloadBytes + (entry.extra ?? 0); i++) bytes[start + 128 + i] = (i * 7 + index * 31 + (i >> 9)) & 0xff;
    relative += spans[index]!;
  });
  return bytes;
}

/** FR3's 4-byte declared size + zlib wrapper, optionally with junk after the stream. */
function wrap(pcg: Uint8Array, junk = 0): Uint8Array {
  const size = new Uint8Array(4);
  new DataView(size.buffer).setUint32(0, pcg.length, true);
  return new Uint8Array(Buffer.concat([size, deflateSync(pcg, { level: 1 }), Buffer.alloc(junk, 0xaa)]));
}

const ENTRIES: SyntheticEntry[] = [
  { name: "small", encoding: 1, stored: [16, 8], logical: [12, 8] },
  { name: "background", encoding: 0, stored: [256, 256], logical: [240, 135], extra: 4096 },
  { name: "full", encoding: 0, stored: [64, 32], logical: [64, 32] },
  { name: "longername1", encoding: 0, stored: [128, 128], logical: [100, 60] },
  { name: "last", encoding: 1, stored: [32, 32], logical: [32, 32] },
];

/** The kept region of `whole`'s payload, rows packed at the kept width. */
function keptBytes(whole: PcgEntry, width: number, height: number): Uint8Array {
  if (whole.encoding === "dxt3" || (width === whole.storedWidth && height === whole.storedHeight)) return whole.payload;
  const out = new Uint8Array(width * height * 4);
  for (let row = 0; row < height; row++) {
    out.set(whole.payload.subarray(row * whole.storedWidth * 4, row * whole.storedWidth * 4 + width * 4), row * width * 4);
  }
  return out;
}

function assertMatches(got: PcgEntry | undefined, whole: PcgEntry, crop: boolean): void {
  assert.ok(got, whole.name);
  const { payload: _a, payloadWidth, payloadHeight, ...fields } = got;
  const { payload: _b, ...wholeFields } = whole;
  assert.deepEqual(fields, wholeFields, whole.name);
  const { width, height } = pcgKeptRegion(whole, crop);
  const cropped = width !== whole.storedWidth || height !== whole.storedHeight;
  assert.deepEqual([payloadWidth, payloadHeight], cropped ? [width, height] : [undefined, undefined], whole.name);
  assert.deepEqual(got.payload, keptBytes(whole, width, height), whole.name);
  assert.equal(got.payload.buffer.byteLength, got.payload.byteLength, `${whole.name} owns a tight buffer`);
}

test("streamed PCG entries equal parsePcg's, cropped to the sampled texels plus a margin, wrapped or bare", async () => {
  const pcg = buildPcg(ENTRIES);
  const whole = parsePcg(pcg);
  for (const file of [wrap(pcg), pcg]) {
    for (const crop of [false, true]) {
      const got = await extractPcgEntries(file, ["background", "small", "full", "last", "longername1", "missing"], { cropToLogical: crop });
      for (const entry of whole.entries) assertMatches(got.get(entry.name), entry, crop);
      assert.equal(got.get("missing"), undefined);
    }
  }
  // A 240×135 logical image in 256×256 keeps 242×137; an entry already at its logical size is not cropped.
  assert.deepEqual(pcgKeptRegion(whole.entries[1]!, true), { width: 240 + PCG_CROP_MARGIN_TEXELS, height: 137 });
  assert.deepEqual(pcgKeptRegion(whole.entries[2]!, true), { width: 64, height: 32 });
  assert.deepEqual(pcgKeptRegion(whole.entries[0]!, true), { width: 16, height: 8 }, "DXT3 is never cropped");
  // findPcgEntry's 8-character fallback and case-insensitivity apply.
  const fallback = await extractPcgEntries(wrap(pcg), ["LONGERNAME_OTHER", "BACKGROUND"]);
  assert.equal(fallback.get("LONGERNAME_OTHER")?.name, findPcgEntry(whole, "LONGERNAME_OTHER")!.name);
  assert.equal(fallback.get("BACKGROUND")?.name, "background");
});

test("decoding a cropped entry gives the stored decode's top-left region", async () => {
  const pcg = buildPcg(ENTRIES);
  const whole = findPcgEntry(parsePcg(pcg), "background")!;
  const got = (await extractPcgEntries(wrap(pcg), ["background"], { cropToLogical: true })).get("background")!;
  const full = decodePcgEntryRgba(whole);
  const cropped = decodePcgEntryRgba(got);
  const width = got.payloadWidth!;
  for (let row = 0; row < got.payloadHeight!; row++) {
    assert.deepEqual(cropped.subarray(row * width * 4, (row + 1) * width * 4),
      full.subarray(row * whole.storedWidth * 4, row * whole.storedWidth * 4 + width * 4));
  }
});

test("a running pass takes requests it has not passed yet, refuses earlier ones, and stops once it has all", async () => {
  // Large enough that the inflater hands back many chunks.
  const pcg = buildPcg([
    { name: "zero", encoding: 0, stored: [512, 512], logical: [512, 512] },
    { name: "first", encoding: 0, stored: [512, 512], logical: [512, 512] },
    { name: "middle", encoding: 0, stored: [512, 512], logical: [512, 512] },
    { name: "late", encoding: 0, stored: [512, 512], logical: [512, 512] },
  ]);
  const whole = parsePcg(pcg);
  // Yield often, so the test runs between chunks as a page would between frames.
  const pass = new PcgStreamPass({ yieldEveryBytes: 64 << 10 });
  const first = pass.request("first")!;
  const middle = pass.request("middle")!;
  const run = pass.run(wrap(pcg));
  assertMatches(await first, whole.entries[1]!, false);
  // "first" is read, so the pass is past "zero"; "late" is still ahead while "middle" keeps it running.
  assert.equal(pass.request("zero"), undefined, "an entry the stream has passed needs a new pass");
  const late = pass.request("late");
  assert.ok(late, "a later entry joins the running pass");
  assert.equal(pass.request("first"), first, "a repeated name shares its promise");
  await run;
  assertMatches(await middle, whole.entries[2]!, false);
  assertMatches(await late, whole.entries[3]!, false);
  assert.equal(pass.done, true);
  assert.equal(pass.request("zero"), undefined, "a finished pass takes no more requests");

  // A pass asked only for the first entry stops inflating before the end of the file.
  const early = new PcgStreamPass();
  const onlyFirst = early.request("zero")!;
  const file = wrap(pcg);
  await early.run(file);
  assert.ok(await onlyFirst);
  assert.equal(early.request("late"), undefined);
});

test("a stream the native inflater rejects falls back to a whole inflate; an unreadable file rejects every request", async () => {
  const pcg = buildPcg(ENTRIES);
  const whole = parsePcg(pcg);
  // Junk after the zlib stream makes DecompressionStream fail; unpackFr3Resource's fallback accepts it.
  const got = await extractPcgEntries(wrap(pcg, 64), ["background", "last"], { cropToLogical: true });
  assertMatches(got.get("background"), findPcgEntry(whole, "background")!, true);
  assertMatches(got.get("last"), findPcgEntry(whole, "last")!, true);

  const broken = wrap(pcg).slice(0, 200);
  await assert.rejects(extractPcgEntries(broken, ["background"]));
  const aborted = new PcgStreamPass();
  const request = aborted.request("background")!;
  aborted.abort(new Error("HTTP 404"));
  await assert.rejects(request, /HTTP 404/);
  assert.equal(aborted.request("background"), request);
  assert.equal(aborted.request("other"), undefined);
});
