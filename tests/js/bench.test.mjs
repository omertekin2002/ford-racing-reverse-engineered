// Option parsing and track discovery in engine/scripts/bench.mjs (the browser run itself is manual: see docs/performance.md).
import assert from "node:assert/strict";
import path from "node:path";
import {test} from "node:test";
import {DEFAULT_TRACKS, installedTracks, parseOptions} from "../../engine/scripts/bench.mjs";

test("bench defaults to the fixed track set and the repository's artifacts", () => {
  const options = parseOptions([]);
  assert.deepEqual(options.tracks, DEFAULT_TRACKS);
  assert.equal(options.warmupFrames, 120);
  assert.equal(options.sampleFrames, 300);
  assert.equal(path.basename(options.out), "frame-stats.json");
  assert.equal(path.basename(path.dirname(options.out)), "bench");
  assert.equal(path.basename(options.site), "web");
});

test("bench parses track lists, --all and frame counts, and rejects bad values", () => {
  assert.deepEqual(parseOptions(["--tracks", "ENGAF, tmonza,"]).tracks, ["ENGAF", "tmonza"]);
  assert.equal(parseOptions(["--all"]).tracks, "all");
  assert.equal(parseOptions(["--sample-frames", "600"]).sampleFrames, 600);
  assert.throws(() => parseOptions(["--all", "--tracks", "ENGAF"]), /either --tracks or --all/);
  assert.throws(() => parseOptions(["--sample-frames", "601"]), /at most 600/);
  assert.throws(() => parseOptions(["--warmup-frames", "0"]), /positive integer/);
  assert.throws(() => parseOptions(["--bogus"]));
});

test("installed tracks need both the track model and its DATA/ASCII/TRACKS record", () => {
  const files = [
    "3DDATA/TRACKS/ENGAF/3dobjs.XBX", "DATA/ASCII/TRACKS/ENGAF.DAT",
    "3DDATA/TRACKS/TMONZA/3DOBJS.xbx", "data/ascii/tracks/tmonza.dat",
    "3DDATA/TRACKS/CONFIGS/config.txt",
    "3DDATA/TRACKS/NODATA/3dobjs.XBX",
    "DATA/ASCII/TRACKS/NOMODEL.DAT",
  ];
  assert.deepEqual(installedTracks(files), ["ENGAF", "TMONZA"]);
});

test("every default track is installed in the recorded game manifest", async () => {
  const {readFile} = await import("node:fs/promises");
  const manifest = JSON.parse(await readFile(new URL("../../analysis/game-file-manifest.json", import.meta.url), "utf8"));
  const tracks = installedTracks(manifest.map(entry => entry.path));
  for (const id of DEFAULT_TRACKS) assert.ok(tracks.includes(id), id);
  assert.equal(tracks.length, 125);
});
