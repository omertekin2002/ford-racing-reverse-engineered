// Plays scripts of the running original (`tests/data/gameflow_NAME.json`) in the browser build and compares with it, as `tests/gameflow.rs` does
// with the native one: each state on the way, the states at the steps `dump` with cars, liveries and generator, and the save file at the end.
// So the WebAssembly gives what the original gave. Scripts with the step `force` need the native build.
//
//   node crates/fr3-play/web/compare.mjs URL OUT_DIR NAME...     (with playwright resolvable, e.g. NODE_PATH=engine/node_modules)
import { createRequire } from "node:module";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { inflateSync } from "node:zlib";
const require = createRequire(import.meta.url);
const { chromium } = require("playwright");
const [url, out, ...names] = process.argv.slice(2);
mkdirSync(out, { recursive: true });

const data = name => JSON.parse(readFileSync(new URL(`../tests/data/gameflow_${name}.json`, import.meta.url)));
const saved = d => inflateSync(Buffer.from(d.save, "base64"));
/** X11 names of keys as the browser calls them. */
const KEYS = { Return: "Enter", Up: "ArrowUp", Down: "ArrowDown", Left: "ArrowLeft", Right: "ArrowRight", BackSpace: "Backspace", space: "Space" };
/** Seconds that a key is held at least and until the next one: a key counts once per pass, and a pass can take long here. */
const PRESS = 0.2, GAP = 0.35, TIMEOUT = 180;
/** Seconds that a state of a race must last to be compared, as in `tests/gameflow.rs`. */
const SHORT = 0.075;
/** On a slow machine a state of one pass of the main loop lasts longer than that. */
const FEW = 2;
/** The first bytes of a save file hold an address and rubbish in the original. */
const RUBBISH = [4, 24];
const WAY = ["stage", "module", "raceState", "kind", "single", "paused", "demo"];

const holds = (s, condition) => {
  const [, name, sign, value] = condition.match(/^(\w+)(>=|<=|=)(.+)$/);
  const [have, want] = [Number(s[name] ?? 0), Number(value)];
  return sign === ">=" ? have >= want : sign === "<=" ? have <= want : have === want;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const cars = s => (s.cars ?? []).map(c => [c.grid, c.name, c.livery, c.player]).sort((a, b) => a[0] - b[0]);

async function play(browser, name) {
  const wanted = data(name);
  const start = name === "quick" ? null : saved(data("quick")).toString("base64");
  const page = await browser.newPage({ viewport: { width: 640, height: 480 } });
  const errors = [], dumps = {};
  page.on("pageerror", e => errors.push(e.message));
  page.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
  await page.addInitScript(start => {
    localStorage.clear();
    if (start) localStorage.setItem("fr3.autosave", start);
    // every change of the state, at the time of the game
    window.way = [];
    let last;
    const look = () => {
      const s = window.fr3Status?.();
      if (s?.stage !== undefined) {
        const key = [s.stage, s.module, s.raceState, s.kind, s.single, s.paused, s.demo].join();
        if (key !== last) { last = key; window.way.push({ ...s, cars: undefined }); }
      }
      requestAnimationFrame(look);
    };
    look();
  }, start);
  await page.goto(`${url}?nointro&nosound`);
  const sleep = seconds => page.waitForTimeout(seconds * 1000);
  const state = async () => (await page.evaluate(() => window.fr3Status?.())) ?? {};
  const until = async (test, what) => {
    for (const end = Date.now() + TIMEOUT * 1000; ;) {
      const s = await state();
      if (s.error) throw new Error(s.error);
      if (test(s)) return;
      if (Date.now() > end) {
        await page.screenshot({ path: `${out}/${name}_stuck.png` });
        throw new Error(`${name}: ${what} did not come: ${JSON.stringify({ ...s, cars: undefined })}`);
      }
      await sleep(0.02);
    }
  };
  const key = async text => {
    const [k, time] = text.split(":");
    await page.keyboard.down(KEYS[k] ?? k);
    await sleep(Math.max(Number(time ?? 0), PRESS));
    await page.keyboard.up(KEYS[k] ?? k);
  };
  const steps = wanted.script.split("\n").flatMap(line => line.split("#")[0].split(";")).map(s => s.trim()).filter(Boolean);
  for (const step of steps) {
    const [word, ...rest] = step.split(/\s+/);
    if (word === "key") for (const k of rest) { await key(k); await sleep(GAP); }
    else if (word === "down") await page.keyboard.down(KEYS[rest[0]] ?? rest[0]);
    else if (word === "up") await page.keyboard.up(KEYS[rest[0]] ?? rest[0]);
    else if (word === "type") await page.keyboard.type(rest.join(" "), { delay: 200 });
    else if (word === "sleep") await sleep(Number(rest[0]));
    else if (word === "wait") await until(s => rest.filter(c => !c.startsWith("timeout")).every(c => holds(s, c)), step);
    else if (word === "press") {
      const keys = rest[0].split(","), test = s => rest.slice(3).every(c => holds(s, c));
      for (const end = Date.now() + TIMEOUT * 1000; !test(await state()); keys.push(keys.shift())) {
        if (Date.now() > end) throw new Error(`${name}: ${step}: ${JSON.stringify({ ...await state(), cars: undefined })}`);
        await key(keys[0]);
        await sleep(Number(rest[1]));
      }
    }
    else if (word === "dump") dumps[rest[0]] = await state();
    else if (word === "shot") await page.screenshot({ path: `${out}/${name}_${rest[0]}.png` });
    else throw new Error(`${name}: the browser cannot ${word}`);
  }
  const wrong = [...errors];

  const log = await page.evaluate(() => window.way), way = [];
  log.forEach((s, i) => {
    const next = log[i + 1];
    const short = next && (next.time - s.time < SHORT || next.passes - s.passes <= FEW);
    const state = WAY.map(k => Number(s[k]));
    if ((s.stage === 24 || s.stage === 15 && [3, 6].includes(s.raceState) && !short) && !same(way.at(-1), state)) way.push(state);
  });
  let at = 0;
  for (const s of way) {
    const found = wanted.way.findIndex((w, i) => i >= at && same(w, s));
    if (found < 0) { wrong.push(`state ${s} is not on the way of the original`); break; }
    at = found + 1;
  }
  let raced = false;
  for (const dump of wanted.dumps) {
    const s = dumps[dump.name];
    for (const [k, value] of Object.entries(dump)) {
      if (k === "name" || k === "cars") continue;
      const have = k === "profile" ? s[k] ?? -1 : s[k];
      if (have !== value) wrong.push(`${dump.name}: ${k} is ${have}, ${value} in the original`);
    }
    // behind the first race the liveries are drawn from a generator that this race has used
    if (dump.cars && !raced && !same(cars(s), cars(dump))) wrong.push(`${dump.name}: ${JSON.stringify(cars(s))}`);
    raced ||= Boolean(dump.cars);
  }
  const ours = Buffer.from(await page.evaluate(() => localStorage.getItem("fr3.autosave")) ?? "", "base64"), theirs = saved(wanted);
  let bytes = Math.abs(ours.length - theirs.length);
  for (let i = 0; i < Math.min(ours.length, theirs.length); i++) {
    if ((i < RUBBISH[0] || i >= RUBBISH[1]) && ours[i] !== theirs[i]) bytes++;
  }
  if (bytes) wrong.push(`${bytes} bytes of the save file differ`);
  await page.close();
  return { name, states: way.length, dumps: wanted.dumps.length, saveBytes: ours.length, wrong };
}

const flags = ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--autoplay-policy=user-gesture-required"];
const browser = await chromium.launch({ args: flags, executablePath: process.env.CHROMIUM });
let failed = false;
for (const name of names) {
  const begin = Date.now();
  const report = await play(browser, name);
  console.log(JSON.stringify({ ...report, seconds: Math.round((Date.now() - begin) / 1000) }));
  writeFileSync(`${out}/${name}.json`, JSON.stringify(report, null, 1));
  failed ||= report.wrong.length > 0;
}
await browser.close();
process.exit(failed ? 1 : 0);
