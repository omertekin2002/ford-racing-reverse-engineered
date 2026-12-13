#!/usr/bin/env node
// Headless per-track bench for the Rust browser build (web/build.sh's output), the Rust counterpart of
// engine/scripts/bench.mjs.
//
// Serves a built bundle from 127.0.0.1 (or takes the URL of one), and for each track opens
// index.html?track=<ID>&mode=<MODE>&autopilot&laps=<n> (RACING unless --mode names another) in headless Chromium through Playwright. It waits for the race
// screen and the Racing phase, lets the race run a fixed amount of race time on the autopilot, then samples a fixed
// window of the game's frames through `window.fr3Stats()`: frame times, draws and triangles. Every page error,
// console error, failed request, HTTP error and `fr3Stats().error` is recorded against its track. A track the bundle
// does not offer (no pack for it in packs.json) is reported as skipped, with the reason. Writes one JSON report and
// exits non-zero if any measured track had an error or never reached the race.
//
//   NODE_PATH=engine/node_modules node rust/crates/fr3-play/web/bench.mjs --site rust/target/fr3-play-web
//   ... --tracks ENGAF,TMONZA
//   ... --all --warmup-seconds 5 --sample-frames 60      # every track in the game manifest
//   ... --cup COMPETITION1 --round 1 --tracks JAPBF      # a COMP.DAT cup round (?cup=&round=), on its track
//   ... --mode DRAFTING --tracks ENGAF --warmup-seconds 10  # another mode (?mode=)
//
// See rust/README.md ("Benching the browser build"). Timings under software GL (SwiftShader) are not real-GPU numbers;
// draw and triangle counts are the stable baseline.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

import { installedTracks } from "../../../../engine/scripts/bench.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../..");
/** The TypeScript bench's default tracks, so the two reports line up. */
export const DEFAULT_TRACKS = ["ENGAF", "DTOWN1F", "TMONZA", "ICEAF"];
/** Race time run after the Racing phase starts, before sampling (the TypeScript bench's default). */
export const DEFAULT_WARMUP_SECONDS = 60;
export const DEFAULT_SAMPLE_FRAMES = 300;
/** OVERTAKE's and DRAFTING's defaults: their clock (DRTIME gives 17.5 s on ENGAF) ends the race well inside 60 s. */
export const TIMED_MODES = ["OVERTAKE", "DRAFTING"];
export const TIMED_WARMUP_SECONDS = 3;
export const TIMED_SAMPLE_FRAMES = 120;
/**
 * Laps per race. The page's default is three, which a short track can finish inside the warm-up and the sample at a
 * real GPU's frame rate; nine (the menu's most) keeps the car racing however long the bench runs.
 */
export const DEFAULT_LAPS = 9;
/** The speed smoke.mjs takes as the car having got going on the autopilot. */
export const MOVING_MPH = 20;
/** The game's statistics keep at most 600 frame times (`FrameTimes` in src/game.rs); the bench matches that limit. */
export const MAX_SAMPLE_FRAMES = 600;
/** Every track the game ships, as `scripts/build_web.py` records them (125 tracks). */
export const DEFAULT_MANIFEST = path.join(ROOT, "analysis/game-file-manifest.json");
/** The modes `?mode=` races (`PLAYABLE_MODES` in src/session.rs). */
export const MODES = ["RACING", "RACING_BOOST", "ELIMINATION", "RACELINE", "OVERTAKE", "DRAFTING"];
/** What a mode races whatever ROPT says (src/session.rs: `*_CARS` less the player, `*_LAPS`). */
export const FIXED_BY_MODE = {
  ELIMINATION: {opponents: 5, laps: 3},
  RACELINE: {opponents: 5},
  OVERTAKE: {opponents: 5, laps: 1},
  DRAFTING: {opponents: 5, laps: 1},
};

const USAGE = `Usage: node rust/crates/fr3-play/web/bench.mjs [options]
  (with Playwright resolvable, e.g. NODE_PATH=engine/node_modules)

  --site <dir>          Built bundle, web/build.sh's OUT (default: rust/target/fr3-play-web)
  --url <url>           Bench a bundle already served at this URL instead of serving --site
  --out <file>          Report path (default: artifacts/bench/rust-frame-stats.json)
  --tracks <A,B,...>    Track ids to measure (default: ${DEFAULT_TRACKS.join(",")})
  --all                 Every track in the game manifest and the bundle's packs.json; tracks the
                        bundle has no pack for are listed as skipped
  --manifest <file>     Game file manifest for --all (default: analysis/game-file-manifest.json)
  --car <id>            Player car (default: the page's, FORD_GT)
  --laps <n>            Laps per race (default: ${DEFAULT_LAPS}, so no race finishes while it is measured)
  --field <same|mixed>  Race the AI the menus' FIELD picks, their car packs fetched (default: the sweep lineup)
  --opponents <n>       AI cars, 0 to 5 (default: 5)
  --mode <mode>         ${MODES.join(", ")} (default: RACING). OVERTAKE and DRAFTING
                        end on their clock, so they default to a short warm-up and sample.
                        ELIMINATION, RACELINE, OVERTAKE and DRAFTING race 5 rivals, and all but RACELINE
                        fix their laps: those modes refuse --opponents and --laps
  --cup <id>            Race a COMP.DAT cup's round instead (?cup=&round=): its car, rivals, laps, mode and
                        difficulty; --tracks names the round's track, which the race must be on
  --round <k>           The cup's round, from 1 (default: 1)
  --warmup-seconds <s>  Race time to run after the race starts before sampling (default: ${DEFAULT_WARMUP_SECONDS};
                        ${TIMED_WARMUP_SECONDS} for ${TIMED_MODES.join(" and ")})
  --sample-frames <n>   Game frames to sample per track, at most ${MAX_SAMPLE_FRAMES} (default: ${DEFAULT_SAMPLE_FRAMES};
                        ${TIMED_SAMPLE_FRAMES} for ${TIMED_MODES.join(" and ")})
  --width <px>          Browser viewport width (default: 1280)
  --height <px>         Browser viewport height (default: 720)
  --timeout <s>         Per-track time limit in seconds (default: 600)
  -h, --help            Show this help
`;

const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".json": "application/json", ".wasm": "application/wasm", ".txt": "text/plain; charset=utf-8",
  ".css": "text/css; charset=utf-8", ".png": "image/png", ".ico": "image/x-icon",
};

function positiveNumber(value, name) {
  const number = Number(value);
  if (!Number.isFinite(number) || number <= 0) throw new Error(`${name} must be a positive number, got ${value}`);
  return number;
}

function positiveInt(value, name) {
  const number = Number(value);
  if (!Number.isInteger(number) || number < 1) throw new Error(`${name} must be a positive integer, got ${value}`);
  return number;
}

/** The command line as options. Relative paths resolve against `cwd`. */
export function parseOptions(argv, cwd = process.cwd()) {
  const { values } = parseArgs({
    args: argv,
    options: {
      site: { type: "string" }, url: { type: "string" }, out: { type: "string" }, tracks: { type: "string" },
      all: { type: "boolean" }, manifest: { type: "string" }, car: { type: "string" }, laps: { type: "string" },
      field: { type: "string" }, opponents: { type: "string" }, cup: { type: "string" }, round: { type: "string" },
      mode: { type: "string" },
      "warmup-seconds": { type: "string" }, "sample-frames": { type: "string" },
      width: { type: "string" }, height: { type: "string" }, timeout: { type: "string" },
      help: { type: "boolean", short: "h" },
    },
    strict: true,
  });
  if (values.all && values.tracks) throw new Error("Pass either --tracks or --all, not both");
  if (values.site && values.url) throw new Error("Pass either --site or --url, not both");
  const mode = values.mode?.trim().toUpperCase() ?? "RACING";
  if (!MODES.includes(mode)) throw new Error(`--mode must be one of ${MODES.join(", ")}, got ${values.mode}`);
  // The race ignores a field size or lap count its mode fixes: refuse one, and report what it races.
  const fixed = FIXED_BY_MODE[mode] ?? {};
  for (const name of ["opponents", "laps"]) {
    if (fixed[name] !== undefined && values[name] !== undefined) {
      throw new Error(`--mode ${mode} fixes --${name} at ${fixed[name]}: drop --${name}`);
    }
  }
  // Explicit, or null: `raceWindow` picks the default for the mode raced (a cup round's mode shows only in the race).
  const sampleFrames = values["sample-frames"] === undefined ? null
    : positiveInt(values["sample-frames"], "--sample-frames");
  if (sampleFrames > MAX_SAMPLE_FRAMES) throw new Error(`--sample-frames must be at most ${MAX_SAMPLE_FRAMES}`);
  const laps = fixed.laps ?? positiveInt(values.laps ?? DEFAULT_LAPS, "--laps");
  if (laps > 9) throw new Error("--laps must be at most 9 (the menu's most)");
  const field = values.field?.trim().toLowerCase() ?? null;
  if (field !== null && !["same", "mixed"].includes(field)) throw new Error(`--field must be same or mixed, got ${values.field}`);
  const opponents = fixed.opponents ?? (values.opponents === undefined ? null : Number(values.opponents));
  if (opponents !== null && !(Number.isInteger(opponents) && opponents >= 0 && opponents <= 5)) {
    throw new Error(`--opponents must be 0 to 5, got ${values.opponents}`);
  }
  const ids = list => list.split(",").map(id => id.trim().toUpperCase()).filter(Boolean);
  const tracks = values.all ? "all" : ids(values.tracks ?? DEFAULT_TRACKS.join(","));
  if (tracks !== "all" && !tracks.length) throw new Error("--tracks names no track");
  const cup = values.cup?.trim().toUpperCase() || null;
  if (values.round !== undefined && !cup) throw new Error("--round needs --cup");
  const round = cup ? positiveInt(values.round ?? 1, "--round") : null;
  if (cup) {
    if (values.all || values.tracks === undefined) throw new Error("--cup needs --tracks with the round's track");
    for (const name of ["car", "laps", "field", "opponents", "mode"]) {
      if (values[name] !== undefined) throw new Error(`--cup sets the race's ${name}: drop --${name}`);
    }
  }
  return {
    help: Boolean(values.help),
    site: values.url ? null : path.resolve(cwd, values.site ?? path.join(ROOT, "rust/target/fr3-play-web")),
    url: values.url ? siteBase(values.url) : null,
    out: path.resolve(cwd, values.out ?? path.join(ROOT, "artifacts/bench/rust-frame-stats.json")),
    tracks,
    manifest: path.resolve(cwd, values.manifest ?? DEFAULT_MANIFEST),
    car: values.car ? values.car.trim().toUpperCase() : null,
    laps,
    field,
    opponents,
    mode,
    cup,
    round,
    warmupSeconds: values["warmup-seconds"] === undefined ? null
      : positiveNumber(values["warmup-seconds"], "--warmup-seconds"),
    sampleFrames,
    width: positiveInt(values.width ?? 1280, "--width"),
    height: positiveInt(values.height ?? 720, "--height"),
    timeoutMs: positiveInt(values.timeout ?? 600, "--timeout") * 1000,
  };
}

/** The directory URL a bundle is served from, given it or its index.html (query and hash dropped), with no trailing slash. */
export function siteBase(url) {
  const parsed = new URL(url);
  parsed.search = "";
  parsed.hash = "";
  parsed.pathname = parsed.pathname.replace(/\/index\.html$/i, "/").replace(/\/+$/, "");
  return parsed.toString().replace(/\/+$/, "");
}

/**
 * The warm-up and sample for a race in `mode` (`fr3Stats().mode`): the explicit ones, else OVERTAKE's and DRAFTING's
 * short defaults (their clock ends the race), else the usual ones.
 */
export function raceWindow(options, mode) {
  const timed = TIMED_MODES.includes(mode);
  return {
    warmupSeconds: options.warmupSeconds ?? (timed ? TIMED_WARMUP_SECONDS : DEFAULT_WARMUP_SECONDS),
    sampleFrames: options.sampleFrames ?? (timed ? TIMED_SAMPLE_FRAMES : DEFAULT_SAMPLE_FRAMES),
  };
}

/**
 * The race page for one track: straight into a `mode` race (RACING by default) on the autopilot (see `run` in
 * src/lib.rs), against the
 * sweep lineup, or the AI the menus' FIELD (`same` or `mixed`) picks. With a `cup`, its `round` (on `trackId`, its
 * track) on the autopilot instead: the cup sets the car, the field, the laps and the mode.
 */
export function raceUrl(base, trackId, {
  car = null, laps = DEFAULT_LAPS, field = null, opponents = null, mode = "RACING", cup = null, round = null,
} = {}) {
  if (cup) return `${base}/index.html?${new URLSearchParams({ cup, round: String(round ?? 1) })}&autopilot`;
  const params = new URLSearchParams({ track: trackId, mode });
  if (car) params.set("car", car);
  params.set("laps", String(laps));
  if (field) params.set("field", field);
  if (opponents !== null) params.set("opponents", String(opponents));
  // `autopilot` is a flag: the page only asks whether it is present.
  return `${base}/index.html?${params}&autopilot`;
}

/** The value at quantile `q` of sorted `values`, picked as `FrameTimes::summary` in src/game.rs picks it. */
export function percentile(sorted, q) {
  if (!sorted.length) return null;
  return sorted[Math.round((sorted.length - 1) * q)];
}

/** Count, mean, p50, p95 and max of `values` (null when there are none), rounded to `digits` decimals. */
export function summarize(values, digits = 3) {
  const finite = values.filter(Number.isFinite);
  if (!finite.length) return { count: 0, mean: null, p50: null, p95: null, max: null };
  const sorted = [...finite].sort((a, b) => a - b);
  const round = value => Number(value.toFixed(digits));
  return {
    count: sorted.length,
    mean: round(sorted.reduce((sum, value) => sum + value, 0) / sorted.length),
    p50: round(percentile(sorted, 0.5)),
    p95: round(percentile(sorted, 0.95)),
    max: round(sorted[sorted.length - 1]),
  };
}

/**
 * Per-frame values from the page's samples: one sample per animation frame, each `{ t, frames, ... }` with the
 * frame's timestamp and the game's frame counter. A game frame is a sample whose counter moved on from the one
 * before; its time is the time since the previous game frame. Returns `{ frameMs, draws, triangles }` arrays.
 */
export function gameFrames(samples) {
  const frameMs = [], draws = [], triangles = [];
  let previous = null;
  for (const sample of samples) {
    if (previous && sample.frames > previous.frames) {
      // Several game frames between two samples cannot happen (a game frame is an animation frame); spread the
      // time over them rather than count one long frame if it ever does.
      const count = sample.frames - previous.frames;
      for (let i = 0; i < count; i++) frameMs.push((sample.t - previous.t) / count);
      draws.push(sample.draws);
      triangles.push(sample.triangles);
    }
    if (!previous || sample.frames !== previous.frames) previous = sample;
  }
  return { frameMs, draws, triangles };
}

/** Track ids in a bundle's packs.json (`{ tracks: { ID: "track-id.pak" } }`), upper-cased. */
export function packTracks(packList) {
  return Object.keys(packList?.tracks ?? {}).map(id => id.toUpperCase()).sort();
}

export const NOT_IN_BUNDLE = "no pack for it in the bundle's packs.json, so the Rust menu does not offer it";

/**
 * Which tracks to race and which to skip. `requested` is a list of ids or "all"; `offered` the bundle's tracks
 * (packs.json); `installed` the game's tracks (the manifest), for --all. A track the bundle does not offer is skipped
 * with the reason; with --all, a bundle built from the whole game (`--tracks all`) offers every track the Rust menu
 * does (a database record, a model and a racing line that is a closed circuit), so the skipped list is the gap.
 */
export function resolveTracks(requested, offered, installed = []) {
  const offers = new Set(offered.map(id => id.toUpperCase()));
  const wanted = requested === "all"
    ? [...new Set([...installed, ...offered].map(id => id.toUpperCase()))].sort()
    : [...new Set(requested.map(id => id.toUpperCase()))];
  const race = [], skipped = [];
  for (const trackId of wanted) {
    if (offers.has(trackId)) race.push(trackId);
    else skipped.push({ trackId, reason: NOT_IN_BUNDLE });
  }
  return { total: wanted.length, race, skipped };
}

/**
 * An error entry for a page event, or null when the event is not an error. Kinds: `page` (an uncaught exception),
 * `console` (console.error), `network` (a request that failed), `http` (a response of 400 or more), `stats`
 * (`fr3Stats().error`, the game's own report of what stopped it) and `menu` (`fr3Stats().message` on the menu: a race
 * that failed to load, such as an undecodable pack or an unknown car, goes back to the menu and shows why). `race`
 * entries (never reached the race, left it) come from the bench itself.
 */
export function classifyEvent(event) {
  switch (event.type) {
    case "pageerror": return { kind: "page", message: event.message };
    case "console": return event.level === "error" ? { kind: "console", message: event.text } : null;
    case "requestfailed": return { kind: "network", message: `${event.url} ${event.errorText ?? "failed"}` };
    case "response": return event.status >= 400 ? { kind: "http", message: `HTTP ${event.status} ${event.url}` } : null;
    case "stats":
      if (event.error) return { kind: "stats", message: String(event.error) };
      return event.screen === "menu" && event.message ? { kind: "menu", message: String(event.message) } : null;
    default: throw new Error(`Unknown page event ${event.type}`);
  }
}

/** Whether the game's statistics show a race that will not start: an error, or the menu showing why it failed. */
export function startupFailed(stats) {
  return Boolean(stats?.error || (stats?.screen === "menu" && stats?.message));
}

/** Whether a measured track fails the gate: any error, or no race (the race screen, then the Racing phase). */
export function trackFailed(result) {
  return result.errors.length > 0 || !result.started;
}

/** The report's totals: tracks considered, raced cleanly, failed (errors or no race), with errors, and skipped. */
export function totals(results, skipped) {
  const failed = results.filter(trackFailed);
  return {
    tracks: results.length + skipped.length,
    measured: results.length,
    raced: results.length - failed.length,
    failed: failed.length,
    withErrors: results.filter(result => result.errors.length).length,
    notStarted: results.filter(result => !result.started).length,
    notMoving: results.filter(result => result.started && !result.moving).length,
    skipped: skipped.length,
  };
}

/** The process's exit code: 1 when any measured track failed or nothing was measured, else 0. */
export function exitCode(results) {
  return results.length === 0 || results.some(trackFailed) ? 1 : 0;
}

/**
 * Run in the page: animation frames until the race has advanced `seconds` of race time past `from` (the game's
 * `raceSeconds`), or the game reports an error or leaves the Racing phase. Resolves with the last statistics and
 * the most mph seen.
 */
export const WARM_UP = ({ from, seconds }) => new Promise(resolve => {
  let maxMph = 0;
  const step = () => {
    let stats = {};
    try { stats = window.fr3Stats?.() ?? {}; } catch (error) { stats = { error: String(error) }; }
    if (Number.isFinite(stats.mph)) maxMph = Math.max(maxMph, stats.mph);
    if (stats.error || stats.phase !== "Racing" || stats.raceSeconds - from >= seconds) resolve({ stats, maxMph });
    else requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
});

/**
 * Run in the page: sample `window.fr3Stats()` at every animation frame until `frames` game frames have passed (the
 * counter moved on `frames` times), or the game reports an error or leaves the Racing phase. Resolves with the
 * samples (see `gameFrames`), the last statistics and the most mph seen.
 */
export const SAMPLE_FRAMES = ({ frames }) => new Promise(resolve => {
  const samples = [];
  let first = null, maxMph = 0;
  const step = t => {
    let stats = {};
    try { stats = window.fr3Stats?.() ?? {}; } catch (error) { stats = { error: String(error) }; }
    if (Number.isFinite(stats.mph)) maxMph = Math.max(maxMph, stats.mph);
    samples.push({ t, frames: stats.frames, raceSeconds: stats.raceSeconds, draws: stats.draws, triangles: stats.triangles });
    first ??= stats.frames;
    if (stats.error || stats.phase !== "Racing" || stats.frames - first >= frames) resolve({ samples, stats, maxMph });
    else requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
});

/** How long the bench waits for a failed track's page to report its own error before closing it. */
export const DIAGNOSTIC_TIMEOUT_MS = 5000;

/** `promise`'s value, or `fallback` if it rejects or has not settled within `ms`. */
export async function settleWithin(promise, ms, fallback) {
  let timer;
  try {
    return await Promise.race([
      promise.catch(() => fallback),
      new Promise(resolve => { timer = setTimeout(() => resolve(fallback), ms); }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

/** Serve `root` read-only on 127.0.0.1. */
async function serve(root) {
  const server = createServer(async (request, response) => {
    try {
      const url = new URL(request.url ?? "/", "http://127.0.0.1");
      let file = path.join(root, decodeURIComponent(url.pathname));
      if (!file.startsWith(root + path.sep) && file !== root) throw Object.assign(new Error("outside root"), { code: "ENOENT" });
      if ((await stat(file)).isDirectory()) file = path.join(file, "index.html");
      const info = await stat(file);
      response.writeHead(200, {
        "Content-Type": CONTENT_TYPES[path.extname(file).toLowerCase()] ?? "application/octet-stream",
        "Content-Length": info.size, "Cache-Control": "no-store",
      });
      if (request.method === "HEAD") response.end();
      else createReadStream(file).pipe(response);
    } catch (error) {
      response.writeHead(error?.code === "ENOENT" || error?.code === "ENOTDIR" ? 404 : 500).end();
    }
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  return { server, base: `http://127.0.0.1:${server.address().port}` };
}

/** The checkout the bench runs from (not necessarily the one the bundle was built from). */
function benchRevision() {
  try {
    const head = execFileSync("git", ["-C", ROOT, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    const dirty = execFileSync("git", ["-C", ROOT, "status", "--porcelain", "--", "rust/crates"], { encoding: "utf8" }).trim();
    return dirty ? `${head}-dirty` : head;
  } catch {
    return null;
  }
}

async function measureTrack(browser, base, trackId, options) {
  const errors = [];
  // Settles at the first error: a track that has one fails the gate, so the wait for its race stops there (a pack
  // the server lacks leaves the game on its loading screen, which would otherwise hold the track to its timeout).
  let firstError;
  const errorSeen = new Promise(resolve => { firstError = resolve; });
  const record = event => {
    const entry = classifyEvent(event);
    if (entry) {
      errors.push(entry);
      firstError(entry);
    }
  };
  const context = await browser.newContext({ viewport: { width: options.width, height: options.height } });
  const page = await context.newPage();
  page.on("pageerror", error => record({ type: "pageerror", message: error.message }));
  page.on("console", message => record({ type: "console", level: message.type(), text: message.text() }));
  page.on("requestfailed", request => record({ type: "requestfailed", url: request.url(), errorText: request.failure()?.errorText }));
  page.on("response", response => record({ type: "response", status: response.status(), url: response.url() }));
  const deadline = Date.now() + options.timeoutMs;
  const remaining = () => Math.max(1, deadline - Date.now());
  const beforeDeadline = async (promise, what) => {
    let timer;
    try {
      return await Promise.race([
        promise,
        new Promise((_, reject) => { timer = setTimeout(() => reject(new Error(`${what} timed out`)), remaining()); }),
      ]);
    } finally {
      clearTimeout(timer);
    }
  };
  /**
   * The statistics once `test` holds for them (or the race will not start), polled every 50 ms; or the first error,
   * or the track's deadline (which also bounds reading the statistics back from the page).
   */
  const until = (test, what) => beforeDeadline(Promise.race([
    page.waitForFunction(test, undefined, { timeout: remaining(), polling: 50 }).then(handle => handle.jsonValue()),
    errorSeen.then(entry => { throw new Error(`stopped waiting after the first error (${entry.kind})`); }),
  ]), "waiting").catch(error => { throw new Error(`${what}: ${error.message.split("\n")[0]}`); });
  /** `until`, then a failure carrying the statistics if they show the race will not start. */
  const stage = async (test, what) => {
    const stats = await until(test, what);
    if (startupFailed(stats)) throw Object.assign(new Error(`${what}: the race did not start`), { stats });
    return stats;
  };
  const result = {
    trackId, carId: null, started: false, moving: false, maxMph: 0, adapter: null,
    timings: { firstFrameMs: null, raceScreenMs: null, racingMs: null }, errors,
  };
  const t0 = Date.now();
  const noteError = stats => record({ type: "stats", error: stats?.error, screen: stats?.screen, message: stats?.message });
  try {
    await page.goto(raceUrl(base, trackId, options), { timeout: remaining() });
    // Each wait also ends when the game reports an error or is back on the menu showing why the race failed.
    await stage(() => {
      const s = window.fr3Stats?.();
      return s && (s.frames > 0 || s.error || (s.screen === "menu" && s.message)) ? s : null;
    }, "no first frame");
    result.timings.firstFrameMs = Date.now() - t0;
    await stage(() => {
      const s = window.fr3Stats?.();
      return s && (s.screen === "race" || s.error || (s.screen === "menu" && s.message)) ? s : null;
    }, "never reached the race screen");
    result.timings.raceScreenMs = Date.now() - t0;
    const racing = await stage(() => {
      const s = window.fr3Stats?.();
      return s && (s.phase === "Racing" || s.error || (s.screen === "menu" && s.message)) ? s : null;
    }, "never reached the Racing phase");
    result.timings.racingMs = Date.now() - t0;
    if (racing.track?.toUpperCase() !== trackId) {
      errors.push({ kind: "race", message: `raced ${racing.track} instead of ${trackId}` });
    }
    result.started = true;
    result.carId = racing.car ?? null;
    result.adapter = racing.adapter ?? null;
    const span = raceWindow(options, racing.mode);
    result.mode = racing.mode ?? null;
    const warmup = await beforeDeadline(page.evaluate(WARM_UP, { from: racing.raceSeconds, seconds: span.warmupSeconds }), "warm-up");
    result.warmup = {
      seconds: span.warmupSeconds,
      raceSeconds: Number((warmup.stats.raceSeconds - racing.raceSeconds).toFixed(1)),
      frames: warmup.stats.frames - racing.frames,
    };
    const sample = warmup.stats.error || warmup.stats.phase !== "Racing" ? null
      : await beforeDeadline(page.evaluate(SAMPLE_FRAMES, { frames: span.sampleFrames }), "sampling");
    const stats = sample?.stats ?? warmup.stats;
    noteError(stats);
    result.maxMph = Number(Math.max(racing.mph ?? 0, warmup.maxMph, sample?.maxMph ?? 0).toFixed(1));
    result.moving = result.maxMph > MOVING_MPH;
    if (!stats.error && stats.phase !== "Racing") {
      errors.push({ kind: "race", message: `left the Racing phase (${stats.phase}) before the sample ended` });
    }
    if (sample) {
      const frames = gameFrames(sample.samples);
      result.sample = {
        frames: frames.frameMs.length,
        // From the first sampled animation frame, where the sampled frames start, not the warm-up's last reading.
        raceSeconds: Number((stats.raceSeconds - sample.samples[0].raceSeconds).toFixed(1)),
        frameMs: summarize(frames.frameMs),
        draws: summarize(frames.draws, 1),
        triangles: summarize(frames.triangles, 1),
      };
    }
    // The game's own frame-time summary, over its last 300 to 600 frames (warm-up included).
    result.gameFrameMs = { mean: stats.meanMs, p50: stats.p50Ms, p95: stats.p95Ms, p99: stats.p99Ms };
    result.atEnd = { phase: stats.phase, raceSeconds: stats.raceSeconds, lap: stats.lap, place: stats.place, mph: stats.mph };
  } catch (error) {
    if (error.stats) noteError(error.stats);
    else {
      // The game may have reported why it stopped; keep that as well as the bench's own reason. A page whose main
      // thread is wedged (the usual reason for a timeout) never runs this, so give up on it after a few seconds.
      noteError(await settleWithin(
        page.evaluate(() => { try { return window.fr3Stats?.() ?? null; } catch { return null; } }), DIAGNOSTIC_TIMEOUT_MS, null));
    }
    errors.push({ kind: "race", message: `${trackId}: ${error.message}` });
  } finally {
    await context.close();
  }
  return result;
}

function describe(result) {
  if (trackFailed(result)) return `FAILED\n  ${result.errors.map(e => `${e.kind}: ${e.message}`).join("\n  ") || "never reached the race"}\n`;
  const s = result.sample;
  return `${s.frameMs.p50} ms/frame (p50, p95 ${s.frameMs.p95}), ${s.draws.p50} draws, ${s.triangles.p50} triangles, `
    + `${result.moving ? "" : "NOT MOVING, "}max ${result.maxMph} mph, race screen at ${result.timings.raceScreenMs} ms\n`;
}

async function main() {
  const options = parseOptions(process.argv.slice(2));
  if (options.help) {
    process.stdout.write(USAGE);
    return 0;
  }
  if (options.site) {
    try {
      await stat(path.join(options.site, "fr3_play_bg.wasm"));
      await stat(path.join(options.site, "packs.json"));
    } catch {
      throw new Error(`No built bundle at ${options.site}. Build it first (from rust/):\n`
        + "  crates/fr3-play/web/build.sh ../game target/fr3-play-web --tracks all");
    }
  }
  let installed = [];
  if (options.tracks === "all") {
    try {
      installed = installedTracks(JSON.parse(await readFile(options.manifest, "utf8")).map(entry => entry.path));
    } catch (error) {
      throw new Error(`Cannot read the game manifest ${options.manifest}: ${error.message}`);
    }
  }
  let chromium;
  try {
    ({ chromium } = createRequire(import.meta.url)("playwright"));
  } catch {
    throw new Error("Playwright is missing: run `npm --prefix engine ci` and `npx --prefix engine playwright install chromium`, "
      + "then run the bench with NODE_PATH=engine/node_modules");
  }
  const served = options.site ? await serve(options.site) : null;
  const base = served?.base ?? options.url;
  let browser;
  try {
    const response = await fetch(`${base}/packs.json`);
    if (!response.ok) throw new Error(`${base}/packs.json: HTTP ${response.status}`);
    const offered = packTracks(await response.json());
    // Which build is measured: the bench's checkout may not be the one the bundle was built from.
    const wasm = await fetch(`${base}/fr3_play_bg.wasm`);
    if (!wasm.ok) throw new Error(`${base}/fr3_play_bg.wasm: HTTP ${wasm.status}`);
    const wasmSha256 = createHash("sha256").update(Buffer.from(await wasm.arrayBuffer())).digest("hex");
    const plan = resolveTracks(options.tracks, offered, installed);
    process.stderr.write(`[bench] ${plan.race.length} of ${plan.total} track(s) to race, ${plan.skipped.length} skipped `
      + `(the bundle offers ${offered.length})\n`);
    // As smoke.mjs launches it: SwiftShader keeps WebGL2 available in headless Chromium without a GPU.
    browser = await chromium.launch({ headless: true, args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
    const results = [];
    for (const [index, trackId] of plan.race.entries()) {
      process.stderr.write(`[bench] ${index + 1}/${plan.race.length} ${trackId} ... `);
      const result = await measureTrack(browser, base, trackId, options);
      results.push(result);
      process.stderr.write(describe(result));
    }
    const adapter = results.find(result => result.adapter)?.adapter ?? null;
    const report = {
      generatedUtc: new Date().toISOString(),
      benchRevision: benchRevision(),
      bundle: { location: options.site ?? options.url, wasmSha256 },
      browser: { name: "chromium", version: browser.version() },
      adapter,
      softwareGl: /swiftshader|llvmpipe|software|softpipe/i.test(adapter ?? ""),
      viewport: { width: options.width, height: options.height },
      car: options.car,
      laps: options.cup ? null : options.laps,
      field: options.field,
      opponents: options.opponents,
      mode: options.cup ? null : options.mode,
      cup: options.cup,
      round: options.round,
      // null: each race's mode picks it (`raceWindow`); tracks[].warmup.seconds and .sample.frames say what ran.
      warmupSeconds: options.warmupSeconds,
      sampleFrames: options.sampleFrames,
      totals: totals(results, plan.skipped),
      skipped: plan.skipped,
      tracks: results,
    };
    await mkdir(path.dirname(options.out), { recursive: true });
    await writeFile(options.out, JSON.stringify(report, null, 2) + "\n");
    const t = report.totals;
    process.stderr.write(`[bench] ${t.tracks} track(s): ${t.raced} raced cleanly, ${t.failed} failed (${t.withErrors} with errors, `
      + `${t.notStarted} never raced), ${t.skipped} skipped, ${t.notMoving} raced without getting past ${MOVING_MPH} mph\n`);
    process.stderr.write(`[bench] wrote ${path.relative(process.cwd(), options.out) || options.out} (adapter: ${adapter})\n`);
    if (!results.length) process.stderr.write("[bench] no track was measured\n");
    const failed = results.filter(trackFailed);
    if (failed.length) process.stderr.write(`[bench] failed: ${failed.map(result => result.trackId).join(", ")}\n`);
    return exitCode(results);
  } finally {
    await browser?.close();
    if (served) {
      served.server.closeAllConnections();
      served.server.close();
    }
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then(code => { process.exitCode = code; }, error => {
    process.stderr.write(`[bench] ${error.message}\n`);
    process.exitCode = 1;
  });
}
