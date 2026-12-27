// Plays the browser build in headless Chromium: a new driver, the main menu, a quick race with some driving, the pause menu, and after a
// reload the saved driver. Checks that the sound goes on while the page is blocked. Writes pictures and the states that it saw.
//
//   node crates/fr3-play/web/smoke.mjs URL OUT_DIR [--webgpu]     (with playwright resolvable, e.g. NODE_PATH=engine/node_modules)
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const args = process.argv.slice(2);
const [url, out = "smoke"] = args.filter(a => !a.startsWith("--"));
mkdirSync(out, { recursive: true });
const flags = ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--autoplay-policy=user-gesture-required"];
if (args.includes("--webgpu")) flags.push("--enable-unsafe-webgpu", "--use-webgpu-adapter=swiftshader");
const browser = await chromium.launch({ args: flags, executablePath: process.env.CHROMIUM });
const page = await browser.newPage({ viewport: { width: 640, height: 480 } });
const errors = [];
page.on("pageerror", e => errors.push(e.message));
page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });

const START = 62, DRIVER_SELECT = 12, NAME_ENTRY = 9, SETTINGS = 13, MAIN_MENU = 19, PAUSE = 53;
const seen = {};
const state = () => page.evaluate(() => window.fr3Status?.() ?? {});
async function wait(what, test, arg) {
  const found = await page.waitForFunction(([test, arg]) => {
    const s = window.fr3Status?.();
    return s && (s.error || new Function("s", "arg", `return ${test}`)(s, arg)) ? s : null;
  }, [test, arg], { timeout: 180000, polling: 50 }).then(h => h.jsonValue()).catch(async e => {
    await page.screenshot({ path: `${out}/stuck.png` });
    throw new Error(`${what} did not come: ${e.message}; ${JSON.stringify(await state())}`);
  });
  if (found.error) throw new Error(`the page reported: ${found.error}`);
  seen[what] = found;
  return found;
}
// A key counts once per pass of the game, and a pass can take long here.
async function press(key, ms = 250) {
  await page.keyboard.down(key);
  await page.waitForTimeout(ms);
  await page.keyboard.up(key);
  await page.waitForTimeout(400);
}
const module = (name, number) => wait(name, "s.module === arg", number).then(() => page.waitForTimeout(2000));

const begin = Date.now();
await page.goto(`${url}${url.includes("?") ? "&" : "?"}nointro`);
await module("title", START);
const titleMs = Date.now() - begin;
await page.screenshot({ path: `${out}/title.png` });
await press("Enter");
await module("drivers", DRIVER_SELECT);
await press("Enter");
await module("name", NAME_ENTRY);
// No B in the name: that key shows the safe-area frame, in the original too.
await page.keyboard.type("Wasm", { delay: 200 });
await press("Enter");
await module("settings", SETTINGS);
await press("Enter");
await module("main menu", MAIN_MENU);
await page.screenshot({ path: `${out}/menu.png` });
await press("ArrowUp");
await press("Enter");
await wait("race", "s.race && s.raceState === 6");
await page.waitForTimeout(1500);
await press("Enter");
await wait("go", "s.raceState === 3");
await page.keyboard.down("ArrowUp");
await wait("driving", "s.cars.some(c => c.player === 0 && c.speed > 10)");
await page.screenshot({ path: `${out}/race.png` });

// The mixer runs on a thread of its own: it must not stop when the page does.
const quanta = () => page.evaluate(() => window.fr3Output.stats());
const before = await quanta();
await page.evaluate(() => { const end = performance.now() + 1500; while (performance.now() < end); });
await page.waitForTimeout(500);
const after = await quanta();
const heardSeconds = (after.quanta - before.quanta) * 128 / (await page.evaluate(() => window.fr3Output.context.sampleRate));
await page.keyboard.up("ArrowUp");
await press("Escape");
await wait("pause", "s.paused && s.module === arg", PAUSE);
await page.waitForTimeout(1500);
await page.screenshot({ path: `${out}/pause.png` });

// The driver is still there after a reload.
await page.reload();
await module("title again", START);
await press("Enter");
await module("drivers again", DRIVER_SELECT);
await press("Enter");
await module("main menu again", MAIN_MENU);

const driven = seen.driving.cars.find(c => c.player === 0);
const report = { titleMs, car: driven.name, speed: driven.speed, position: driven.position, heardSeconds, soundErrors: after.errors, errors };
writeFileSync(`${out}/stats.json`, JSON.stringify({ report, seen }, null, 1));
console.log(JSON.stringify(report));
await browser.close();
if (errors.length || after.errors || !(heardSeconds > 1.5)) {
  console.error("smoke test failed");
  process.exit(1);
}
