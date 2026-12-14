// Checks that the browser build saves the cup in progress and resumes it after a reload, in headless Chromium:
// GAMEF's SHUFFLE COMPETITION, CMPSL (the first cup), CMPDS, round 1 raced on the autopilot to RCRES, CMPR and ERND,
// then `localStorage["fr3.cupProgress.v1"]` must hold the WebGL build's value for it. After a reload CMPSL must open on
// the cup with "NEXT ROUND: ROUND 2" (`cupText` in `fr3Stats()`) and lead to CMPDS. Then the same round is raced with
// `localStorage`'s methods throwing (storage full or blocked): the cup is kept in memory (`savedCup`) and NEXT ROUND
// leads to CMPDS. Last, the menus open with `localStorage` itself throwing. Fails on any page error, console error, failed request or HTTP error.
//
//   node crates/fr3-play/web/cup-save.mjs URL [OUT_DIR]     (with playwright resolvable, e.g. NODE_PATH=engine/node_modules)
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const [url, out = "cup-save"] = process.argv.slice(2);
if (!url) throw new Error("usage: cup-save.mjs URL [OUT_DIR]");
mkdirSync(out, { recursive: true });
const KEY = "fr3.cupProgress.v1";
const browser = await chromium.launch({ args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader"] });
const errors = [];
const t0 = Date.now();
const log = [];
const address = `${url}${url.includes("?") ? "&" : "?"}autopilot&menu`;

/** A page in a fresh context, its errors recorded; `script` runs before the page's own. */
async function open(name, script) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 720 } });
  if (script) await context.addInitScript(script);
  const page = await context.newPage();
  page.on("pageerror", e => errors.push(`${name}: ${e.message}`));
  page.on("console", m => { if (m.type() === "error") errors.push(`${name}: ${m.text()}`); });
  page.on("requestfailed", r => errors.push(`${name}: request failed: ${r.url()} ${r.failure()?.errorText ?? ""}`));
  page.on("response", r => { if (r.status() >= 400) errors.push(`${name}: HTTP ${r.status()}: ${r.url()}`); });
  return { context, page, name };
}

const stats = page => page.evaluate(() => window.fr3Stats?.() ?? {});

async function load(run) {
  await run.page.goto(address);
  await run.page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 2 || s.error); }, undefined, { timeout: 120000 });
  // Focus the canvas without clicking it: on the title a click counts as a key.
  await run.page.locator("canvas").focus();
}

async function wait(run, state, timeout = 60000) {
  await run.page.waitForFunction(ui => { const s = window.fr3Stats?.(); return s && (s.ui === ui || s.error); }, state, { timeout, polling: 50 });
  const now = await stats(run.page);
  if (now.ui !== state) throw new Error(`${run.name}: waited for ${state}, got ${now.ui}: ${now.error}`);
  log.push({ run: run.name, screen: state, ms: Date.now() - t0 });
  await run.page.waitForTimeout(1500);
}

async function press(run, key, state, timeout) {
  await run.page.keyboard.press(key);
  await wait(run, state, timeout);
}

/** The title, then GAMEF's SHUFFLE COMPETITION (its fifth row), then CMPSL. */
async function toCupSelect(run) {
  await press(run, "Enter", "menu-MainMenu");
  for (let i = 0; i < 3; i++) {
    await run.page.keyboard.press("ArrowDown");
    await run.page.waitForTimeout(400);
  }
  await press(run, "Enter", "menu-CupSelect");
}

/** CMPDS's ACCEPT, the round on the autopilot to its finish, then RCRES, CMPR and ERND. */
async function raceRound(run) {
  await run.page.keyboard.press("Enter");
  await run.page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.screen === "race" || s.message || s.error); }, undefined, { timeout: 120000 });
  await wait(run, "race-Results", 30 * 60000);
  await run.page.keyboard.press("Enter");
  await run.page.waitForTimeout(1000);
  await press(run, "Enter", "race-CupStandings");
  await press(run, "Enter", "race-CupRoundEnd");
}

function expectResume(run, s) {
  if (s.savedCup?.cupId !== "COMPETITION1" || s.savedCup?.roundIndex !== 1) {
    errors.push(`${run.name}: the saved cup is ${JSON.stringify(s.savedCup)}, not COMPETITION1 after round 1`);
  }
  if (!/^NEXT ROUND: ROUND 2\|/.test(s.cupText ?? "")) errors.push(`${run.name}: CMPSL reads ${JSON.stringify(s.cupText)}`);
}

const result = {};

// 1. A round with working storage: saved after the round, resumed after a reload.
const saving = await open("saving");
await load(saving);
await toCupSelect(saving);
await press(saving, "Enter", "menu-CupDetails");
await raceRound(saving);
result.saved = await saving.page.evaluate(key => localStorage.getItem(key), KEY);
if (!/^\{"version":1,"cupId":"COMPETITION1","rounds":\[\[("[A-Z0-9_]+"|null|"player")(,("[A-Z0-9_]+"|null|"player"))*\]\]\}$/.test(result.saved ?? "")) {
  errors.push(`localStorage["${KEY}"] is ${JSON.stringify(result.saved)}`);
}
await saving.page.screenshot({ path: `${out}/1-ernd.png` });
await saving.page.reload();
await saving.page.waitForFunction(() => { const s = window.fr3Stats?.(); return s && (s.frames > 2 || s.error); }, undefined, { timeout: 120000 });
await saving.page.locator("canvas").focus();
await toCupSelect(saving);
result.reloaded = await stats(saving.page);
expectResume(saving, result.reloaded);
await saving.page.screenshot({ path: `${out}/2-cmpsl-after-reload.png` });
await press(saving, "Enter", "menu-CupDetails");
await saving.page.screenshot({ path: `${out}/3-cmpds-round2.png` });
await saving.context.close();

// 2. Storage whose methods throw (full or blocked): the round plays, and the cup resumes from memory.
const full = await open("storage-throws", () => {
  for (const name of ["getItem", "setItem", "removeItem"]) {
    Storage.prototype[name] = () => { throw new DOMException("storage refused", "QuotaExceededError"); };
  }
});
await load(full);
await toCupSelect(full);
await press(full, "Enter", "menu-CupDetails");
await raceRound(full);
result.memory = await stats(full.page);
if (result.memory.savedCup?.cupId !== "COMPETITION1" || result.memory.savedCup?.roundIndex !== 1) {
  errors.push(`storage-throws: the cup in memory is ${JSON.stringify(result.memory.savedCup)}`);
}
await press(full, "Enter", "race-CupDetails");
await full.page.screenshot({ path: `${out}/4-cmpds-round2-in-memory.png` });
await full.context.close();

// 3. `localStorage` itself throws (a sandboxed or privacy-blocked page): the menus open on the cups.
const blocked = await open("storage-blocked", () => {
  Object.defineProperty(window, "localStorage", { get() { throw new DOMException("blocked", "SecurityError"); } });
});
await load(blocked);
await toCupSelect(blocked);
result.blocked = await stats(blocked.page);
if (result.blocked.savedCup) errors.push(`storage-blocked: a saved cup ${JSON.stringify(result.blocked.savedCup)}`);
await blocked.context.close();

writeFileSync(`${out}/stats.json`, JSON.stringify({ log, result, errors }, null, 1));
console.log(JSON.stringify({ saved: result.saved, cupText: result.reloaded?.cupText, memory: result.memory?.savedCup ?? null, errors }));
await browser.close();
if (errors.length) process.exit(1);
