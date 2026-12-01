#!/usr/bin/env node
// Headless frame-stats benchmark for the native WebGL2 build.
//
// Serves a built site (scripts/build_web.py output) from 127.0.0.1, opens native.html in headless Chromium through
// Playwright, and for each track launches a Quick Race, lets it run past the start, resets the engine's frame stats,
// samples a fixed window of frames and records `window.__fr3.getFrameStats()`. Writes one JSON report.
//
//   npm --prefix engine run bench                         # default track set
//   npm --prefix engine run bench -- --tracks ENGAF,TMONZA
//   npm --prefix engine run bench -- --all                # every installed track
//
// See docs/performance.md for how to read the output. Timings under software GL (SwiftShader, llvmpipe) are not
// real-GPU numbers; draw-call, triangle and upload counts are the stable baseline.

import { execFileSync } from "node:child_process";
import { createReadStream } from "node:fs";
import { mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
export const DEFAULT_TRACKS = ["ENGAF", "DTOWN1F", "TMONZA", "ICEAF"];

const USAGE = `Usage: npm --prefix engine run bench -- [options]

  --site <dir>          Built static site (default: artifacts/web)
  --out <file>          Report path (default: artifacts/bench/frame-stats.json)
  --tracks <A,B,...>    Track ids to measure (default: ${DEFAULT_TRACKS.join(",")})
  --all                 Measure every installed track in the site's game manifest
  --warmup-frames <n>   Frames to run after the race starts before sampling (default: 120)
  --sample-frames <n>   Frames to sample per track, at most 600 (default: 300)
  --width <px>          Browser viewport width (default: 1280)
  --height <px>         Browser viewport height (default: 720)
  --timeout <s>         Per-track time limit in seconds (default: 300)
  -h, --help            Show this help
`;

const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8", ".json": "application/json", ".map": "application/json", ".svg": "image/svg+xml",
  ".png": "image/png", ".ico": "image/x-icon", ".txt": "text/plain; charset=utf-8", ".zip": "application/zip",
};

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
      "warmup-frames": { type: "string" }, "sample-frames": { type: "string" }, width: { type: "string" },
      height: { type: "string" }, timeout: { type: "string" }, help: { type: "boolean", short: "h" },
    },
    strict: true,
  });
  if (values.all && values.tracks) throw new Error("Pass either --tracks or --all, not both");
  const sampleFrames = positiveInt(values["sample-frames"] ?? 300, "--sample-frames");
  // The engine keeps the most recent 600 frames; a longer window would silently drop the oldest.
  if (sampleFrames > 600) throw new Error("--sample-frames must be at most 600 (the engine's frame window)");
  return {
    help: Boolean(values.help),
    site: path.resolve(values.site ?? path.join(ROOT, "artifacts/web")),
    out: path.resolve(values.out ?? path.join(ROOT, "artifacts/bench/frame-stats.json")),
    tracks: values.all ? "all" : (values.tracks ?? DEFAULT_TRACKS.join(",")).split(",").map(t => t.trim()).filter(Boolean),
    warmupFrames: positiveInt(values["warmup-frames"] ?? 120, "--warmup-frames"),
    sampleFrames,
    width: positiveInt(values.width ?? 1280, "--width"),
    height: positiveInt(values.height ?? 720, "--height"),
    timeoutMs: positiveInt(values.timeout ?? 300, "--timeout") * 1000,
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

/** Resolve after `frames` animation frames in the page. */
const FRAMES = frames => new Promise(resolve => {
  let seen = 0;
  const step = () => { if (++seen >= frames) resolve(); else requestAnimationFrame(step); };
  requestAnimationFrame(step);
});

async function measureTrack(browser, base, trackId, options) {
  const errors = [];
  const context = await browser.newContext({ viewport: { width: options.width, height: options.height } });
  const page = await context.newPage();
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
    await page.evaluate(FRAMES, options.warmupFrames);
    const before = await page.evaluate(() => window.__fr3.getSnapshot());
    await page.evaluate(() => window.__fr3.resetFrameStats());
    const sampleStart = Date.now();
    let timer;
    try {
      await Promise.race([
        page.evaluate(FRAMES, options.sampleFrames),
        new Promise((_, reject) => { timer = setTimeout(() => reject(new Error("sampling timed out")), remaining()); }),
      ]);
    } finally {
      clearTimeout(timer);
    }
    const wallMs = Date.now() - sampleStart;
    const stats = await page.evaluate(() => window.__fr3.getFrameStats());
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
      phase: { atSampleStart: before.phase, atSampleEnd: after.phase }, frameStats: stats, errors,
    };
  } catch (error) {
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
    // string in the report says which was used.
    browser = await chromium.launch({ headless: true, args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
    const gl = await rendererInfo(browser, base);
    const results = [];
    for (const [index, trackId] of tracks.entries()) {
      process.stderr.write(`[bench] ${index + 1}/${tracks.length} ${trackId} ... `);
      const result = await measureTrack(browser, base, trackId, options);
      results.push(result);
      const draws = result.frameStats?.counters.drawCalls.p50;
      const tris = result.frameStats?.counters.triangles.p50;
      const frame = result.frameStats?.timings.frameMs.p50;
      process.stderr.write(result.errors.length ? `FAILED\n  ${result.errors.join("\n  ")}\n`
        : `${draws} draws, ${tris} triangles, ${frame?.toFixed(1)} ms/frame (p50)\n`);
    }
    const report = {
      generatedUtc: new Date().toISOString(),
      engineRevision: revision(),
      browser: { name: "chromium", version: browser.version() },
      gl,
      softwareGl: /swiftshader|llvmpipe|software|softpipe/i.test(gl.renderer ?? ""),
      viewport: { width: options.width, height: options.height },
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
