// The page side of the Rust build's audio (fr3-play's `GameAudio` in the browser): an AudioContext whose only node
// is the "fr3-audio" AudioWorkletNode (audio-worklet.js), the port the game's encoded audio commands go through, and
// a Web Worker (audio-decoder.js) that converts the samples in those commands to the context's rate, so the page
// never stalls on resampling a car's sounds.
// The context exists at once, so the game knows its rate and decodes samples for it, while the worklet module and
// its wasm load. Browsers keep the context suspended until a user gesture: `resume` runs from the game's key and
// pointer handlers.
//
// Everything reaches the worklet in the order the game asked for it: a resample job holds its place in the line, and
// the commands the game sends after it wait behind it until the worker has answered.
export class Fr3AudioOutput {
  constructor(workletUrl, wasmUrl, decoderUrl) {
    this.context = new AudioContext({ latencyHint: "interactive" });
    // Messages for the worklet, in order: { message } ready to go, or { job } waiting for the worker.
    this.line = [];
    this.node = null;
    this.failed = null;
    this.jobs = 0;
    this.decodeMs = [];
    this.worker = new Worker(decoderUrl);
    this.worker.onmessage = ({ data }) => this.decoded(data);
    this.worker.onerror = event => {
      console.error(`fr3 audio decoder: ${event.message}`);
      this.workerFailed = true;
      // Snapshot the waiting jobs first: answering one flushes the line, which would skip the next while iterating.
      const waiting = this.line.filter(entry => entry.job !== undefined).map(entry => entry.job);
      for (const id of waiting) this.decoded({ id, commands: null });
    };
    const wasm = fetch(wasmUrl).then(r => {
      if (!r.ok) throw new Error(`fetch ${wasmUrl}: HTTP ${r.status}`);
      return r.arrayBuffer();
    });
    wasm.then(bytes => this.worker.postMessage({ wasm: bytes.slice(0) })).catch(() => {});
    window.__fr3Audio = this;
    this.ready = Promise.all([this.context.audioWorklet.addModule(workletUrl), wasm]).then(([, wasm]) => {
      this.node = new AudioWorkletNode(this.context, "fr3-audio", {
        numberOfInputs: 0,
        outputChannelCount: [2],
        processorOptions: { wasm },
      });
      this.node.connect(this.context.destination);
      this.flush();
    }).catch(error => {
      this.failed = String(error);
      console.error(`fr3 audio: ${error}`);
      this.line = [];
    });
  }

  sampleRate() {
    return this.context.sampleRate;
  }

  // Takes the bytes (a copy made for the call) and moves them to the audio thread.
  post(bytes) {
    if (this.failed) return;
    const message = bytes.buffer.byteLength === bytes.byteLength ? bytes.buffer : bytes.slice().buffer;
    this.line.push({ message });
    this.flush();
  }

  // Hands a resample job (fr3_audio::resample_job's bytes, a copy made for the call) to the worker; the commands it
  // writes go to the worklet in this call's place in the line.
  decode(bytes) {
    if (this.failed) return;
    const job = ++this.jobs;
    const message = bytes.buffer.byteLength === bytes.byteLength ? bytes.buffer : bytes.slice().buffer;
    this.line.push({ job });
    if (this.workerFailed) this.decoded({ id: job, commands: null });
    else this.worker.postMessage({ id: job, job: message }, [message]);
  }

  decoded({ id, commands, ms, error }) {
    if (error) console.error(`fr3 audio decoder: ${error}`);
    if (ms !== undefined) this.decodeMs.push(ms);
    const entry = this.line.find(e => e.job === id);
    if (!entry) return;
    delete entry.job;
    entry.message = commands;
    this.flush();
  }

  // Sends the head of the line up to the first job still decoding.
  flush() {
    if (!this.node) return;
    while (this.line.length && this.line[0].job === undefined) {
      const { message } = this.line.shift();
      if (message && message.byteLength) this.node.port.postMessage(message, [message]);
    }
  }

  resume() {
    if (this.context.state !== "running") this.context.resume().catch(() => {});
  }

  pause() {
    this.context.suspend().catch(() => {});
  }

  // For tests: the worklet's counters (quanta rendered, failed command batches), and the resample jobs.
  stats() {
    const decoding = { jobs: this.jobs, decodeMs: this.decodeMs, waiting: this.line.length };
    if (!this.node) return Promise.resolve({ quanta: 0, errors: 0, failed: this.failed, ...decoding });
    return new Promise(resolve => {
      this.node.port.addEventListener("message", ({ data }) => resolve({ ...data, ...decoding }), { once: true });
      this.node.port.start();
      this.node.port.postMessage("stats");
    });
  }
}
