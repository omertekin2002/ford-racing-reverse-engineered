// Loads the browser build (web/build.sh's OUT) straight into a RACING_BOOST race on ENGAF in headless Chromium, over a
// link throttled to MBPS megabytes a second with the cache off, and measures: the bytes downloaded before the first
// race frame, when that frame comes, the main thread's long tasks before it (the longest is the race's own load),
// what was fetched after, and the decoder worker's jobs. Serves OUT itself, on a free port, for the run.
//
//   node crates/fr3-play/web/load-profile.mjs OUT result.json [RUNS=3] [MBPS=5]   (with playwright resolvable)
import { writeFileSync, readFileSync, existsSync } from "node:fs";
import { createServer } from "node:http";
import { join, extname } from "node:path";
const { chromium } = (await import("node:module")).createRequire(import.meta.url)("playwright");
const [dir, out, runs = "3", mbps = "5"] = process.argv.slice(2);
const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm" };
const server = createServer((req, res) => {
  const path = join(dir, decodeURIComponent(new URL(req.url, "http://x").pathname));
  if (!existsSync(path)) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" });
  res.end(readFileSync(path));
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const url = `http://127.0.0.1:${server.address().port}/index.html`;
const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--autoplay-policy=no-user-gesture-required"] });
const results = [];
for (let run = 0; run < Number(runs); run++) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  const page = await context.newPage();
  const cdp = await context.newCDPSession(page);
  await cdp.send("Network.enable");
  await cdp.send("Network.setCacheDisabled", { cacheDisabled: true });
  if (Number(mbps) > 0)
    await cdp.send("Network.emulateNetworkConditions", { offline: false, latency: 20, downloadThroughput: Number(mbps) * 1e6, uploadThroughput: 1e6 });
  const requests = new Map();
  cdp.on("Network.requestWillBeSent", e => requests.set(e.requestId, { url: e.request.url.split("/").pop(), start: e.timestamp }));
  cdp.on("Network.loadingFinished", e => { const r = requests.get(e.requestId); if (r) { r.bytes = e.encodedDataLength; r.end = e.timestamp; } });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
  await page.addInitScript(() => {
    window.__long = [];
    // The page time of the first frame drawn on the race screen.
    const watch = () => {
      const s = window.fr3Stats?.();
      if (s && s.screen === "race") { window.__raceAt = performance.now(); return; }
      requestAnimationFrame(watch);
    };
    requestAnimationFrame(watch);
    new PerformanceObserver(list => { for (const e of list.getEntries()) window.__long.push([Math.round(e.startTime), Math.round(e.duration)]); })
      .observe({ type: "longtask", buffered: true });
  });
  const t0 = Date.now();
  await page.goto(`${url}${url.includes("?") ? "&" : "?"}autopilot&mode=racing_boost`);
  const race = await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.screen === "race" || s.error) ? { s, t: performance.now() } : null; },
    undefined, { timeout: 180000, polling: 5 }).then(h => h.jsonValue());
  const raceMs = Date.now() - t0;
  const cdpRaceTs = (await cdp.send("Runtime.evaluate", { expression: "0" }), Date.now());
  const done = [...requests.values()].filter(r => r.end).map(r => ({ ...r }));
  // Requests finished before the first race frame (wall clock is close enough at these timescales).
  await page.waitForTimeout(8000);
  const stats = await page.evaluate(() => window.fr3Stats());
  const long = await page.evaluate(() => window.__long);
  const timing = await page.evaluate(() => ({ raceAt: window.__raceAt, resources: performance.getEntriesByType("resource").map(r => ({
    name: r.name.split("/").pop(), start: Math.round(r.startTime), end: Math.round(r.responseEnd), bytes: r.encodedBodySize })) }));
  const all = [...requests.values()];
  const beforeRace = all.filter(r => r.end && done.some(d => d.url === r.url && d.end === r.end));
  const after = all.filter(r => !beforeRace.includes(r));
  const audio = await page.evaluate(() => window.__fr3Audio?.stats?.() ?? null).catch(() => null);
  results.push({
    run, raceMs, raceAtPageMs: Math.round(timing.raceAt),
    resourcesBeforeRace: timing.resources.filter(r => r.start < timing.raceAt).map(r => `${r.name} ${r.bytes} ${r.start}-${r.end}`),
    resourcesAfterRace: timing.resources.filter(r => r.start >= timing.raceAt).map(r => `${r.name} ${r.bytes} ${r.start}-${r.end}`),
    resourceBytesBeforeRace: timing.resources.filter(r => r.end <= timing.raceAt).reduce((n, r) => n + r.bytes, 0),
    bytesBeforeRace: beforeRace.reduce((n, r) => n + (r.bytes || 0), 0),
    fetchedBeforeRace: beforeRace.map(r => `${r.url} ${r.bytes}`),
    fetchedAfterRace: after.map(r => `${r.url} ${r.bytes ?? "pending"}`),
    longTasksBeforeRace: long.filter(([s]) => s < timing.raceAt),
    longTasksAfterRace: long.filter(([s]) => s >= timing.raceAt),
    stats: { phase: stats.phase, mph: stats.mph, frames: stats.frames, error: stats.error }, audio, errors,
  });
  console.log(JSON.stringify(results.at(-1)));
  await context.close();
}
writeFileSync(out, JSON.stringify(results, null, 1));
await browser.close();
server.close();
