// The page side of the Rust build's audio (fr3-play's `GameAudio` in the browser): an AudioContext whose only node
// is the "fr3-audio" AudioWorkletNode (audio-worklet.js), and the port the game's encoded audio commands go through.
// The context exists at once, so the game knows its rate and decodes samples for it, while the worklet module and
// its wasm load; commands sent before then wait here, in order. Browsers keep the context suspended until a user
// gesture: `resume` runs from the game's key and pointer handlers.
export class Fr3AudioOutput {
  constructor(workletUrl, wasmUrl) {
    this.context = new AudioContext({ latencyHint: "interactive" });
    this.queue = [];
    this.node = null;
    this.failed = null;
    window.__fr3Audio = this;
    this.ready = Promise.all([
      this.context.audioWorklet.addModule(workletUrl),
      fetch(wasmUrl).then(r => {
        if (!r.ok) throw new Error(`fetch ${wasmUrl}: HTTP ${r.status}`);
        return r.arrayBuffer();
      }),
    ]).then(([, wasm]) => {
      this.node = new AudioWorkletNode(this.context, "fr3-audio", {
        numberOfInputs: 0,
        outputChannelCount: [2],
        processorOptions: { wasm },
      });
      this.node.connect(this.context.destination);
      for (const message of this.queue) this.node.port.postMessage(message, [message]);
      this.queue = [];
    }).catch(error => {
      this.failed = String(error);
      console.error(`fr3 audio: ${error}`);
    });
  }

  sampleRate() {
    return this.context.sampleRate;
  }

  // Takes the bytes (a copy made for the call) and moves them to the audio thread.
  post(bytes) {
    const message = bytes.buffer.byteLength === bytes.byteLength ? bytes.buffer : bytes.slice().buffer;
    if (this.node) this.node.port.postMessage(message, [message]);
    else if (!this.failed) this.queue.push(message);
  }

  resume() {
    if (this.context.state !== "running") this.context.resume().catch(() => {});
  }

  pause() {
    this.context.suspend().catch(() => {});
  }

  // For tests: the worklet's counters (quanta rendered, failed command batches).
  stats() {
    if (!this.node) return Promise.resolve({ quanta: 0, errors: 0, failed: this.failed });
    return new Promise(resolve => {
      this.node.port.addEventListener("message", ({ data }) => resolve(data), { once: true });
      this.node.port.start();
      this.node.port.postMessage("stats");
    });
  }
}
