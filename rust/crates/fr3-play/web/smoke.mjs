// Loads the browser build in headless Chromium and checks that a race renders: the page reports frames, an adapter,
// no error, and the car races past 20 mph on the autopilot and keeps racing. Writes a screenshot and the page's
// statistics (frame times, the audio worker's jobs, main-thread long tasks).
//
//   node crates/fr3-play/web/smoke.mjs URL OUT_DIR      (with playwright resolvable, e.g. NODE_PATH=engine/node_modules)
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const [url, out = "smoke"] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
const errors = [];
page.on("pageerror", e => errors.push(e.message));
page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
await page.addInitScript(() => {
  window.__long = [];
  new PerformanceObserver(list => { for (const e of list.getEntries()) window.__long.push([Math.round(e.startTime), Math.round(e.duration)]); })
    .observe({ type: "longtask", buffered: true });
});
const t0 = Date.now();
await page.goto(`${url}${url.includes("?") ? "&" : "?"}autopilot`);
const first = await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 0 || s.error) ? s : null; },
  undefined, { timeout: 120000, polling: 20 }).then(h => h.jsonValue());
const firstFrameMs = Date.now() - t0;
if (first.error) throw new Error(`page reported: ${first.error}`);
// Wait for the race itself rather than a fixed time, so a slow runner (SwiftShader at a few frames a second) is
// judged on whether the race runs, not on how fast it draws: the race screen, then the car racing past 20 mph on the
// autopilot, then still racing and drawing 3 s later.
const poll = (test, timeout) => page.waitForFunction(test, undefined, { timeout, polling: 50 }).then(h => h.jsonValue());
const at = () => Date.now() - t0;
const onRace = await poll(() => { const s = window.fr3Stats?.(); return s && (s.screen === "race" || s.error) ? s : null; }, 120000);
const raceScreenMs = at();
const moving = await poll(() => { const s = window.fr3Stats?.(); return s && ((s.phase === "Racing" && s.mph > 20) || s.error) ? s : null; }, 120000)
  .catch(() => null);
const movingMs = at();
await page.waitForTimeout(3000);
const stats = await page.evaluate(() => window.fr3Stats());
const audio = await page.evaluate(() => window.__fr3Audio?.stats?.() ?? null).catch(() => null);
const long = await page.evaluate(() => window.__long ?? null);
await page.screenshot({ path: `${out}/race.png` });
const summary = {
  firstFrameMs, raceScreenMs, movingMs: moving ? movingMs : null, adapter: stats.adapter,
  frames: stats.frames, framesOnRaceScreen: stats.frames - onRace.frames, phase: stats.phase, mph: stats.mph,
  frameMs: { mean: stats.meanMs, p50: stats.p50Ms, p95: stats.p95Ms, p99: stats.p99Ms }, audio, errors,
};
writeFileSync(`${out}/stats.json`, JSON.stringify({ ...summary, first, onRace, moving, stats, long }, null, 1));
console.log(JSON.stringify(summary));
await browser.close();
const raced = moving && stats.frames - moving.frames >= 10 && stats.phase === "Racing" && stats.mph > 20;
if (errors.length || stats.error || !(stats.frames > 30) || !raced) {
  console.error("smoke test failed");
  process.exit(1);
}
