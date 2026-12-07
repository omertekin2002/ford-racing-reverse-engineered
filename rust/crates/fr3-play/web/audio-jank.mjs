// Whether the browser build's sound survives a busy page: races ENGAF on the autopilot in headless Chromium, then
// measures what reaches WebAudio's speakers (audio-tap.mjs, on the audio thread) for a calm stretch and for a stretch
// where the main thread is blocked for BLOCK_MS out of every PERIOD_MS (a stand-in for slow frames: a GC pause, a
// shader compile, a busy tab). A dropout is a run of at least 64 exactly-silent frames once sound has started.
//
//   node crates/fr3-play/web/audio-jank.mjs URL [OUT_JSON] [--expect-smooth]   (with playwright resolvable)
import { createRequire } from "node:module";
import { writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const { installAudioTap } = await import(new URL("./audio-tap.mjs", import.meta.url));
const args = process.argv.slice(2);
const expectSmooth = args.includes("--expect-smooth");
const [url, outJson] = args.filter(a => !a.startsWith("--"));
const SECONDS = 8, BLOCK_MS = 120, PERIOD_MS = 400;

const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--autoplay-policy=user-gesture-required"] });
const page = await browser.newPage({ viewport: { width: 960, height: 540 } });
const errors = [];
page.on("pageerror", e => errors.push(e.message));
page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
await installAudioTap(page);
await page.goto(`${url}${url.includes("?") ? "&" : "?"}track=ENGAF&autopilot`);
await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 2 || s.error); }, undefined, { timeout: 120000 });
await page.locator("canvas").click();
await page.keyboard.press("ShiftLeft"); // a key press starts the AudioContext
await page.waitForFunction(() => window.fr3Stats?.().phase === "Racing", undefined, { timeout: 120000 });
await page.waitForTimeout(2000);

async function stretch(jank) {
  await page.evaluate(() => window.__tapReset());
  const frames0 = (await page.evaluate(() => window.fr3Stats())).frames;
  if (jank) {
    await page.evaluate(([block, period]) => {
      window.__jank = setInterval(() => { const t = performance.now(); while (performance.now() - t < block) {} }, period);
    }, [BLOCK_MS, PERIOD_MS]);
  }
  await page.waitForTimeout(SECONDS * 1000);
  if (jank) await page.evaluate(() => clearInterval(window.__jank));
  const tap = await page.evaluate(() => window.__tapStats());
  const stats = await page.evaluate(() => window.fr3Stats());
  return {
    jank: jank ? `${BLOCK_MS} ms blocked every ${PERIOD_MS} ms` : "none",
    gameFps: (stats.frames - frames0) / SECONDS,
    seconds: tap.frames / tap.sampleRate,
    soundShare: tap.sound / Math.max(1, tap.frames),
    rmsDb: tap.rmsDb,
    dropouts: tap.dropouts,
    longestGapMs: 1000 * tap.longestZeroRun / tap.sampleRate,
    contexts: tap.contexts,
  };
}

const calm = await stretch(false);
const busy = await stretch(true);
const worklet = await page.evaluate(() => window.__fr3Audio?.stats() ?? null);
const result = { url, calm, busy, worklet, errors };
console.log(JSON.stringify(result, null, 1));
if (outJson) writeFileSync(outJson, JSON.stringify(result, null, 1));
await browser.close();
const smooth = !errors.length && calm.dropouts === 0 && busy.dropouts === 0 && busy.rmsDb > -40 && busy.soundShare > 0.95;
if (expectSmooth && !smooth) { console.error("audio jank test failed"); process.exit(1); }
