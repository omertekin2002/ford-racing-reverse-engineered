// Walks a Shuffle Competition cup through the browser build's menus in headless Chromium: GAMEF's SHUFFLE COMPETITION,
// CMPSL (the first cup), CMPDS, its round 1 raced on the autopilot to RCRES, then CMPR, ERND and, through NEXT ROUND,
// CMPDS again. Each screen waits for the front end's state (`ui` in `fr3Stats()`) and is screenshotted. Fails on any
// page error, console error, failed request or HTTP error, or a screen that never comes.
//
//   node crates/fr3-play/web/cup.mjs URL OUT_DIR     (with playwright resolvable, e.g. NODE_PATH=engine/node_modules)
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const [url, out = "cup"] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
const viewport = { width: 1280, height: 720 };
const page = await browser.newPage({ viewport });
const errors = [];
page.on("pageerror", e => errors.push(e.message));
page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
page.on("requestfailed", r => errors.push(`request failed: ${r.url()} ${r.failure()?.errorText ?? ""}`));
page.on("response", r => { if (r.status() >= 400) errors.push(`HTTP ${r.status()}: ${r.url()}`); });
const t0 = Date.now();
const log = [];
const at = name => log.push({ screen: name, ms: Date.now() - t0 });
await page.goto(`${url}${url.includes("?") ? "&" : "?"}autopilot&menu`);
await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 2 || s.error); }, undefined, { timeout: 120000 });
// Focus the canvas without clicking it: on the title a click counts as a key.
await page.locator("canvas").focus();
const ui = () => page.evaluate(() => window.fr3Stats?.()?.ui);
const wait = async (state, timeout = 60000) => {
  await page.waitForFunction(ui => { const s = window.fr3Stats?.(); return s && (s.ui === ui || s.error); }, state, { timeout, polling: 50 });
  const now = await ui();
  if (now !== state) throw new Error(`waited for ${state}, got ${now}: ${(await page.evaluate(() => window.fr3Stats())).error}`);
  at(state);
  // Let the screen's animations settle before the next key or the screenshot.
  await page.waitForTimeout(1500);
};
const press = async (key, state, timeout) => {
  await page.keyboard.press(key);
  await wait(state, timeout);
};
const shot = name => page.screenshot({ path: `${out}/${name}.png` });
await press("Enter", "menu-MainMenu");
// SHUFFLE COMPETITION is GAMEF's fifth row: Down from QUICK RACE passes SINGLE PLAYER and OPTIONS (MULTIPLAYER is
// greyed out and skipped by focus).
for (let i = 0; i < 3; i++) {
  await page.keyboard.press("ArrowDown");
  await page.waitForTimeout(400);
}
await shot("1-gamef");
await press("Enter", "menu-CupSelect");
await shot("2-cmpsl");
await press("Enter", "menu-CupDetails");
await shot("3-cmpds");
await page.keyboard.press("Enter");
await page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.screen === "race" || s.message || s.error); }, undefined, { timeout: 120000 });
at("race");
await page.waitForTimeout(5000);
await shot("4-race");
// COMPETITION1's round 1 (COMP.DAT): RANCH_1975 on JAPBF, 2 laps of RACING, EASY.
const race = await page.evaluate(() => window.fr3Stats());
const round = { track: race.track, car: race.car, mode: race.mode, laps: race.laps, difficulty: race.difficulty };
const expected = { track: "JAPBF", car: "RANCH_1975", mode: "RACING", laps: 2, difficulty: 0 };
for (const [key, value] of Object.entries(expected)) {
  if (String(round[key]).toUpperCase() !== String(value)) errors.push(`round 1 races ${key} ${round[key]}, not ${value}`);
}
// The round runs to its finish on the autopilot: RCRES, then its list, then CMPR.
await wait("race-Results", 30 * 60000);
await shot("5-rcres");
await page.keyboard.press("Enter");
await page.waitForTimeout(1000);
await press("Enter", "race-CupStandings");
await shot("6-cmpr");
await press("Enter", "race-CupRoundEnd");
await shot("7-ernd");
await press("Enter", "race-CupDetails");
await shot("8-cmpds-round2");
const stats = await page.evaluate(() => window.fr3Stats());
writeFileSync(`${out}/stats.json`, JSON.stringify({ log, round, errors, stats }, null, 1));
console.log(JSON.stringify({ log, round, errors, frames: stats.frames, error: stats.error ?? null }));
await browser.close();
if (errors.length || stats.error) {
  console.error("cup walk failed");
  process.exit(1);
}
