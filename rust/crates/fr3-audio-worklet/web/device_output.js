// The page's side of the original's sound buffers in an audio worklet (device-worklet.js).
//
//   const out = new Fr3DeviceOutput("device-worklet.js", "fr3_audio_worklet.wasm");
//   out.post(sound.take_message())            after Sound::remote, each load and each pass, in order
//   sound.receive_ended(out.takeEnded())      before each pass
//   out.resume()                              in the handler of a key or a click: browsers start no sound by themselves
export class Fr3DeviceOutput {
  constructor(workletUrl, wasmUrl) {
    this.context = new AudioContext({ latencyHint: "interactive" });
    this.waiting = [];
    this.ended = [];
    this.node = null;
    this.failed = null;
    const wasm = fetch(wasmUrl).then(r => {
      if (!r.ok) throw new Error(`fetch ${wasmUrl}: HTTP ${r.status}`);
      return r.arrayBuffer();
    });
    this.ready = Promise.all([wasm, this.context.audioWorklet.addModule(workletUrl)]).then(([wasm]) => {
      this.node = new AudioWorkletNode(this.context, "fr3-device", {
        numberOfInputs: 0,
        outputChannelCount: [2],
        processorOptions: { wasm },
      });
      this.node.port.onmessage = ({ data }) => {
        if (data.ended) this.ended.push(new Uint8Array(data.ended));
        else this.answer?.(data);
      };
      this.node.connect(this.context.destination);
      for (const message of this.waiting.splice(0)) this.node.port.postMessage(message, [message]);
    }).catch(error => {
      this.failed = String(error);
      this.waiting = [];
      console.error(`fr3 audio: ${error}`);
    });
  }

  // Sends a message (a copy of the bytes) to the device.
  post(bytes) {
    if (this.failed || !bytes.length) return;
    const message = bytes.slice().buffer;
    if (this.node) this.node.port.postMessage(message, [message]);
    else this.waiting.push(message);
  }

  // What has ended since the last call, as one Uint8Array.
  takeEnded() {
    const parts = this.ended.splice(0);
    const all = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const part of parts) {
      all.set(part, at);
      at += part.length;
    }
    return all;
  }

  resume() {
    if (this.context.state !== "running") this.context.resume().catch(() => {});
  }

  pause() {
    this.context.suspend().catch(() => {});
  }

  // Quanta rendered and broken messages, for tests.
  stats() {
    return new Promise(resolve => {
      this.answer = resolve;
      this.node.port.postMessage("stats");
    });
  }
}
