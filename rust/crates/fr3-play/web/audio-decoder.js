// The Rust build's sample resampling, off the page's main thread: a Web Worker running fr3_audio_worklet.wasm's
// fr3_decode_* exports (crate fr3-audio-worklet). The page (audio_output.js) sends the module's bytes once, then
// resample jobs (fr3_audio::job: the audio commands that hand the engine a car's engine bank or the shared samples,
// at their files' rates); each answer is those commands with every sample converted to the context's rate, which the
// page passes on to the audio worklet in order.
let wasm = null;
const waiting = [];

function run({ id, job }) {
  const t0 = performance.now();
  try {
    const bytes = new Uint8Array(job);
    const at = wasm.fr3_decode_input(bytes.length);
    new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
    const length = wasm.fr3_decode_run();
    if (length === 0xffffffff) throw new Error("malformed resample job");
    // Copy out of the wasm memory into a buffer of its own, which moves to the page.
    const commands = new Uint8Array(wasm.memory.buffer, wasm.fr3_decode_output(), length).slice().buffer;
    postMessage({ id, commands, ms: performance.now() - t0 }, [commands]);
  } catch (error) {
    postMessage({ id, commands: null, error: String(error) });
  }
}

onmessage = ({ data }) => {
  if (data.wasm) {
    WebAssembly.instantiate(data.wasm, {}).then(({ instance }) => {
      wasm = instance.exports;
      for (const job of waiting.splice(0)) run(job);
    }).catch(error => {
      for (const { id } of waiting.splice(0)) postMessage({ id, commands: null, error: String(error) });
      wasm = { failed: String(error) };
    });
  } else if (wasm?.failed) {
    postMessage({ id: data.id, commands: null, error: wasm.failed });
  } else if (wasm) {
    run(data);
  } else {
    waiting.push(data);
  }
};
