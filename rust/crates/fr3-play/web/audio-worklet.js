// The Rust build's mixer on WebAudio's rendering thread: fr3_audio_worklet.wasm (crate fr3-audio-worklet) renders
// every 128-frame quantum here, so the page's main thread (the game, the renderer, a slow frame) never stands between
// the mixer and the speakers. The game posts its audio calls as encoded commands (fr3_audio::remote) through the
// node's port; they run between quanta, in order.
class Fr3Audio extends AudioWorkletProcessor {
  constructor(options) {
    super();
    // Compiling synchronously is allowed off the main thread; the module is about 70 kB and has no imports.
    const instance = new WebAssembly.Instance(new WebAssembly.Module(options.processorOptions.wasm), {});
    this.wasm = instance.exports;
    this.wasm.fr3_audio_init(sampleRate);
    this.right = this.wasm.fr3_audio_right_offset();
    this.quanta = 0;
    this.errors = 0;
    this.port.onmessage = ({ data }) => {
      if (data === "stats") {
        this.port.postMessage({ quanta: this.quanta, errors: this.errors, currentFrame });
        return;
      }
      const bytes = new Uint8Array(data);
      const at = this.wasm.fr3_audio_input(bytes.length);
      new Uint8Array(this.wasm.memory.buffer, at, bytes.length).set(bytes);
      this.errors = this.wasm.fr3_audio_apply();
    };
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    const frames = out[0].length;
    const at = this.wasm.fr3_audio_render(frames) >>> 2;
    // The memory may have grown since the last quantum, so take a fresh view each time.
    const heap = new Float32Array(this.wasm.memory.buffer);
    out[0].set(heap.subarray(at, at + frames));
    if (out.length > 1) out[1].set(heap.subarray(at + this.right, at + this.right + frames));
    this.quanta++;
    return true;
  }
}
registerProcessor("fr3-audio", Fr3Audio);
