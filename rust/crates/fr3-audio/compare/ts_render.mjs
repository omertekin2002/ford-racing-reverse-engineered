// Renders compare/drive_script.json with the TypeScript AudioEngine in headless Chromium (OfflineAudioContext)
// and writes a 32-bit float stereo WAV.
//
//   node rust/crates/fr3-audio/compare/ts_render.mjs [--procedural] [out.wav] [game dir]
//
// --procedural sets no samples, so every voice takes its procedural fallback.
//
// Needs engine/node_modules (npm --prefix engine ci) for esbuild and playwright.
import { createRequire } from "node:module";
import { readFileSync, readdirSync, writeFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../../../..");
const require = createRequire(join(repo, "engine/package.json"));
const esbuild = require("esbuild");
// Prefer the globally installed Playwright, whose browsers are installed; fall back to engine/node_modules.
const { chromium } = (() => {
  try {
    return createRequire(join(process.cwd(), "noop.js"))("playwright");
  } catch {
    return require("playwright");
  }
})();

const procedural = process.argv.includes("--procedural");
const args = process.argv.slice(2).filter(arg => arg !== "--procedural");
const out = resolve(args[0] ?? "ts-drive.wav");
const game = resolve(args[1] ?? join(repo, "game"));
const script = JSON.parse(readFileSync(args[2] ? resolve(args[2]) : join(here, "drive_script.json"), "utf8"));

/** Case-insensitive lookup of a game path, as the engine's VFS does. */
function findGameFile(path) {
  let dir = game;
  for (const part of path.split("/").filter(Boolean)) {
    const match = readdirSync(dir).find(name => name.toLowerCase() === part.toLowerCase());
    if (!match) return null;
    dir = join(dir, match);
  }
  return statSync(dir).isFile() ? dir : null;
}

const bundle = await esbuild.build({
  entryPoints: [join(here, "ts_entry.ts")],
  bundle: true,
  format: "iife",
  target: "es2022",
  write: false,
  logLevel: "warning",
});
const code = bundle.outputFiles[0].text;

const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  page.on("console", message => console.error(`[page] ${message.text()}`));
  await page.route("http://fr3.test/**", async route => {
    const url = new URL(route.request().url());
    if (url.pathname === "/") {
      await route.fulfill({ contentType: "text/html", body: "<!doctype html><title>audio</title>" });
    } else if (url.pathname === "/harness.js") {
      await route.fulfill({ contentType: "text/javascript", body: code });
    } else if (url.pathname.startsWith("/game/")) {
      const file = findGameFile(decodeURIComponent(url.pathname.slice("/game/".length)));
      if (file) await route.fulfill({ body: readFileSync(file) });
      else await route.fulfill({ status: 404, body: "" });
    } else {
      await route.fulfill({ status: 404, body: "" });
    }
  });
  await page.goto("http://fr3.test/");
  await page.addScriptTag({ url: "http://fr3.test/harness.js" });
  const result = await page.evaluate(s => globalThis.renderDrive(s.script, s.procedural), { script, procedural });
  for (const line of result.log) console.error(line);
  const left = new Float32Array(new Uint8Array(Buffer.from(result.left, "base64")).buffer);
  const right = new Float32Array(new Uint8Array(Buffer.from(result.right, "base64")).buffer);
  const frames = left.length;
  const data = Buffer.alloc(frames * 8);
  for (let i = 0; i < frames; i++) {
    data.writeFloatLE(left[i], i * 8);
    data.writeFloatLE(right[i], i * 8 + 4);
  }
  const header = Buffer.alloc(44);
  header.write("RIFF", 0);
  header.writeUInt32LE(36 + data.length, 4);
  header.write("WAVEfmt ", 8);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(3, 20);
  header.writeUInt16LE(2, 22);
  header.writeUInt32LE(script.sampleRate, 24);
  header.writeUInt32LE(script.sampleRate * 8, 28);
  header.writeUInt16LE(8, 32);
  header.writeUInt16LE(32, 34);
  header.write("data", 36);
  header.writeUInt32LE(data.length, 40);
  writeFileSync(out, Buffer.concat([header, data]));
  let peak = 0;
  for (let i = 0; i < frames; i++) peak = Math.max(peak, Math.abs(left[i]), Math.abs(right[i]));
  console.error(`wrote ${out} (${frames} frames, peak ${peak.toFixed(3)})`);
} finally {
  await browser.close();
}
