// Option parsing, track discovery and the allocation/GC summaries in engine/scripts/bench.mjs (the browser run itself
// is manual: see docs/performance.md).
import assert from "node:assert/strict";
import path from "node:path";
import {test} from "node:test";
import {
  ALLOCATION_SAMPLING_INTERVAL, DEFAULT_TRACKS, DEFAULT_WARMUP_SECONDS, MAX_FRAME_SECONDS, RUN_FRAMES,
  decodeSourceMapMappings, installFrameGate, installedTracks, originalPosition, parseOptions, summarizeGcEvents,
  summarizeHeapProfile,
} from "../../engine/scripts/bench.mjs";

test("bench defaults to the fixed track set and the repository's artifacts", () => {
  const options = parseOptions([]);
  assert.deepEqual(options.tracks, DEFAULT_TRACKS);
  assert.equal(options.warmupSeconds, DEFAULT_WARMUP_SECONDS);
  assert.equal(options.warmupFrames, null);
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
  assert.throws(() => parseOptions(["--warmup-seconds", "0"]), /positive number/);
  assert.throws(() => parseOptions(["--warmup-seconds", "30", "--warmup-frames", "120"]), /either --warmup-seconds/);
  assert.throws(() => parseOptions(["--bogus"]));
});

test("the warm-up is race seconds by default, or a frame count instead", () => {
  assert.deepEqual(pick(parseOptions(["--warmup-seconds", "2.5"])), {warmupSeconds: 2.5, warmupFrames: null});
  assert.deepEqual(pick(parseOptions(["--warmup-frames", "120"])), {warmupSeconds: null, warmupFrames: 120});
  function pick({warmupSeconds, warmupFrames}) { return {warmupSeconds, warmupFrames}; }
});

test("the warm-up counts race time as the engine does, at most MAX_FRAME_SECONDS a frame", async () => {
  const queue = [];
  const saved = globalThis.requestAnimationFrame;
  globalThis.requestAnimationFrame = callback => queue.push(callback);
  // Run frames `ms` apart until the warm-up resolves.
  const drive = async (options, ms) => {
    let done = null;
    const running = RUN_FRAMES({maxFrameSeconds: MAX_FRAME_SECONDS, ...options}).then(result => { done = result; });
    for (let timestamp = 1000; done === null && queue.length; timestamp += ms) {
      queue.shift()(timestamp);
      await Promise.resolve();
    }
    await running;
    return done;
  };
  try {
    const near = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} vs ${expected}`);
    // A 60 fps GPU: race time keeps up with the frames (the first frame only sets the clock).
    const gpu = await drive({seconds: 1}, 1000 / 60);
    assert.equal(gpu.frames, 61);
    near(gpu.raceSeconds, 1);
    // SwiftShader at 100 ms a frame: the engine advances 50 ms a frame, so a second of race takes 20 frames, not 10.
    const software = await drive({seconds: 1}, 100);
    assert.equal(software.frames, 21);
    near(software.raceSeconds, 1);
    // A frame count runs exactly that many frames, whatever race time they cover.
    const counted = await drive({frames: 5, seconds: null}, 100);
    assert.equal(counted.frames, 5);
    near(counted.raceSeconds, 0.2);
  } finally {
    globalThis.requestAnimationFrame = saved;
  }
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

test("relative --out and --site paths resolve from the directory npm was run in", () => {
  const saved = process.env.INIT_CWD;
  try {
    process.env.INIT_CWD = path.resolve("/tmp/fr3-root");
    const options = parseOptions(["--out", "artifacts/bench/before.json", "--site", "site"]);
    assert.equal(options.out, path.resolve("/tmp/fr3-root/artifacts/bench/before.json"));
    assert.equal(options.site, path.resolve("/tmp/fr3-root/site"));
    assert.equal(parseOptions(["--out", "/abs/report.json"]).out, path.resolve("/abs/report.json"));
  } finally {
    if (saved === undefined) delete process.env.INIT_CWD;
    else process.env.INIT_CWD = saved;
  }
});

test("source map mappings decode to 1-based original positions", () => {
  // Line 0: column 0 → source 0 line 0 col 0; column 4 → source 0 line 2 col 1. Line 1: column 2 → source 1 line 4 col 0.
  const map = {sources: ["engine/src/a.ts", "engine/src/b.ts"]};
  const decoded = decodeSourceMapMappings("AAAA,IAEC;ECED");
  assert.deepEqual(decoded, [[[0, 0, 0, 0], [4, 0, 2, 1]], [[2, 1, 4, 0]]]);
  assert.deepEqual(originalPosition(map, decoded, 0, 3), {source: "engine/src/a.ts", line: 1, column: 1});
  assert.deepEqual(originalPosition(map, decoded, 0, 9), {source: "engine/src/a.ts", line: 3, column: 2});
  assert.deepEqual(originalPosition(map, decoded, 1, 5), {source: "engine/src/b.ts", line: 5, column: 1});
  assert.equal(originalPosition(map, decoded, 1, 1), null);
  assert.equal(originalPosition(map, decoded, 7, 0), null);
  assert.throws(() => decodeSourceMapMappings("A!AA"), /Invalid source map/);
});

test("heap profiles total every sampled byte and charge built-in allocations to their caller", () => {
  const frame = (functionName, url, lineNumber, columnNumber) => ({functionName, url, lineNumber, columnNumber});
  const bundle = "http://127.0.0.1:1/native/fr3-engine.js?v=1";
  const profile = {
    head: {callFrame: frame("(root)", "", -1, -1), selfSize: 0, children: [
      {callFrame: frame("tick", bundle, 0, 0), selfSize: 100, children: [
        {callFrame: frame("tyreForce", bundle, 0, 4), selfSize: 3000, children: [
          {callFrame: frame("hypot", "", -1, -1), selfSize: 500, children: []},
        ]},
        {callFrame: frame("push", "", -1, -1), selfSize: 400, children: []},
      ]},
      {callFrame: frame("(garbage collector)", "", -1, -1), selfSize: 50, children: []},
    ]},
    samples: [{size: 1}, {size: 2}],
  };
  const sourceMap = {map: {sources: ["engine/src/physics/vehiclePhysics.ts"]}, decoded: decodeSourceMapMappings("AAAA,IAEC")};
  const summary = summarizeHeapProfile(profile, {frames: 10, top: 3, sourceMap});
  assert.equal(summary.allocatedBytes, 4050);
  assert.equal(summary.allocatedBytesPerFrame, 405);
  assert.equal(summary.frames, 10);
  assert.equal(summary.samples, 2);
  assert.equal(summary.samplingIntervalBytes, ALLOCATION_SAMPLING_INTERVAL);
  assert.deepEqual(summary.topSites.map(site => [site.functionName, site.via ?? null, site.bytes, site.source]), [
    ["tyreForce", null, 3000, "engine/src/physics/vehiclePhysics.ts:3"],
    ["tyreForce", "hypot", 500, "engine/src/physics/vehiclePhysics.ts:3"],
    ["tick", "push", 400, "engine/src/physics/vehiclePhysics.ts:1"],
  ]);
  assert.deepEqual({...summary.topSites[0], source: undefined}, {
    functionName: "tyreForce", script: "native/fr3-engine.js", line: 1, column: 5, source: undefined,
    bytes: 3000, bytesPerFrame: 300, share: 0.7407,
  });
  // Without a matching source map the sites keep their bundle positions.
  assert.equal(summarizeHeapProfile(profile, {frames: 10}).topSites[0].source, null);
});

test("GC summaries count main-thread MinorGC and MajorGC events, complete or begin/end", () => {
  const meta = (pid, tid, name) => ({ph: "M", name: "thread_name", pid, tid, ts: 0, args: {name}});
  const events = [
    meta(1, 1, "CrRendererMain"), meta(1, 2, "ThreadPoolForegroundWorker"),
    {ph: "X", name: "MinorGC", pid: 1, tid: 1, ts: 10, dur: 1500},
    {ph: "X", name: "MinorGC", pid: 1, tid: 2, ts: 11, dur: 9000},
    {ph: "B", name: "MajorGC", pid: 1, tid: 1, ts: 100},
    {ph: "E", name: "MajorGC", pid: 1, tid: 1, ts: 4100},
    {ph: "X", name: "V8.GCScavenger", pid: 1, tid: 1, ts: 20, dur: 700},
  ];
  assert.deepEqual(summarizeGcEvents(events, {frames: 4}), {count: 2, minor: 1, major: 1, totalMs: 5.5, msPerFrame: 1.375});
  assert.throws(() => summarizeGcEvents(events.slice(2), {frames: 4}), /CrRendererMain/);
});

test("frame gate holds the animation loop at both measurement boundaries", async () => {
  let nextNative = 1;
  const nativeQueue = new Map();
  const target = {
    requestAnimationFrame(cb) {
      const id = nextNative++;
      nativeQueue.set(id, cb);
      return id;
    },
    cancelAnimationFrame(id) {
      nativeQueue.delete(id);
    },
  };
  const flush = timestamp => {
    const batch = [...nativeQueue.entries()];
    nativeQueue.clear();
    for (const [, cb] of batch) cb(timestamp);
  };

  const gate = installFrameGate(target);
  const seenTimestamps = [];
  let frameId;
  const tick = timestamp => {
    seenTimestamps.push(timestamp);
    frameId = target.requestAnimationFrame(tick);
  };
  frameId = target.requestAnimationFrame(tick);

  // Unheld: frames run normally.
  flush(16);
  flush(32);
  assert.equal(seenTimestamps.length, 2);
  assert.equal(nativeQueue.size, 1);

  // Holding cancels the pending native callback so nothing runs while CDP starts.
  gate.hold();
  assert.equal(nativeQueue.size, 0);
  flush(48);
  assert.equal(seenTimestamps.length, 2);

  // runFrames(3) runs exactly 3 ticks, strips the hold gap from resumed timestamps, and immediately re-holds.
  let done = false;
  const sampling = gate.runFrames(3).then(() => { done = true; });
  assert.equal(nativeQueue.size, 1);
  flush(532);
  flush(548);
  assert.equal(seenTimestamps.length, 4);
  assert.equal(done, false);
  flush(564);
  await sampling;
  assert.equal(done, true);
  assert.equal(seenTimestamps.length, 5);
  assert.ok(Math.abs((seenTimestamps[2] - seenTimestamps[1]) - 1000 / 60) < 1e-6);
  assert.ok(Math.abs((seenTimestamps[3] - seenTimestamps[2]) - 16) < 1e-6);
  assert.ok(Math.abs((seenTimestamps[4] - seenTimestamps[3]) - 16) < 1e-6);
  assert.equal(nativeQueue.size, 0);
  flush(580);
  assert.equal(seenTimestamps.length, 5);

  // Cancelling a parked callback removes it cleanly.
  target.cancelAnimationFrame(frameId);
  gate.runFrames(1);
  assert.equal(nativeQueue.size, 0);
});
