#!/usr/bin/env node
// Headless frame-stats benchmark for the native WebGL2 build.
//
// Serves a built site (scripts/build_web.py output) from 127.0.0.1, opens native.html in headless Chromium through
// Playwright, and for each track launches a Quick Race, lets it run past the start for a fixed amount of race time,
// resets the engine's frame stats, samples a fixed window of frames and records `window.__fr3.getFrameStats()`. Over
// the same window it records, through the Chrome DevTools Protocol, the JavaScript heap bytes allocated (including
// objects already collected), the garbage-collection pauses and the top allocation sites. Writes one JSON report.
//
//   npm --prefix engine run bench                         # default track set
//   npm --prefix engine run bench -- --tracks ENGAF,TMONZA
//   npm --prefix engine run bench -- --all                # every installed track
//
// See docs/performance.md for how to read the output. Timings under software GL (SwiftShader, llvmpipe) are not
// real-GPU numbers; draw-call, triangle and upload counts are the stable baseline.

import { execFileSync } from "node:child_process";
import { createReadStream, readFileSync } from "node:fs";
import { mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
export const DEFAULT_TRACKS = ["ENGAF", "DTOWN1F", "TMONZA", "ICEAF"];
/**
 * Race time run before sampling. V8 optimizes the race code as it runs, and the car physics first runs in the race
 * itself (its AI limits are precomputed), so a shorter warm-up samples code that still allocates. See
 * docs/performance.md, "The bench's warm-up".
 */
export const DEFAULT_WARMUP_SECONDS = 60;
/** The most race time the engine advances per frame (`dt` in `App.tick`, engine/src/app.ts). */
export const MAX_FRAME_SECONDS = 0.05;
/** Mean bytes between heap samples. Each sample is scaled to an unbiased estimate of the bytes allocated. */
export const ALLOCATION_SAMPLING_INTERVAL = 8192;
/** Allocation sites listed per track. */
export const TOP_ALLOCATION_SITES = 10;
/** Trace events V8 emits on the renderer main thread for each young- and old-generation collection. */
const GC_EVENTS = { MinorGC: "minor", MajorGC: "major" };

const USAGE = `Usage: npm --prefix engine run bench -- [options]

  --site <dir>          Built static site (default: artifacts/web)
  --out <file>          Report path (default: artifacts/bench/frame-stats.json); relative paths are
                        resolved from the directory npm was run in
  --tracks <A,B,...>    Track ids to measure (default: ${DEFAULT_TRACKS.join(",")})
  --all                 Measure every installed track in the site's game manifest
  --warmup-seconds <s>  Race time to run after the race starts before sampling (default: ${DEFAULT_WARMUP_SECONDS})
  --warmup-frames <n>   Run this many frames instead, whatever race time they cover (before
                        2026-12-07 the bench ran 120)
  --sample-frames <n>   Frames to sample per track, at most 600 (default: 300)
  --width <px>          Browser viewport width (default: 1280)
  --height <px>         Browser viewport height (default: 720)
  --timeout <s>         Per-track time limit in seconds (default: 600)
  -h, --help            Show this help
`;

const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8", ".json": "application/json", ".map": "application/json", ".svg": "image/svg+xml",
  ".png": "image/png", ".ico": "image/x-icon", ".txt": "text/plain; charset=utf-8", ".zip": "application/zip",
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

export function parseOptions(argv) {
  const { values } = parseArgs({
    args: argv,
    options: {
      site: { type: "string" }, out: { type: "string" }, tracks: { type: "string" }, all: { type: "boolean" },
      "warmup-seconds": { type: "string" }, "warmup-frames": { type: "string" }, "sample-frames": { type: "string" },
      width: { type: "string" }, height: { type: "string" }, timeout: { type: "string" },
      help: { type: "boolean", short: "h" },
    },
    strict: true,
  });
  if (values.all && values.tracks) throw new Error("Pass either --tracks or --all, not both");
  if (values["warmup-seconds"] !== undefined && values["warmup-frames"] !== undefined) {
    throw new Error("Pass either --warmup-seconds or --warmup-frames, not both");
  }
  const sampleFrames = positiveInt(values["sample-frames"] ?? 300, "--sample-frames");
  // The engine keeps the most recent 600 frames; a longer window would silently drop the oldest.
  if (sampleFrames > 600) throw new Error("--sample-frames must be at most 600 (the engine's frame window)");
  // `npm --prefix engine run bench` runs in engine/; resolve relative paths against the directory npm was run from.
  const cwd = process.env.INIT_CWD ?? process.cwd();
  return {
    help: Boolean(values.help),
    site: path.resolve(cwd, values.site ?? path.join(ROOT, "artifacts/web")),
    out: path.resolve(cwd, values.out ?? path.join(ROOT, "artifacts/bench/frame-stats.json")),
    tracks: values.all ? "all" : (values.tracks ?? DEFAULT_TRACKS.join(",")).split(",").map(t => t.trim()).filter(Boolean),
    // Exactly one of the two is set: race seconds by default, frames when --warmup-frames is given.
    warmupSeconds: values["warmup-frames"] === undefined
      ? positiveNumber(values["warmup-seconds"] ?? DEFAULT_WARMUP_SECONDS, "--warmup-seconds") : null,
    warmupFrames: values["warmup-frames"] === undefined
      ? null : positiveInt(values["warmup-frames"], "--warmup-frames"),
    sampleFrames,
    width: positiveInt(values.width ?? 1280, "--width"),
    height: positiveInt(values.height ?? 720, "--height"),
    timeoutMs: positiveInt(values.timeout ?? 600, "--timeout") * 1000,
  };
}

/** Installed tracks the way DemoAssets finds them: a 3dobjs.xbx model and a DATA/ASCII/TRACKS/<id>.DAT record. */
export function installedTracks(files) {
  const lower = new Set(files.map(file => file.toLowerCase()));
  const ids = new Map();
  for (const file of files) {
    const match = /^3ddata\/tracks\/([^/]+)\/3dobjs\.xbx$/i.exec(file);
    if (match && lower.has(`data/ascii/tracks/${match[1].toLowerCase()}.dat`)) ids.set(match[1].toLowerCase(), match[1]);
  }
  return [...ids.values()].sort();
}

/** Serve `root` read-only on 127.0.0.1 (symlinked runtime/game included). */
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

function revision() {
  try {
    const head = execFileSync("git", ["-C", ROOT, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
    const dirty = execFileSync("git", ["-C", ROOT, "status", "--porcelain", "--", "engine/src"], { encoding: "utf8" }).trim();
    return dirty ? `${head}-dirty` : head;
  } catch {
    return null;
  }
}

function isGlMessage(text) {
  return /\bWebGL\b|GL_[A-Z_]+|GL ERROR|CONTEXT_LOST/i.test(text);
}

const BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/**
 * Decode a source map's `mappings` into, per generated line, segments sorted by generated column:
 * [generatedColumn, sourceIndex, originalLine, originalColumn] (all 0-based).
 */
export function decodeSourceMapMappings(mappings) {
  const values = new Map([...BASE64].map((char, index) => [char, index]));
  const lines = [];
  let sourceIndex = 0, originalLine = 0, originalColumn = 0;
  for (const text of mappings.split(";")) {
    const segments = [];
    let generatedColumn = 0;
    for (const segment of text.split(",")) {
      if (!segment) continue;
      const fields = [];
      let value = 0, shift = 0;
      for (const char of segment) {
        const digit = values.get(char);
        if (digit === undefined) throw new Error(`Invalid source map mapping character ${JSON.stringify(char)}`);
        value += (digit & 31) << shift;
        if (digit & 32) {
          shift += 5;
        } else {
          fields.push(value & 1 ? -(value >>> 1) : value >>> 1);
          value = shift = 0;
        }
      }
      generatedColumn += fields[0];
      if (fields.length < 4) continue;
      sourceIndex += fields[1];
      originalLine += fields[2];
      originalColumn += fields[3];
      segments.push([generatedColumn, sourceIndex, originalLine, originalColumn]);
    }
    lines.push(segments);
  }
  return lines;
}

/** Map a 0-based generated line/column to `{ source, line, column }` (1-based line and column), or null. */
export function originalPosition(map, decoded, line, column) {
  const segments = decoded[line];
  if (!segments?.length || line < 0 || column < 0) return null;
  let low = 0, high = segments.length - 1, found = -1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    if (segments[middle][0] <= column) {
      found = middle;
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  if (found < 0) return null;
  const [, sourceIndex, originalLine, originalColumn] = segments[found];
  return { source: map.sources[sourceIndex], line: originalLine + 1, column: originalColumn + 1 };
}

/**
 * The engine bundle's source map, with `sources` made repository-relative (`engine/src/...`). The built site does
 * not publish the map, so it is read from engine/dist when that bundle is the one the site serves. Returns null when
 * no matching map exists; allocation sites then keep their bundle positions only.
 */
async function loadBundleSourceMap(site) {
  const served = await readFile(path.join(site, "native/fr3-engine.js"));
  for (const bundle of [path.join(site, "native/fr3-engine.js"), path.join(ROOT, "engine/dist/fr3-engine.js")]) {
    try {
      if (!served.equals(await readFile(bundle))) continue;
      const map = JSON.parse(await readFile(`${bundle}.map`, "utf8"));
      const sources = map.sources.map(source => path.relative(ROOT, path.resolve(path.dirname(bundle), source)).split(path.sep).join("/"));
      return { map: { ...map, sources }, decoded: decodeSourceMapMappings(map.mappings) };
    } catch (error) {
      if (error?.code !== "ENOENT") throw error;
    }
  }
  return null;
}

function scriptPath(url) {
  if (!url) return "";
  try {
    return new URL(url).pathname.replace(/^\//, "");
  } catch {
    return url;
  }
}

/**
 * Summarise a CDP `HeapProfiler.stopSampling` profile: total sampled bytes (V8 scales each sample to an unbiased
 * estimate, so the sum estimates every byte allocated) and the top sites by bytes. A site is the allocating function
 * and its source position. Allocations made inside a built-in (Array.prototype.map, push, spread, Math.hypot with
 * spread arguments) are charged to the nearest calling script function, with the built-in named in `via`.
 */
export function summarizeHeapProfile(profile, { frames, top = TOP_ALLOCATION_SITES, sourceMap = null } = {}) {
  const sites = new Map();
  let total = 0;
  const visit = (node, caller) => {
    const frame = node.callFrame;
    const own = frame.url ? { functionName: frame.functionName || "(anonymous)", url: frame.url, lineNumber: frame.lineNumber, columnNumber: frame.columnNumber } : null;
    const site = own ?? caller;
    if (node.selfSize > 0) {
      total += node.selfSize;
      const via = own ? null : frame.functionName || "(builtin)";
      const key = site ? `${site.url}|${site.lineNumber}|${site.columnNumber}|${site.functionName}|${via ?? ""}`
        : `|||${via ?? ""}`;
      let entry = sites.get(key);
      if (!entry) sites.set(key, entry = { site, via, bytes: 0 });
      entry.bytes += node.selfSize;
    }
    for (const child of node.children ?? []) visit(child, site);
  };
  visit(profile.head, null);
  const perFrame = bytes => (frames > 0 ? bytes / frames : null);
  const topSites = [...sites.values()].sort((a, b) => b.bytes - a.bytes).slice(0, top).map(({ site, via, bytes }) => {
    const original = site && sourceMap ? originalPosition(sourceMap.map, sourceMap.decoded, site.lineNumber, site.columnNumber) : null;
    return {
      functionName: site?.functionName ?? via ?? "(unknown)",
      ...(via && site ? { via } : {}),
      script: scriptPath(site?.url),
      line: site && site.lineNumber >= 0 ? site.lineNumber + 1 : null,
      column: site && site.columnNumber >= 0 ? site.columnNumber + 1 : null,
      source: original ? `${original.source}:${original.line}` : null,
      bytes: Math.round(bytes),
      bytesPerFrame: perFrame(bytes) === null ? null : Math.round(perFrame(bytes)),
      share: total > 0 ? Number((bytes / total).toFixed(4)) : 0,
    };
  });
  return {
    allocatedBytes: Math.round(total),
    allocatedBytesPerFrame: perFrame(total) === null ? null : Math.round(perFrame(total)),
    frames,
    samplingIntervalBytes: ALLOCATION_SAMPLING_INTERVAL,
    samples: profile.samples?.length ?? null,
    topSites,
  };
}

/** Count MinorGC/MajorGC trace events on the renderer main thread and total their wall time. */
export function summarizeGcEvents(events, { frames } = {}) {
  const mainThreads = new Set(events.filter(event => event.ph === "M" && event.name === "thread_name"
    && event.args?.name === "CrRendererMain").map(event => `${event.pid}:${event.tid}`));
  const result = { count: 0, minor: 0, major: 0, totalMs: 0 };
  const open = new Map();
  const record = (kind, microseconds) => {
    result.count++;
    result[kind]++;
    result.totalMs += microseconds / 1000;
  };
  for (const event of [...events].sort((a, b) => a.ts - b.ts)) {
    const kind = GC_EVENTS[event.name];
    if (!kind || !mainThreads.has(`${event.pid}:${event.tid}`)) continue;
    const thread = `${event.pid}:${event.tid}:${event.name}`;
    if (event.ph === "X") record(kind, event.dur ?? 0);
    else if (event.ph === "B") open.set(thread, event.ts);
    else if (event.ph === "E" && open.has(thread)) {
      record(kind, event.ts - open.get(thread));
      open.delete(thread);
    }
  }
  if (!mainThreads.size) throw new Error("The trace has no CrRendererMain thread, so GC events cannot be attributed");
  return {
    ...result,
    totalMs: Number(result.totalMs.toFixed(3)),
    msPerFrame: frames > 0 ? Number((result.totalMs / frames).toFixed(4)) : null,
  };
}

/** The browser cannot measure allocation or GC: the whole run fails rather than report numbers without them. */
class MemoryProfileError extends Error {}

/**
 * Start recording heap allocations (sampling, including objects the minor and major GCs already collected) and GC
 * trace events for one page. `stop()` ends both; its `summarize(frames)` returns `{ allocation, gc }`.
 */
async function startMemoryProfile(page, sourceMap) {
  const session = await page.context().newCDPSession(page);
  const events = [];
  try {
    await session.send("HeapProfiler.enable");
    await session.send("HeapProfiler.startSampling", {
      samplingInterval: ALLOCATION_SAMPLING_INTERVAL,
      includeObjectsCollectedByMinorGC: true,
      includeObjectsCollectedByMajorGC: true,
    });
    session.on("Tracing.dataCollected", ({ value }) => {
      for (const event of value) if (event.ph === "M" || GC_EVENTS[event.name]) events.push(event);
    });
    await session.send("Tracing.start", {
      transferMode: "ReportEvents",
      traceConfig: { recordMode: "recordContinuously", includedCategories: ["devtools.timeline", "v8", "__metadata"] },
    });
  } catch (error) {
    await session.detach().catch(() => {});
    throw new MemoryProfileError(`Chromium's DevTools Protocol could not start heap sampling or GC tracing: ${error.message}`);
  }
  return {
    async stop() {
      try {
        const { profile } = await session.send("HeapProfiler.stopSampling");
        if (!profile?.head) throw new Error("HeapProfiler.stopSampling returned no profile");
        const complete = new Promise(resolve => session.once("Tracing.tracingComplete", resolve));
        await session.send("Tracing.end");
        await complete;
        return {
          summarize: frames => ({
            allocation: summarizeHeapProfile(profile, { frames, sourceMap }),
            gc: summarizeGcEvents(events, { frames }),
          }),
        };
      } catch (error) {
        throw new MemoryProfileError(`Chromium's DevTools Protocol could not finish the allocation and GC profile: ${error.message}`);
      } finally {
        await session.detach().catch(() => {});
      }
    },
  };
}

/**
 * Wrap `target.requestAnimationFrame` / `cancelAnimationFrame` so the benchmark can hold the race loop cleanly
 * between frames while starting and stopping CDP heap sampling and GC tracing. Self-contained so `page.addInitScript`
 * can run it inside the browser page as well as unit tests calling it directly.
 */
export function installFrameGate(target) {
  const nativeRequest = target.requestAnimationFrame.bind(target);
  const nativeCancel = target.cancelAnimationFrame.bind(target);
  let nextId = 1;
  let holding = false;
  let targetFrames = 0;
  let ran = 0;
  let onDone = null;
  let lastDelivered = null;
  let holdOffset = 0;
  let resuming = false;
  const active = new Map();
  const parked = new Map();

  const schedule = (id, callback) => {
    const nativeId = nativeRequest(timestamp => {
      active.delete(id);
      if (holding) {
        parked.set(id, callback);
        return;
      }
      if (resuming) {
        // Shift resumed timestamps back by the hold pause (keeping one nominal 1/60 s step) so the first sampled
        // physics tick does not see the CDP setup wall-time gap.
        holdOffset += Math.max(0, timestamp - holdOffset - lastDelivered - 1000 / 60);
        resuming = false;
      }
      const adjusted = timestamp - holdOffset;
      lastDelivered = adjusted;
      callback(adjusted);
      if (onDone && ++ran >= targetFrames) {
        gate.hold();
        const finish = onDone;
        onDone = null;
        finish();
      }
    });
    active.set(id, { nativeId, callback });
  };

  target.requestAnimationFrame = callback => {
    const id = nextId++;
    if (holding) parked.set(id, callback);
    else schedule(id, callback);
    return id;
  };

  target.cancelAnimationFrame = id => {
    parked.delete(id);
    const entry = active.get(id);
    if (entry) {
      active.delete(id);
      nativeCancel(entry.nativeId);
    }
  };

  const gate = {
    hold() {
      holding = true;
      for (const [id, entry] of active) {
        nativeCancel(entry.nativeId);
        parked.set(id, entry.callback);
      }
      active.clear();
    },
    runFrames(frames) {
      if (!Number.isInteger(frames) || frames < 1) throw new RangeError("frames must be a positive integer");
      if (onDone) throw new Error("Frame gate already running a sample");
      return new Promise(resolve => {
        targetFrames = frames;
        ran = 0;
        onDone = resolve;
        resuming = lastDelivered !== null;
        holding = false;
        const queued = [...parked];
        parked.clear();
        for (const [id, callback] of queued) schedule(id, callback);
      });
    },
  };
  return gate;
}

/**
 * Run animation frames in the page until `frames` have run or, with `seconds`, until the race has advanced that much
 * race time, counted as the engine counts it: each frame's wall time, at most `maxFrameSeconds`. A SwiftShader frame
 * advances the race 50 ms and a 60 fps GPU frame about 17 ms, so a fixed frame count warms the race code up less on
 * the faster renderer. Resolves with the frames run and the race time they covered.
 */
export const RUN_FRAMES = ({ frames, seconds, maxFrameSeconds }) => new Promise(resolve => {
  let ran = 0;
  let raced = 0;
  let last = null;
  const step = timestamp => {
    if (last !== null) raced += Math.min((timestamp - last) / 1000, maxFrameSeconds);
    last = timestamp;
    ran++;
    if (seconds == null ? ran >= frames : raced >= seconds) resolve({ frames: ran, raceSeconds: raced });
    else requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
});

async function measureTrack(browser, base, trackId, options, sourceMap) {
  const errors = [];
  const context = await browser.newContext({ viewport: { width: options.width, height: options.height } });
  const page = await context.newPage();
  await page.addInitScript(`window.__fr3BenchGate = (${installFrameGate})(window);`);
  page.on("console", message => {
    const text = message.text();
    if (message.type() === "error") errors.push(`console: ${text}`);
    else if (isGlMessage(text)) errors.push(`webgl: ${text}`);
  });
  page.on("pageerror", error => errors.push(`page: ${error.message}`));
  page.on("requestfailed", request => errors.push(`network: ${request.url()} ${request.failure()?.errorText ?? "failed"}`));
  page.on("response", response => {
    if (response.status() >= 400) errors.push(`network: HTTP ${response.status()} ${response.url()}`);
  });
  const deadline = Date.now() + options.timeoutMs;
  const remaining = () => Math.max(1, deadline - Date.now());
  /** `promise`, or an error naming `what` once the track's deadline passes. */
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
  const started = Date.now();
  try {
    await page.goto(`${base}/native.html?sound=false`, { timeout: remaining() });
    await page.waitForFunction(() => window.__fr3 !== undefined, undefined, { timeout: remaining(), polling: 100 });
    await page.evaluate(id => window.__fr3.launchQuickRace(id), trackId);
    await page.waitForFunction(id => {
      const snapshot = window.__fr3.getSnapshot();
      if (/^(load failed|engine error|webgl2 context lost)/i.test(snapshot.status)) throw new Error(snapshot.status);
      // IN_GAME starts with the intro and countdown; measure the race itself.
      return snapshot.state === "IN_GAME" && snapshot.phase === "RACING"
        && snapshot.trackId?.toLowerCase() === id.toLowerCase();
    }, trackId, { timeout: remaining(), polling: 100 });
    const loadMs = Date.now() - started;
    const warmup = await beforeDeadline(page.evaluate(RUN_FRAMES, {
      frames: options.warmupFrames, seconds: options.warmupSeconds, maxFrameSeconds: MAX_FRAME_SECONDS,
    }), "warm-up");
    // Hold the animation loop at both boundaries so frame stats, heap sampling and the GC trace cover the exact same
    // frames even while CDP starts and flushes.
    await page.evaluate(() => window.__fr3BenchGate.hold());
    const before = await page.evaluate(() => window.__fr3.getSnapshot());
    await page.evaluate(() => window.__fr3.resetFrameStats());
    const memory = await startMemoryProfile(page, sourceMap);
    const sampleStart = Date.now();
    await beforeDeadline(
      page.evaluate(frames => window.__fr3BenchGate.runFrames(frames), options.sampleFrames), "sampling");
    const wallMs = Date.now() - sampleStart;
    const profile = await memory.stop();
    const stats = await page.evaluate(() => window.__fr3.getFrameStats());
    const { allocation, gc } = profile.summarize(stats.totalFrames);
    const after = await page.evaluate(() => window.__fr3.getSnapshot());
    const canvas = await page.evaluate(() => {
      const element = document.getElementById("fr3-canvas");
      return { width: element.width, height: element.height };
    });
    if (after.state !== "IN_GAME" || after.trackId?.toLowerCase() !== trackId.toLowerCase()) {
      errors.push(`race: left the race on ${trackId} while sampling (state ${after.state})`);
    }
    if (!(stats.counters.drawCalls.p50 > 0) || !(stats.counters.triangles.p50 > 0)) {
      errors.push(`race: no draw calls or triangles recorded on ${trackId}`);
    }
    return {
      trackId: after.trackId, carId: after.carId, participants: after.participants, canvas, loadMs, wallMs,
      warmup: { frames: warmup.frames, raceSeconds: Math.round(warmup.raceSeconds * 10) / 10 },
      phase: { atSampleStart: before.phase, atSampleEnd: after.phase }, frameStats: stats, allocation, gc, errors,
    };
  } catch (error) {
    if (error instanceof MemoryProfileError) throw error;
    errors.push(`race: ${trackId} never reached the race: ${error.message.split("\n")[0]}`);
    return { trackId, errors };
  } finally {
    await context.close();
  }
}

async function rendererInfo(browser, base) {
  const page = await browser.newPage();
  try {
    await page.goto(`${base}/build.json`);
    return await page.evaluate(() => {
      const gl = document.createElement("canvas").getContext("webgl2");
      if (!gl) return { renderer: null, vendor: null };
      const info = gl.getExtension("WEBGL_debug_renderer_info");
      return {
        renderer: gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER),
        vendor: gl.getParameter(info ? info.UNMASKED_VENDOR_WEBGL : gl.VENDOR),
        version: gl.getParameter(gl.VERSION),
      };
    });
  } finally {
    await page.close();
  }
}

async function main() {
  const options = parseOptions(process.argv.slice(2));
  if (options.help) {
    process.stdout.write(USAGE);
    return 0;
  }
  let manifest;
  try {
    manifest = JSON.parse(await readFile(path.join(options.site, "runtime/game-manifest.json"), "utf8"));
    await stat(path.join(options.site, "native/fr3-engine.js"));
  } catch {
    throw new Error(`No built site at ${options.site}. Build it first:\n  npm --prefix engine run build\n`
      + "  python3 scripts/build_web.py --game game --output artifacts/web --symlink-game");
  }
  const available = installedTracks(manifest.files);
  const tracks = options.tracks === "all" ? available : options.tracks;
  const unknown = tracks.filter(id => !available.some(track => track.toLowerCase() === id.toLowerCase()));
  if (unknown.length) throw new Error(`Not installed in ${options.site}: ${unknown.join(", ")}`);

  let chromium;
  try {
    ({ chromium } = await import("playwright"));
  } catch {
    throw new Error("Playwright is missing: run `npm --prefix engine ci`, then `npx --prefix engine playwright install chromium`");
  }
  const { server, base } = await serve(options.site);
  let browser;
  try {
    // SwiftShader keeps WebGL2 available in headless Chromium without a GPU; on a machine with one, the renderer
    // string in the report says which was used. ANGLE's Vulkan backend runs on the same SwiftShader device as
    // `--use-angle=swiftshader`, but Chromium then composites the page on the GPU instead of reading every WebGL frame
    // back for software compositing. That readback logged "GPU stall due to ReadPixels" four times per browser, which
    // failed the first track measured (any WebGL page does it; the engine makes no readPixels call).
    browser = await chromium.launch({ headless: true, args: ["--enable-unsafe-swiftshader", "--use-angle=vulkan"] });
    const gl = await rendererInfo(browser, base);
    const sourceMap = await loadBundleSourceMap(options.site);
    if (!sourceMap) process.stderr.write("[bench] no source map matches the site's engine bundle; allocation sites keep bundle positions\n");
    const results = [];
    for (const [index, trackId] of tracks.entries()) {
      process.stderr.write(`[bench] ${index + 1}/${tracks.length} ${trackId} ... `);
      const result = await measureTrack(browser, base, trackId, options, sourceMap);
      results.push(result);
      const draws = result.frameStats?.counters.drawCalls.p50;
      const tris = result.frameStats?.counters.triangles.p50;
      const frame = result.frameStats?.timings.frameMs.p50;
      const allocated = result.allocation?.allocatedBytesPerFrame;
      process.stderr.write(result.errors.length ? `FAILED\n  ${result.errors.join("\n  ")}\n`
        : `${draws} draws, ${tris} triangles, ${frame?.toFixed(1)} ms/frame (p50), `
          + `${(allocated / 1024).toFixed(0)} KiB allocated/frame, `
          + `${result.gc.count} GCs (${result.gc.totalMs.toFixed(1)} ms), `
          + `after ${result.warmup.frames} warm-up frames (${result.warmup.raceSeconds} s of race)\n`);
    }
    const report = {
      generatedUtc: new Date().toISOString(),
      engineRevision: revision(),
      browser: { name: "chromium", version: browser.version() },
      gl,
      softwareGl: /swiftshader|llvmpipe|software|softpipe/i.test(gl.renderer ?? ""),
      viewport: { width: options.width, height: options.height },
      warmupSeconds: options.warmupSeconds,
      warmupFrames: options.warmupFrames,
      sampleFrames: options.sampleFrames,
      tracks: results,
    };
    await mkdir(path.dirname(options.out), { recursive: true });
    await writeFile(options.out, JSON.stringify(report, null, 2) + "\n");
    process.stderr.write(`[bench] wrote ${path.relative(process.cwd(), options.out) || options.out} (renderer: ${gl.renderer})\n`);
    const failed = results.filter(result => result.errors.length);
    if (!gl.renderer) {
      process.stderr.write("[bench] WebGL2 was unavailable in the browser\n");
      return 1;
    }
    if (failed.length) {
      process.stderr.write(`[bench] ${failed.length} of ${results.length} track(s) failed: ${failed.map(r => r.trackId).join(", ")}\n`);
      return 1;
    }
    return 0;
  } finally {
    await browser?.close();
    // Drop keep-alive sockets too, or they hold the process open until they time out.
    server.closeAllConnections();
    server.close();
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().then(code => { process.exitCode = code; }, error => {
    process.stderr.write(`[bench] ${error.message}\n`);
    process.exitCode = 1;
  });
}
