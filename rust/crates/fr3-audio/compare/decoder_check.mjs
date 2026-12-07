// Runs the resample jobs `examples/resample_jobs.rs` wrote through the browser build's decoder worker, as the page
// runs it (fr3-play/web/audio-decoder.js around fr3_audio_worklet.wasm, in headless Chromium), and checks that each
// answer is byte for byte the commands loading at the output rate writes natively.
//
//   cargo run --release -p fr3-audio --example resample_jobs -- jobs.bin
//   node rust/crates/fr3-audio/compare/decoder_check.mjs fr3_audio_worklet.wasm jobs.bin   (playwright resolvable)
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const { chromium } = createRequire(join(process.cwd(), "noop.js"))("playwright");
const [wasmPath, jobsPath] = process.argv.slice(2);
const decoder = readFileSync(new URL("../../fr3-play/web/audio-decoder.js", import.meta.url), "utf8");
const wasm = readFileSync(wasmPath);
const file = readFileSync(jobsPath);
const records = [];
for (let at = 0; at < file.length;) {
  const take = () => { const n = file.readUInt32LE(at); const bytes = file.subarray(at + 4, at + 4 + n); at += 4 + n; return bytes; };
  records.push({ label: take().toString(), job: take(), expected: take() });
}

const browser = await chromium.launch();
const page = await browser.newPage();
await page.route("http://localhost/", route => route.fulfill({ contentType: "text/html", body: "<!DOCTYPE html>" }));
await page.route("http://localhost/audio-decoder.js", route => route.fulfill({ contentType: "text/javascript", body: decoder }));
await page.route("http://localhost/fr3_audio_worklet.wasm", route => route.fulfill({ contentType: "application/wasm", body: wasm }));
await page.goto("http://localhost/");
await page.evaluate(async () => {
  const wasm = await (await fetch("fr3_audio_worklet.wasm")).arrayBuffer();
  window.worker = new Worker("audio-decoder.js");
  window.worker.postMessage({ wasm });
  window.answers = new Map();
  window.worker.onmessage = ({ data }) => window.answers.get(data.id)(data);
});
let failed = 0;
for (const [id, { label, job, expected }] of records.entries()) {
  const answer = await page.evaluate(([id, job]) => new Promise(resolve => {
    window.answers.set(id, ({ commands, ms, error }) => {
      resolve({ commands: commands ? Array.from(new Uint8Array(commands)) : null, ms, error });
    });
    const bytes = Uint8Array.from(job).buffer;
    window.worker.postMessage({ id, job: bytes }, [bytes]);
  }), [id, Array.from(job)]);
  const got = answer.commands ? Buffer.from(answer.commands) : null;
  const same = got !== null && Buffer.compare(got, expected) === 0;
  failed += !same;
  console.log(`${same ? "same" : "DIFFERENT"}: ${label} (${expected.length} bytes, ${answer.ms?.toFixed(1)} ms in the worker)${answer.error ? ` ${answer.error}` : ""}`);
}
await browser.close();
if (failed) { console.error(`${failed} of ${records.length} jobs differ`); process.exit(1); }
console.log(`all ${records.length} jobs byte-identical to native`);
