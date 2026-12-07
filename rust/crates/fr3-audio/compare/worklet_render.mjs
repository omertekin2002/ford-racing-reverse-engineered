// Renders the scripted drive through the browser build's mixer as it runs in the page: fr3_audio_worklet.wasm on an
// AudioWorklet's rendering thread, in headless Chromium (OfflineAudioContext), fed the command batches that
// `render_wav --commands` wrote, each applied at the frame it names. Writes a 32-bit float stereo WAV, so
// compare.py can hold it against the TypeScript render (ts_render.mjs) and the native Rust one (render_wav).
//
//   cargo run --release -p fr3-audio --example render_wav -- --commands drive.cmd rust.wav
//   node rust/crates/fr3-audio/compare/worklet_render.mjs fr3_audio_worklet.wasm drive.cmd worklet.wav [rate] [seconds]
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const { chromium } = createRequire(join(process.cwd(), "noop.js"))("playwright");
const [wasmPath, commandsPath, out = "worklet.wav", rate = "48000", seconds = "12"] = process.argv.slice(2);
const wasm = readFileSync(wasmPath).toString("base64");
const commands = readFileSync(commandsPath).toString("base64");

const processor = `
registerProcessor("fr3-audio-offline", class extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const { wasm, commands } = options.processorOptions;
    this.wasm = new WebAssembly.Instance(new WebAssembly.Module(wasm), {}).exports;
    this.wasm.fr3_audio_init(sampleRate);
    this.right = this.wasm.fr3_audio_right_offset();
    this.batches = [];
    const view = new DataView(commands);
    for (let at = 0; at < commands.byteLength;) {
      const frame = view.getUint32(at, true), len = view.getUint32(at + 4, true);
      this.batches.push({ frame, bytes: new Uint8Array(commands, at + 8, len) });
      at += 8 + len;
    }
    this.next = 0;
    this.errors = 0;
  }
  process(_inputs, outputs) {
    while (this.next < this.batches.length && this.batches[this.next].frame <= currentFrame) {
      const { bytes } = this.batches[this.next++];
      const at = this.wasm.fr3_audio_input(bytes.length);
      new Uint8Array(this.wasm.memory.buffer, at, bytes.length).set(bytes);
      this.errors = this.wasm.fr3_audio_apply();
    }
    const out = outputs[0], frames = out[0].length;
    const at = this.wasm.fr3_audio_render(frames) >>> 2;
    const heap = new Float32Array(this.wasm.memory.buffer);
    out[0].set(heap.subarray(at, at + frames));
    out[1].set(heap.subarray(at + this.right, at + this.right + frames));
    return true;
  }
});`;

const browser = await chromium.launch();
const page = await browser.newPage();
// AudioWorklet needs a secure context: serve an empty page at localhost.
await page.route("http://localhost/", route => route.fulfill({ contentType: "text/html", body: "<!DOCTYPE html>" }));
await page.goto("http://localhost/");
const result = await page.evaluate(async ({ wasm, commands, processor, rate, seconds }) => {
  const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0)).buffer;
  const context = new OfflineAudioContext({ numberOfChannels: 2, length: Math.round(rate * seconds), sampleRate: rate });
  await context.audioWorklet.addModule(URL.createObjectURL(new Blob([processor], { type: "text/javascript" })));
  const node = new AudioWorkletNode(context, "fr3-audio-offline", {
    numberOfInputs: 0, outputChannelCount: [2], processorOptions: { wasm: bytes(wasm), commands: bytes(commands) },
  });
  node.connect(context.destination);
  const started = performance.now();
  const buffer = await context.startRendering();
  const [l, r] = [buffer.getChannelData(0), buffer.getChannelData(1)];
  const interleaved = new Float32Array(l.length * 2);
  for (let i = 0; i < l.length; i++) { interleaved[2 * i] = l[i]; interleaved[2 * i + 1] = r[i]; }
  let s = "";
  const u8 = new Uint8Array(interleaved.buffer);
  for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode(...u8.subarray(i, i + 0x8000));
  return { pcm: btoa(s), ms: performance.now() - started };
}, { wasm, commands, processor, rate: Number(rate), seconds: Number(seconds) });
await browser.close();

const pcm = Buffer.from(result.pcm, "base64");
const header = Buffer.alloc(44);
header.write("RIFF", 0); header.writeUInt32LE(36 + pcm.length, 4); header.write("WAVEfmt ", 8);
header.writeUInt32LE(16, 16); header.writeUInt16LE(3, 20); header.writeUInt16LE(2, 22);
header.writeUInt32LE(Number(rate), 24); header.writeUInt32LE(Number(rate) * 8, 28); header.writeUInt16LE(8, 32);
header.writeUInt16LE(32, 34); header.write("data", 36); header.writeUInt32LE(pcm.length, 40);
writeFileSync(out, Buffer.concat([header, pcm]));
console.error(`wrote ${out}: ${pcm.length / 8} frames rendered in the worklet in ${result.ms.toFixed(0)} ms`);
