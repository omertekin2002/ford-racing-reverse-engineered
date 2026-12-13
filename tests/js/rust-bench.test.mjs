// Option parsing, track resolution, frame summaries and the error gate in rust/crates/fr3-play/web/bench.mjs (the
// browser run itself is manual: see rust/README.md, "Benching the browser build").
import assert from "node:assert/strict";
import {readFile} from "node:fs/promises";
import path from "node:path";
import {test} from "node:test";
import {
  DEFAULT_LAPS, DEFAULT_MANIFEST, DEFAULT_SAMPLE_FRAMES, DEFAULT_TRACKS, DEFAULT_WARMUP_SECONDS, NOT_IN_BUNDLE,
  SAMPLE_FRAMES, TIMED_SAMPLE_FRAMES, TIMED_WARMUP_SECONDS, WARM_UP, classifyEvent, exitCode, gameFrames, packTracks,
  parseOptions, percentile, raceUrl, raceWindow,
  resolveTracks, settleWithin, siteBase, startupFailed, summarize, totals, trackFailed,
} from "../../rust/crates/fr3-play/web/bench.mjs";
import {DEFAULT_TRACKS as TS_DEFAULT_TRACKS, installedTracks} from "../../engine/scripts/bench.mjs";

test("the Rust bench defaults to the TypeScript bench's tracks and warm-up, and the repository's paths", () => {
  const options = parseOptions([], "/work");
  assert.deepEqual(options.tracks, DEFAULT_TRACKS);
  assert.deepEqual(DEFAULT_TRACKS, TS_DEFAULT_TRACKS);
  assert.equal(options.warmupSeconds, null);
  assert.equal(options.sampleFrames, null);
  assert.deepEqual(raceWindow(options, "RACING"),
    { warmupSeconds: DEFAULT_WARMUP_SECONDS, sampleFrames: DEFAULT_SAMPLE_FRAMES });
  assert.equal(options.laps, DEFAULT_LAPS);
  assert.equal(options.car, null);
  assert.equal(options.field, null);
  assert.equal(options.opponents, null);
  assert.equal(options.mode, "RACING");
  assert.equal(options.cup, null);
  assert.equal(options.round, null);
  assert.equal(options.url, null);
  assert.equal(options.manifest, DEFAULT_MANIFEST);
  assert.ok(options.site.endsWith(path.join("rust", "target", "fr3-play-web")));
  assert.ok(options.out.endsWith(path.join("artifacts", "bench", "rust-frame-stats.json")));
  assert.equal(options.timeoutMs, 600_000);
});

test("the Rust bench parses its options and rejects bad values", () => {
  assert.deepEqual(parseOptions(["--tracks", "engaf, TMonza,"]).tracks, ["ENGAF", "TMONZA"]);
  assert.equal(parseOptions(["--all"]).tracks, "all");
  assert.equal(parseOptions(["--car", "rs200"]).car, "RS200");
  assert.equal(parseOptions(["--laps", "2"]).laps, 2);
  assert.equal(parseOptions(["--field", "SAME"]).field, "same");
  assert.equal(parseOptions(["--opponents", "0"]).opponents, 0);
  assert.throws(() => parseOptions(["--field", "match"]), /same or mixed/);
  assert.throws(() => parseOptions(["--opponents", "6"]), /0 to 5/);
  assert.equal(parseOptions(["--warmup-seconds", "5", "--sample-frames", "60"]).warmupSeconds, 5);
  assert.equal(parseOptions(["--sample-frames", "600"]).sampleFrames, 600);
  assert.deepEqual(pick(parseOptions(["--width", "640", "--height", "480", "--timeout", "30"])), [640, 480, 30_000]);
  assert.equal(parseOptions(["--site", "bundle", "--out", "r.json"], "/work").site, path.resolve("/work/bundle"));
  assert.equal(parseOptions(["--out", "r.json"], "/work").out, path.resolve("/work/r.json"));
  const remote = parseOptions(["--url", "http://localhost:8765/index.html?autopilot"]);
  assert.equal(remote.url, "http://localhost:8765");
  assert.equal(remote.site, null);
  assert.throws(() => parseOptions(["--all", "--tracks", "ENGAF"]), /either --tracks or --all/);
  assert.throws(() => parseOptions(["--site", "a", "--url", "http://x/"]), /either --site or --url/);
  assert.throws(() => parseOptions(["--tracks", " , "]), /names no track/);
  assert.throws(() => parseOptions(["--sample-frames", "601"]), /at most 600/);
  assert.throws(() => parseOptions(["--laps", "10"]), /at most 9/);
  assert.throws(() => parseOptions(["--laps", "0"]), /positive integer/);
  assert.throws(() => parseOptions(["--warmup-seconds", "0"]), /positive number/);
  assert.throws(() => parseOptions(["--bogus"]));
  const cup = parseOptions(["--cup", "competition2", "--round", "3", "--tracks", "engcr"]);
  assert.deepEqual([cup.cup, cup.round, cup.tracks], ["COMPETITION2", 3, ["ENGCR"]]);
  assert.equal(parseOptions(["--cup", "COMPETITION1", "--tracks", "JAPBF"]).round, 1);
  assert.throws(() => parseOptions(["--round", "2"]), /--round needs --cup/);
  assert.throws(() => parseOptions(["--cup", "COMPETITION1"]), /--cup needs --tracks/);
  assert.throws(() => parseOptions(["--cup", "COMPETITION1", "--all"]), /--cup needs --tracks/);
  assert.throws(() => parseOptions(["--cup", "COMPETITION1", "--round", "0", "--tracks", "JAPBF"]), /positive integer/);
  assert.throws(() => parseOptions(["--cup", "COMPETITION1", "--tracks", "JAPBF", "--laps", "2"]), /drop --laps/);
  assert.throws(() => parseOptions(["--cup", "COMPETITION1", "--tracks", "JAPBF", "--car", "GT90"]), /drop --car/);
  assert.equal(parseOptions(["--mode", "drafting"]).mode, "DRAFTING");
  assert.throws(() => parseOptions(["--mode", "DUEL"]), /--mode must be one of/);
  // Fixed-grid modes report the field and laps they race, and refuse others.
  const drafting = parseOptions(["--mode", "DRAFTING"]);
  assert.deepEqual([drafting.opponents, drafting.laps], [5, 1]);
  // Timed modes end on their clock: a short warm-up and sample by default, an explicit one kept. The mode is the one
  // the race reports, so a cup's DRAFTING round gets them too.
  const timed = { warmupSeconds: TIMED_WARMUP_SECONDS, sampleFrames: TIMED_SAMPLE_FRAMES };
  assert.deepEqual(raceWindow(drafting, "DRAFTING"), timed);
  assert.deepEqual(raceWindow(parseOptions(["--cup", "COMPETITION10", "--round", "2", "--tracks", "ENGBF"]), "DRAFTING"),
    timed);
  const overtake = parseOptions(["--mode", "OVERTAKE", "--warmup-seconds", "8", "--sample-frames", "200"]);
  assert.deepEqual(raceWindow(overtake, "OVERTAKE"), { warmupSeconds: 8, sampleFrames: 200 });
  assert.throws(() => parseOptions(["--mode", "DRAFTING", "--opponents", "0"]), /fixes --opponents at 5: drop --opponents/);
  assert.throws(() => parseOptions(["--mode", "DRAFTING", "--laps", "9"]), /fixes --laps at 1: drop --laps/);
  assert.deepEqual(pickFixed(parseOptions(["--mode", "ELIMINATION"])), [5, 3]);
  const raceline = parseOptions(["--mode", "RACELINE", "--laps", "4"]);
  assert.deepEqual(pickFixed(raceline), [5, 4]);
  assert.throws(() => parseOptions(["--mode", "RACELINE", "--opponents", "2"]), /drop --opponents/);
  assert.deepEqual(pickFixed(parseOptions(["--mode", "RACING", "--opponents", "2", "--laps", "4"])), [2, 4]);
  assert.throws(() => parseOptions(["--cup", "COMPETITION1", "--tracks", "JAPBF", "--mode", "RACING"]), /drop --mode/);
  function pick({width, height, timeoutMs}) { return [width, height, timeoutMs]; }
  function pickFixed({opponents, laps}) { return [opponents, laps]; }
});

test("bundle URLs drop index.html, the query and trailing slashes; race URLs go straight into a race", () => {
  assert.equal(siteBase("http://127.0.0.1:8765/"), "http://127.0.0.1:8765");
  assert.equal(siteBase("http://127.0.0.1:8765/web/index.html?track=ENGAF#x"), "http://127.0.0.1:8765/web");
  assert.equal(siteBase("https://example.test/fr3/"), "https://example.test/fr3");
  const url = new URL(raceUrl("http://127.0.0.1:1", "TMONZA", {car: "RS200", laps: 4}));
  assert.equal(url.pathname, "/index.html");
  assert.equal(url.searchParams.get("track"), "TMONZA");
  assert.equal(url.searchParams.get("mode"), "RACING");
  assert.equal(url.searchParams.get("car"), "RS200");
  assert.equal(url.searchParams.get("laps"), "4");
  assert.ok(url.searchParams.has("autopilot"));
  assert.equal(new URL(raceUrl("http://h", "ENGAF")).searchParams.has("car"), false);
  const plain = new URL(raceUrl("http://h", "ENGAF")).searchParams;
  assert.equal(plain.has("field") || plain.has("opponents"), false, "the sweep lineup by default");
  const field = new URL(raceUrl("http://h", "ENGAF", {field: "same", opponents: 3})).searchParams;
  assert.equal(field.get("field"), "same");
  assert.equal(field.get("opponents"), "3");
  assert.equal(new URL(raceUrl("http://h", "ENGAF", {mode: "DRAFTING"})).searchParams.get("mode"), "DRAFTING");
  const cup = new URL(raceUrl("http://h", "ENGCR", {cup: "COMPETITION2", round: 3, laps: 9, car: "RS200"}));
  assert.equal(cup.searchParams.get("cup"), "COMPETITION2");
  assert.equal(cup.searchParams.get("round"), "3");
  assert.ok(cup.searchParams.has("autopilot"));
  for (const name of ["track", "mode", "car", "laps", "field", "opponents"]) {
    assert.equal(cup.searchParams.has(name), false, `the cup sets ${name}`);
  }
});

test("percentiles pick as the game's FrameTimes::summary does, and summaries round", () => {
  assert.equal(percentile([], 0.5), null);
  const sorted = Array.from({length: 101}, (_, i) => i);
  assert.equal(percentile(sorted, 0.5), 50);
  assert.equal(percentile(sorted, 0.95), 95);
  assert.equal(percentile([1, 2, 3, 4], 0.5), 3); // round(1.5) = 2, as Rust's f64::round
  assert.deepEqual(summarize([3, 1, 2, NaN, 4]), {count: 4, mean: 2.5, p50: 3, p95: 4, max: 4});
  assert.deepEqual(summarize([1 / 3], 2), {count: 1, mean: 0.33, p50: 0.33, p95: 0.33, max: 0.33});
  assert.deepEqual(summarize([]), {count: 0, mean: null, p50: null, p95: null, max: null});
});

test("game frames are the samples whose frame counter moved on, timed from the previous game frame", () => {
  const samples = [
    {t: 0, frames: 10, draws: 1, triangles: 10},
    {t: 16, frames: 10, draws: 1, triangles: 10}, // no new game frame
    {t: 40, frames: 11, draws: 2, triangles: 20},
    {t: 90, frames: 12, draws: 3, triangles: 30},
    {t: 150, frames: 14, draws: 4, triangles: 40}, // two game frames between samples
  ];
  assert.deepEqual(gameFrames(samples), {frameMs: [40, 50, 30, 30], draws: [2, 3, 4], triangles: [20, 30, 40]});
  assert.deepEqual(gameFrames([]), {frameMs: [], draws: [], triangles: []});
});

test("in-page loops warm up by race time and sample game frames, stopping on an error or a phase change", async () => {
  const run = async (loop, args, frames) => {
    const saved = {fr3Stats: globalThis.fr3Stats, requestAnimationFrame: globalThis.requestAnimationFrame, window: globalThis.window};
    let i = 0;
    globalThis.window = globalThis;
    globalThis.fr3Stats = () => frames[Math.min(i, frames.length - 1)];
    // Frame i's callback sees frames[i] (the last entry from then on).
    globalThis.requestAnimationFrame = callback => setImmediate(() => { callback(16 * i); i++; });
    try {
      return await loop(args);
    } finally {
      Object.assign(globalThis, saved);
    }
  };
  const racing = (frames, raceSeconds, mph = 30) => ({phase: "Racing", frames, raceSeconds, mph, draws: 5, triangles: 50});
  const warm = await run(WARM_UP, {from: 1, seconds: 2}, [racing(1, 1, 10), racing(2, 2, 40), racing(3, 3.1, 25), racing(4, 4)]);
  assert.equal(warm.stats.raceSeconds, 3.1);
  assert.equal(warm.maxMph, 40);
  const stopped = await run(WARM_UP, {from: 0, seconds: 60}, [racing(1, 1), {error: "lost the device"}]);
  assert.equal(stopped.stats.error, "lost the device");
  const sample = await run(SAMPLE_FRAMES, {frames: 2}, [racing(5, 1), racing(5, 1), racing(6, 1.1), racing(7, 1.2), racing(8, 1.3)]);
  assert.equal(sample.samples.length, 4);
  // Each sample keeps the race clock, so the sample's race time is measured from its first sampled frame.
  assert.deepEqual(sample.samples.map(s => s.raceSeconds), [1, 1, 1.1, 1.2]);
  assert.equal(gameFrames(sample.samples).frameMs.length, 2);
  const finished = await run(SAMPLE_FRAMES, {frames: 100}, [racing(5, 1), {...racing(6, 2), phase: "Finished"}]);
  assert.equal(finished.stats.phase, "Finished");
});

test("tracks the bundle has no pack for are skipped with the reason, the rest raced", () => {
  const offered = packTracks({tracks: {ENGAF: "track-engaf.pak", tmonza: "track-tmonza.pak", ICEAF: "track-iceaf.pak"}});
  assert.deepEqual(offered, ["ENGAF", "ICEAF", "TMONZA"]);
  assert.deepEqual(packTracks(null), []);
  const named = resolveTracks(DEFAULT_TRACKS, offered);
  assert.deepEqual(named.race, ["ENGAF", "TMONZA", "ICEAF"]);
  assert.deepEqual(named.skipped, [{trackId: "DTOWN1F", reason: NOT_IN_BUNDLE}]);
  assert.equal(named.total, 4);
  const all = resolveTracks("all", offered, ["ENGAF", "DTOWN1F", "OVAL1F", "TMONZA", "ICEAF"]);
  assert.deepEqual(all.race, ["ENGAF", "ICEAF", "TMONZA"]);
  assert.deepEqual(all.skipped.map(entry => entry.trackId), ["DTOWN1F", "OVAL1F"]);
  assert.equal(all.total, 5);
  // A track only the bundle has still counts, and duplicates collapse.
  assert.deepEqual(resolveTracks("all", ["CUSTOM"], []).race, ["CUSTOM"]);
  assert.deepEqual(resolveTracks(["engaf", "ENGAF"], offered).race, ["ENGAF"]);
});

test("--all covers every track in the recorded game manifest, and the default tracks are among them", async () => {
  const manifest = JSON.parse(await readFile(DEFAULT_MANIFEST, "utf8"));
  const installed = installedTracks(manifest.map(entry => entry.path));
  const plan = resolveTracks("all", DEFAULT_TRACKS, installed);
  assert.equal(plan.total, 125);
  assert.equal(plan.skipped.length, 121);
  assert.deepEqual(plan.race, [...DEFAULT_TRACKS].sort());
});

test("page errors, console errors, failed requests, HTTP errors and fr3Stats().error are errors", () => {
  assert.deepEqual(classifyEvent({type: "pageerror", message: "boom"}), {kind: "page", message: "boom"});
  assert.deepEqual(classifyEvent({type: "console", level: "error", text: "fr3: no track"}), {kind: "console", message: "fr3: no track"});
  assert.equal(classifyEvent({type: "console", level: "warning", text: "slow"}), null);
  assert.equal(classifyEvent({type: "console", level: "log", text: "fr3: ready"}), null);
  assert.deepEqual(classifyEvent({type: "requestfailed", url: "http://h/a.pak", errorText: "net::ERR_ABORTED"}),
    {kind: "network", message: "http://h/a.pak net::ERR_ABORTED"});
  assert.deepEqual(classifyEvent({type: "response", status: 404, url: "http://h/track-x.pak"}),
    {kind: "http", message: "HTTP 404 http://h/track-x.pak"});
  assert.equal(classifyEvent({type: "response", status: 200, url: "http://h/base.pak"}), null);
  assert.equal(classifyEvent({type: "response", status: 304, url: "http://h/base.pak"}), null);
  assert.deepEqual(classifyEvent({type: "stats", error: "fetch x: HTTP 404"}), {kind: "stats", message: "fetch x: HTTP 404"});
  assert.equal(classifyEvent({type: "stats", error: undefined}), null);
  assert.deepEqual(classifyEvent({type: "stats", screen: "menu", message: "UNKNOWN CAR NOPE"}),
    {kind: "menu", message: "UNKNOWN CAR NOPE"});
  assert.equal(classifyEvent({type: "stats", screen: "race", message: "NOT SHOWN"}), null);
  assert.throws(() => classifyEvent({type: "dialog"}), /Unknown page event/);
});

test("the gate fails a track with any error or no race, and the run when any track fails or none was measured", () => {
  const clean = {trackId: "ENGAF", started: true, moving: true, errors: []};
  const erred = {trackId: "TMONZA", started: true, moving: true, errors: [{kind: "console", message: "x"}]};
  const noRace = {trackId: "ICEAF", started: false, moving: false, errors: [{kind: "race", message: "timed out"}]};
  const slow = {trackId: "DTOWN1F", started: true, moving: false, errors: []};
  assert.equal(trackFailed(clean), false);
  assert.equal(trackFailed(erred), true);
  assert.equal(trackFailed(noRace), true);
  assert.equal(trackFailed({...noRace, errors: []}), true);
  assert.equal(trackFailed(slow), false);
  assert.equal(exitCode([clean, slow]), 0);
  assert.equal(exitCode([clean, erred]), 1);
  assert.equal(exitCode([noRace]), 1);
  assert.equal(exitCode([]), 1);
  assert.deepEqual(totals([clean, erred, noRace, slow], [{trackId: "OVAL1F", reason: NOT_IN_BUNDLE}]), {
    tracks: 5, measured: 4, raced: 2, failed: 2, withErrors: 2, notStarted: 1, notMoving: 1, skipped: 1,
  });
});

test("a failed track's diagnostic read gives up on a page that never answers", async () => {
  assert.equal(await settleWithin(Promise.resolve({error: "x"}), 1000, null).then(v => v.error), "x");
  assert.equal(await settleWithin(Promise.reject(new Error("closed")), 1000, null), null);
  const started = Date.now();
  assert.equal(await settleWithin(new Promise(() => {}), 20, "gave up"), "gave up");
  assert.ok(Date.now() - started < 1000);
});

test("a race goes nowhere when the game reports an error or is back on the menu with a message", () => {
  assert.equal(startupFailed({error: "no adapter"}), true);
  assert.equal(startupFailed({screen: "menu", message: "BAD PACK"}), true);
  assert.equal(startupFailed({screen: "menu"}), false);
  assert.equal(startupFailed({screen: "loading", message: "stale"}), false);
  assert.equal(startupFailed({screen: "race", phase: "Racing"}), false);
  assert.equal(startupFailed(null), false);
});
