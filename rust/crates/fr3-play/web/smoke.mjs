// Loads the browser build in headless Chromium and checks that a race renders: the page reports frames, an adapter,
// no error, and the car moves on the autopilot. Writes a screenshot and the page's statistics.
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
const t0 = Date.now();
await page.goto(`${url}${url.includes("?") ? "&" : "?"}autopilot`);
const first = await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 0 || s.error) ? s : null; },
  undefined, { timeout: 120000, polling: 20 }).then(h => h.jsonValue());
const firstFrameMs = Date.now() - t0;
if (first.error) throw new Error(`page reported: ${first.error}`);
await page.waitForTimeout(12000);
const stats = await page.evaluate(() => window.fr3Stats());
await page.screenshot({ path: `${out}/race.png` });
writeFileSync(`${out}/stats.json`, JSON.stringify({ firstFrameMs, first, stats, errors }, null, 1));
console.log(JSON.stringify({ firstFrameMs, adapter: stats.adapter, frames: stats.frames, phase: stats.phase, mph: stats.mph, errors }));
await browser.close();
if (errors.length || !(stats.frames > 30) || !(stats.mph > 20) || stats.phase !== "Racing") {
  console.error("smoke test failed");
  process.exit(1);
}
