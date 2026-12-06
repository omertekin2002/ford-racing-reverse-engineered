// A recorder for what a page sends to WebAudio's speakers, for the headless tests (play.mjs, audio-jank.mjs). It
// runs on the audio rendering thread (an AudioWorkletProcessor), so a busy main thread cannot hide a dropout from it:
// every node the page connects to a context's destination is also connected to it, and it measures the sum,
// whatever produced it (cpal's scheduled AudioBufferSourceNodes, or the fr3-audio worklet).
//
// After the first sound it counts every run of at least DROPOUT_FRAMES exactly-zero frames as a dropout (the engine
// loops never fall to exact zero while a race runs) and reports the level, the peak and the longest run.
export const DROPOUT_FRAMES = 64;

export function installAudioTap(page) {
  return page.addInitScript(dropoutFrames => {
    const processor = `
      registerProcessor("fr3-tap", class extends AudioWorkletProcessor {
        constructor() {
          super();
          this.s = { frames: 0, sound: 0, sumSquares: 0, peak: 0, dropouts: 0, longestZeroRun: 0, zeroRun: 0, started: false, windowStart: -1 };
          this.port.onmessage = ({ data }) => {
            if (data === "reset") { Object.assign(this.s, { frames: 0, sound: 0, sumSquares: 0, peak: 0, dropouts: 0, longestZeroRun: 0, zeroRun: 0, windowStart: currentFrame }); return; }
            this.port.postMessage({ ...this.s, currentFrame, sampleRate });
          };
        }
        process(inputs) {
          const input = inputs[0];
          const s = this.s;
          for (let i = 0; i < 128; i++) {
            let v = 0;
            for (let c = 0; c < input.length; c++) v += input[c][i];
            if (input.length > 1) v /= input.length;
            s.frames++;
            if (v !== 0) {
              if (s.started && s.zeroRun >= ${dropoutFrames}) s.dropouts++;
              s.zeroRun = 0; s.started = true; s.sound++;
              s.sumSquares += v * v; if (Math.abs(v) > s.peak) s.peak = Math.abs(v);
            } else if (s.started) {
              s.zeroRun++; if (s.zeroRun > s.longestZeroRun) s.longestZeroRun = s.zeroRun;
            }
          }
          return true;
        }
      });`;
    const url = URL.createObjectURL(new Blob([processor], { type: "text/javascript" }));
    const taps = new Map();
    window.__tap = { contexts: [], taps };
    const tapFor = context => {
      if (!taps.has(context)) {
        const pending = [];
        const entry = { node: null, pending };
        taps.set(context, entry);
        window.__tap.contexts.push(context);
        context.audioWorklet.addModule(url).then(() => {
          entry.node = new AudioWorkletNode(context, "fr3-tap", { numberOfInputs: 1, numberOfOutputs: 0, channelCount: 2, channelCountMode: "explicit" });
          for (const source of pending) source.connect(entry.node);
        });
      }
      return taps.get(context);
    };
    const connect = AudioNode.prototype.connect;
    AudioNode.prototype.connect = function (destination, ...rest) {
      const result = connect.call(this, destination, ...rest);
      if (destination instanceof AudioDestinationNode) {
        const entry = tapFor(this.context);
        if (entry.node) connect.call(this, entry.node); else entry.pending.push(this);
      }
      return result;
    };
    const ask = message => Promise.all([...taps.entries()].map(([context, entry]) => !entry.node
      ? { state: context.state, frames: 0 }
      : new Promise(resolve => {
          entry.node.port.onmessage = ({ data }) => resolve({ state: context.state, ...data });
          entry.node.port.postMessage(message);
        })));
    window.__tapStats = async () => {
      const all = await ask("stats");
      const s = all.find(x => x.frames) ?? all[0] ?? { frames: 0 };
      return { ...s, rmsDb: 10 * Math.log10((s.sumSquares ?? 0) / Math.max(1, s.sound ?? 0) + 1e-12), contexts: all.map(x => x.state) };
    };
    window.__tapReset = () => { for (const entry of taps.values()) entry.node?.port.postMessage("reset"); };
  }, DROPOUT_FRAMES);
}
