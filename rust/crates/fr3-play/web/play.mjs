// Plays the browser build in headless Chromium through its menus: picks each race mode with the keyboard, starts the
// race with the autopilot on, and checks that it renders, that the race runs in that mode, and that sound reaches
// WebAudio's speakers (audio-tap.mjs measures, on the audio thread, everything the page connects to them). Writes a
// screenshot per screen and the statistics. It also checks that the decoder worker answered every resample job,
// including the impact and boost samples of the late pack.
//
//   node crates/fr3-play/web/play.mjs URL OUT_DIR [MODES]   (with playwright resolvable; MODES e.g. 0,2,4; 5 is DRAFTING)
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const { installAudioTap } = await import(new URL("./audio-tap.mjs", import.meta.url));
const [url, out = "play", modeList = "0,1,2,3,4,5"] = process.argv.slice(2);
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
  await installAudioTap(page);
  await page.goto(`${url}${url.includes("?") ? "&" : "?"}autopilot&menu`);
  const stats = () => page.evaluate(() => window.fr3Stats?.() ?? {});
  await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 2 || s.error); }, undefined, { timeout: 120000 });
  // Focus the canvas without clicking it: the front end takes a click as a pointer press (on the title, as a key).
  await page.locator("canvas").focus();
  await page.screenshot({ path: `${out}/mode${mode}-1-menu.png` });
  // The game's front end: any key on the title, SINGLE PLAYER, `mode` steps right on the mode icons, the first car
  // group and car, the first roster and track, then up to LET'S RACE!!! on the race options. A key that changes
  // the screen waits for the screen (`ui` in the stats); one within a screen waits a moment, as slow runners draw a
  // few frames a second.
  const press = async (key, screen) => {
    await page.keyboard.press(key);
    if (screen) await page.waitForFunction(ui => window.fr3Stats?.()?.ui === ui, `menu-${screen}`, { timeout: 60000, polling: 50 });
    await page.waitForTimeout(screen ? 500 : 1000);
  };
  await press("Enter", "MainMenu");
  await press("ArrowDown");
  await press("Enter", "ModeSelect");
  for (let i = 0; i < mode; i++) await press("ArrowRight");
  await page.screenshot({ path: `${out}/mode${mode}-2-picked.png` });
  await press("Enter", "CarSelect");
  await press("Enter");
  await press("Enter", "TrackSelect");
  await press("Enter");
  await press("Enter", "RaceOptions");
  // Up from the first row wraps to the last, LET'S RACE!!!, however many rows the mode shows.
  await press("ArrowUp");
  await page.screenshot({ path: `${out}/mode${mode}-2-options.png` });
  await page.keyboard.press("Enter");
  const t0 = Date.now();
  await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.screen === "race" || s.message || s.error); }, undefined, { timeout: 120000 });
  const loadMs = Date.now() - t0;
  // Race until the car is past 20 mph on the autopilot (on a slow runner SwiftShader draws a few frames a second,
  // so a fixed wait can end in the countdown), and at least 15 s, so the sound has played for a while either way.
  const raceT0 = Date.now();
  const movingMs = await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && ((s.phase === "Racing" && s.mph > 20) || s.error); },
    undefined, { timeout: 120000, polling: 100 }).then(() => Date.now() - raceT0).catch(() => null);
  await page.waitForTimeout(Math.max(3000, 15000 - (Date.now() - raceT0)));
  const s = await stats();
  const tap = await page.evaluate(() => window.__tapStats());
  const audio = { samples: tap.sound, rmsDb: tap.rmsDb, peak: tap.peak, state: tap.contexts };
  // The decoder worker answered every resample job (the car's bank, the shared loops, and the impact and boost
  // samples from the late pack), and nothing waits behind one.
  const decoder = await page.evaluate(async () => {
    const stats = await window.__fr3Audio.stats();
    const late = performance.getEntriesByType("resource").some(r => r.name.endsWith("effects.pak"));
    return { jobs: stats.jobs, answered: stats.decodeMs.length, waiting: stats.waiting, errors: stats.errors, late };
  });
  await page.screenshot({ path: `${out}/mode${mode}-3-race.png` });
  const ok = !errors.length && s.screen === "race" && s.phase === "Racing" && s.mph > 20 && audio.samples > 48000 && audio.rmsDb > -40
    && decoder.jobs >= 2 && decoder.answered === decoder.jobs && decoder.waiting === 0 && !decoder.errors
    && (!decoder.late || decoder.jobs >= 3);
  failed ||= !ok;
  results.push({ mode, ok, loadMs, movingMs, stats: s, audio, decoder, errors });
  console.log(JSON.stringify({ mode: s.mode, ok, loadMs, movingMs, frameMs: s.meanMs, phase: s.phase, mph: s.mph, place: s.place, stillRacing: s.stillRacing, overtakes: s.overtakes, caught: s.caught, audio, decoder, errors }));
  await page.close();
}
// Each pick raced a different mode.
if (new Set(results.map(r => r.stats.mode)).size !== results.length) { console.error("the modes picked were not all different"); failed = true; }
writeFileSync(`${out}/play.json`, JSON.stringify(results, null, 1));
await browser.close();
if (failed) { console.error("play test failed"); process.exit(1); }
