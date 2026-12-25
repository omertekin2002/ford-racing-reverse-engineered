// The original's sound buffers on WebAudio's rendering thread: fr3_audio_worklet.wasm (src/device.rs) mixes every
// quantum here. The page posts the calls of each pass (Sound::take_message) and gets back the one-shots that have ended.
class Fr3Device extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.wasm = new WebAssembly.Instance(new WebAssembly.Module(options.processorOptions.wasm), {}).exports;
    this.wasm.fr3_device_init(sampleRate);
    this.right = this.wasm.fr3_audio_right_offset();
    this.quanta = 0;
    this.errors = 0;
    this.port.onmessage = ({ data }) => {
      if (data === "stats") {
        this.port.postMessage({ quanta: this.quanta, errors: this.errors });
        return;
      }
      const bytes = new Uint8Array(data);
      const at = this.wasm.fr3_device_input(bytes.length);
      new Uint8Array(this.wasm.memory.buffer, at, bytes.length).set(bytes);
      this.errors = this.wasm.fr3_device_apply();
    };
  }

  process(_inputs, outputs) {
    const [left, right] = outputs[0];
    const at = this.wasm.fr3_device_render(left.length) >>> 2;
    // the memory may have grown since the last quantum
    const heap = new Float32Array(this.wasm.memory.buffer);
    left.set(heap.subarray(at, at + left.length));
    if (right) right.set(heap.subarray(at + this.right, at + this.right + left.length));
    const ended = this.wasm.fr3_device_ended();
    if (ended) {
      const from = this.wasm.fr3_device_ended_bytes();
      this.port.postMessage({ ended: this.wasm.memory.buffer.slice(from, from + ended) });
    }
    this.quanta++;
    return true;
  }
}
registerProcessor("fr3-device", Fr3Device);
