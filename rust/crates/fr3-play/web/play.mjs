// Plays the browser build in headless Chromium through its menu: picks each race mode with the keyboard, starts the
// race with the autopilot on, and checks that it renders, that the race runs in that mode, and that sound reaches
// WebAudio (it measures the level of the buffers the page hands to WebAudio). Writes a screenshot per screen and
// the statistics.
//
//   node crates/fr3-play/web/play.mjs URL OUT_DIR [MODES]   (with playwright resolvable; MODES e.g. 0,2,4)
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const [url, out = "play", modeList = "0,1,2,3,4"] = process.argv.slice(2);
const modes = modeList.split(",").map(Number);
mkdirSync(out, { recursive: true });
const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--autoplay-policy=user-gesture-required"] });
const results = [];
let failed = false;
for (const mode of modes) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
  // Sum the squares of every sample the page copies into a WebAudio buffer.
  await page.addInitScript(() => {
    window.__audio = { samples: 0, sumSquares: 0, peak: 0, contexts: [] };
    const copy = AudioBuffer.prototype.copyToChannel;
    AudioBuffer.prototype.copyToChannel = function (source, channel, start) {
      if (channel === 0) {
        let s = 0, p = 0;
        for (let i = 0; i < source.length; i++) { const v = source[i]; s += v * v; if (Math.abs(v) > p) p = Math.abs(v); }
        window.__audio.samples += source.length; window.__audio.sumSquares += s;
        window.__audio.peak = Math.max(window.__audio.peak, p);
      }
      return copy.call(this, source, channel, start);
    };
    const Ctx = window.AudioContext;
    window.AudioContext = function (...args) { const c = new Ctx(...args); window.__audio.contexts.push(c); return c; };
    window.AudioContext.prototype = Ctx.prototype;
  });
  await page.goto(`${url}${url.includes("?") ? "&" : "?"}autopilot&menu`);
  const stats = () => page.evaluate(() => window.fr3Stats?.() ?? {});
  await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 2 || s.error); }, undefined, { timeout: 120000 });
  await page.locator("canvas").click();
  await page.screenshot({ path: `${out}/mode${mode}-1-menu.png` });
  // Focus starts on START RACE: up to MODE, right `mode` times, then down to START RACE and Enter.
  for (let i = 0; i < 6; i++) await page.keyboard.press("ArrowUp");
  for (let i = 0; i < mode; i++) await page.keyboard.press("ArrowRight");
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${out}/mode${mode}-2-picked.png` });
  await page.keyboard.press("Enter");
  const t0 = Date.now();
  await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.screen === "race" || s.message || s.error); }, undefined, { timeout: 120000 });
  const loadMs = Date.now() - t0;
  await page.waitForTimeout(15000);
  const s = await stats();
  const audio = await page.evaluate(() => ({
    samples: window.__audio.samples,
    rmsDb: 10 * Math.log10(window.__audio.sumSquares / Math.max(1, window.__audio.samples) + 1e-12),
    peak: window.__audio.peak,
    state: window.__audio.contexts.map(c => c.state),
  }));
  await page.screenshot({ path: `${out}/mode${mode}-3-race.png` });
  const ok = !errors.length && s.screen === "race" && s.phase === "Racing" && s.mph > 20 && audio.samples > 48000 && audio.rmsDb > -40;
  failed ||= !ok;
  results.push({ mode, ok, loadMs, stats: s, audio, errors });
  console.log(JSON.stringify({ mode: s.mode, ok, loadMs, phase: s.phase, mph: s.mph, place: s.place, stillRacing: s.stillRacing, overtakes: s.overtakes, audio, errors }));
  await page.close();
}
writeFileSync(`${out}/play.json`, JSON.stringify(results, null, 1));
await browser.close();
if (failed) { console.error("play test failed"); process.exit(1); }
