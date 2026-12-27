// Does the audio worklet make the same sound as the native device? Renders the calls of a race (fr3-audio's example
// original_race with --messages) in headless Chromium through device-worklet.js and compares every sample.
//
//   cargo run --release -p fr3-audio --example original_race -- /tmp/race.wav 3 --messages /tmp/race.bin
//   cargo build --release -p fr3-audio-worklet --target wasm32-unknown-unknown
//   node crates/fr3-audio-worklet/web/device-check.mjs /tmp/race.bin target/wasm32-unknown-unknown/release/fr3_audio_worklet.wasm
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
const { chromium } = createRequire(import.meta.url)("playwright");
const [messages, wasm] = process.argv.slice(2);
const here = name => new URL(name, import.meta.url);
const files = {
  "/": ["text/html", "<!doctype html><title>device check</title>"],
  "/device-worklet.js": ["text/javascript", readFileSync(here("device-worklet.js"))],
  "/device_output.js": ["text/javascript", readFileSync(here("device_output.js"))],
  "/device.wasm": ["application/wasm", readFileSync(wasm)],
  "/messages": ["application/octet-stream", readFileSync(messages)],
};
const server = createServer((request, response) => {
  const file = files[request.url];
  response.writeHead(file ? 200 : 404, { "content-type": file?.[0] ?? "text/plain" });
  response.end(file?.[1]);
}).listen(0, "127.0.0.1");
await new Promise(resolve => server.once("listening", resolve));
const browser = await chromium.launch({ args: ["--autoplay-policy=no-user-gesture-required"] });
const page = await browser.newPage();
await page.goto(`http://127.0.0.1:${server.address().port}/`);
const result = await page.evaluate(async () => {
  const fetched = async url => (await fetch(url)).arrayBuffer();
  const [wasm, file] = await Promise.all([fetched("device.wasm"), fetched("messages")]);
  const length = new DataView(file).getUint32(0, true);
  const message = file.slice(4, 4 + length);
  const want = new Float32Array(file.slice(4 + length));
  // every sample, in an offline context
  const context = new OfflineAudioContext(2, want.length / 2, 48000);
  await context.audioWorklet.addModule("device-worklet.js");
  const node = new AudioWorkletNode(context, "fr3-device", {
    numberOfInputs: 0, outputChannelCount: [2], processorOptions: { wasm },
  });
  node.connect(context.destination);
  const applied = new Promise(resolve => { node.port.onmessage = ({ data }) => { if (data.errors !== undefined) resolve(data); }; });
  // the message gets to the processor while the rendering waits at its beginning
  context.suspend(0).then(() => {
    node.port.postMessage(message.slice(0));
    node.port.postMessage("stats");
    return applied;
  }).then(() => context.resume());
  const heard = await context.startRendering();
  const { errors } = await applied;
  const sides = [heard.getChannelData(0), heard.getChannelData(1)];
  let worst = 0, peak = 0;
  // a quantum may pass before the message is taken: the sound begins with it
  const first = want.findIndex(x => x !== 0) >> 1;
  const begin = sides[0].findIndex((x, i) => x !== 0 || sides[1][i] !== 0);
  const shift = begin - first;
  for (let i = 0; i + shift < sides[0].length; i++) {
    for (const side of [0, 1]) {
      peak = Math.max(peak, Math.abs(want[2 * i + side]));
      worst = Math.max(worst, Math.abs(want[2 * i + side] - sides[side][i + shift]));
    }
  }
  // and the page's class with a real context: messages arrive, one-shots come back
  const { Fr3DeviceOutput } = await import("/device_output.js");
  const out = new Fr3DeviceOutput("device-worklet.js", "device.wasm");
  out.post(new Uint8Array(message));
  await out.ready;
  out.resume();
  await new Promise(resolve => setTimeout(resolve, 2500));
  const stats = await out.stats();
  return { errors, shift, worst, peak, live: { ...stats, failed: out.failed, ended: out.takeEnded().length / 8 } };
});
await browser.close();
server.close();
console.log(JSON.stringify(result));
const { errors, worst, peak, live } = result;
if (errors || worst !== 0 || peak < 0.01 || live.errors || live.failed || !live.quanta || !live.ended) process.exit(1);
