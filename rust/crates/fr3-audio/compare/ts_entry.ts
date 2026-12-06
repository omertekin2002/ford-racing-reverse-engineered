// Browser-side harness: renders compare/drive_script.json with the real TypeScript AudioEngine in an
// OfflineAudioContext, loading the samples exactly as App.loadSharedAudioOnce / loadEngineBankForCar do.
// Bundled by ts_render.mjs with esbuild; game files are served under /game/.
import { AudioEngine, type AudioSample, type EngineLayer, type EngineLayerRole } from "../../../../engine/src/audio/audioEngine";
import { parseSpc, type SpcBank, type SpcEntry } from "../../../../engine/src/formats/spc";
import { parseEngineSoundDatabase } from "../../../../engine/src/formats/databases";
import {
  GEN_ENGINE_SPC_PATH, defaultReferenceRpmForRole, pickBoostEntry, pickCollisionEntry, pickGenEngineAuxEntries,
  pickSkidEntry, pickWindEntry, resolveCarEngineSound, resolveEngineLayerRole,
} from "../../../../engine/src/app";
import { clamp } from "../../../../engine/src/math/mat4";

type Keys = [number, number][];
interface Script {
  carSoundType: string; sampleRate: number; duration: number; updateHz: number; idleRpm: number; redlineRpm: number;
  tracks: Record<"rpm" | "throttle" | "speedMps" | "tyreSlip", Keys>;
  surface: [number, string][];
  events: { time: number; type: string; step?: string; impulse?: number }[];
}

async function readBytes(path: string): Promise<Uint8Array> {
  const response = await fetch(`/game/${path}`);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

async function loadSpc(path: string): Promise<SpcBank> {
  return parseSpc(await readBytes(path));
}

function track(keys: Keys, t: number): number {
  if (t <= keys[0]![0]) return keys[0]![1];
  for (let i = 1; i < keys.length; i++) {
    const [t0, v0] = keys[i - 1]!;
    const [t1, v1] = keys[i]!;
    if (t < t1) return v0 + (v1 - v0) * (t - t0) / (t1 - t0);
  }
  return keys[keys.length - 1]![1];
}

function surfaceAt(steps: [number, string][], t: number): string {
  let name = "asphalt";
  for (const [time, value] of steps) if (time <= t) name = value;
  return name;
}

function loopOf(entry: SpcEntry): AudioSample["loop"] {
  const smpl = entry.wave.smplLoops[0];
  return smpl ? {
    loopStartFrame: smpl.startFrame,
    loopEndFrame: smpl.endFrameInclusive,
    sampleRate: entry.wave.format.sampleRate,
  } : undefined;
}

/** App.loadSharedAudioOnce's sample selection. */
async function loadSharedAudio(audio: AudioEngine, log: string[]): Promise<void> {
  const [tyresBank, miscBank, genBank] = await Promise.all([
    loadSpc("SND/TYRES.SPC").catch(() => null),
    loadSpc("SND/misc.spc").catch(() => null),
    loadSpc(GEN_ENGINE_SPC_PATH).catch(() => null),
  ]);
  const windEntry = genBank ? pickWindEntry(genBank.entries) : undefined;
  if (windEntry) {
    const buffer = await audio.decodeWave(windEntry.wave.riff);
    if (buffer) audio.setWindSample({ buffer, loop: loopOf(windEntry) });
    log.push(`wind ${windEntry.name}`);
  }
  if (tyresBank && tyresBank.entries.length > 0) {
    const skidEntry = pickSkidEntry(tyresBank.entries);
    if (skidEntry) {
      const buffer = await audio.decodeWave(skidEntry.wave.riff);
      if (buffer) audio.setSkidSample({ buffer, loop: loopOf(skidEntry) });
      log.push(`skid ${skidEntry.name}`);
    }
  }
  if (miscBank && miscBank.entries.length > 0) {
    const collisionEntry = pickCollisionEntry(miscBank.entries);
    if (collisionEntry) {
      const buffer = await audio.decodeWave(collisionEntry.wave.riff);
      if (buffer) audio.setEffectSample("collision", buffer);
      log.push(`collision ${collisionEntry.name}`);
    }
    const boostEntry = pickBoostEntry(miscBank.entries);
    if (boostEntry) {
      const buffer = await audio.decodeWave(boostEntry.wave.riff);
      if (buffer) audio.setEffectSample("boost", buffer);
      log.push(`boost ${boostEntry.name}`);
    }
  }
}

/** App.loadEngineBankForCar. */
async function loadEngineBank(audio: AudioEngine, carSoundType: string, log: string[]): Promise<void> {
  const engineSounds = parseEngineSoundDatabase(new TextDecoder().decode(await readBytes("DATA/ASCII/ENGSND.DAT")));
  const { bankPath, record } = resolveCarEngineSound(
    { car: { fields: { CAR_SOUND_TYPE: carSoundType } } } as Parameters<typeof resolveCarEngineSound>[0],
    engineSounds,
  );
  log.push(`bank ${bankPath}`);
  const engBank = await loadSpc(bankPath).catch(() =>
    bankPath.toUpperCase() === "SND/ENGINE1.SPC" ? null : loadSpc("SND/ENGINE1.SPC").catch(() => null));
  if (!engBank || engBank.entries.length === 0) return;
  const sampleMap = new Map<EngineLayerRole, { startRpm: number; maxVolume: number }>();
  if (record) {
    for (const s of record.samples) {
      const role = resolveEngineLayerRole(s.type, -1);
      if (role) sampleMap.set(role, { startRpm: s.startRpm, maxVolume: s.maxVolume });
    }
  }
  const layerOf = (role: EngineLayerRole, buffer: AudioBuffer, entry: SpcEntry): EngineLayer => {
    const info = sampleMap.get(role);
    return {
      role,
      buffer,
      referenceRpm: info && Number.isFinite(info.startRpm) && info.startRpm > 0
        ? info.startRpm
        : defaultReferenceRpmForRole(role),
      maxGain: info && Number.isFinite(info.maxVolume) ? clamp(info.maxVolume, 0, 1) : 1,
      loop: loopOf(entry),
    };
  };
  const layers: EngineLayer[] = [];
  for (let i = 0; i < engBank.entries.length; i++) {
    const e = engBank.entries[i]!;
    const role = resolveEngineLayerRole(e.name, i);
    if (!role) continue;
    const buffer = await audio.decodeWave(e.wave.riff);
    if (!buffer) continue;
    layers.push(layerOf(role, buffer, e));
  }
  if (layers.length > 0 && record) {
    const present = new Set(layers.map(l => l.role));
    const genBank = await loadSpc(GEN_ENGINE_SPC_PATH).catch(() => null);
    for (const { role, entry } of pickGenEngineAuxEntries(genBank?.entries ?? [], record, present)) {
      const buffer = await audio.decodeWave(entry.wave.riff);
      if (!buffer) continue;
      layers.push(layerOf(role, buffer, entry));
    }
  }
  for (const layer of layers) {
    log.push(`layer ${layer.role} ref ${layer.referenceRpm} max ${layer.maxGain} loop ${JSON.stringify(layer.loop)}`);
  }
  if (layers.length > 0) {
    audio.setEngineBank({
      layers,
      pitchMultiplier: record && Number.isFinite(record.pitchModifier) && record.pitchModifier > 0
        ? record.pitchModifier
        : 1,
    });
  }
}

function toBase64(samples: Float32Array): string {
  const bytes = new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(binary);
}

export async function renderDrive(script: Script, procedural = false): Promise<{ left: string; right: string; log: string[] }> {
  const log: string[] = [];
  const length = Math.round(script.duration * script.sampleRate);
  const offline = new OfflineAudioContext({ numberOfChannels: 2, length, sampleRate: script.sampleRate });
  // The engine checks state === "running" and awaits resume(); an offline context only runs inside
  // startRendering(), so the proxy reports "running" and makes resume() a no-op while the graph is built.
  const context = new Proxy(offline, {
    get(target, prop) {
      if (prop === "state") return "running";
      if (prop === "resume") return async () => undefined;
      const value = Reflect.get(target, prop, target);
      return typeof value === "function" ? value.bind(target) : value;
    },
  }) as unknown as AudioContext;
  const audio = new AudioEngine({ createContext: () => context, unlockTarget: null });
  if (!await audio.resume()) throw new Error("AudioEngine.resume() failed");
  if (!procedural) {
    await loadSharedAudio(audio, log);
    await loadEngineBank(audio, script.carSoundType, log);
  }

  const apply = (k: number) => {
    const t = k / script.updateHz;
    audio.update({
      rpm: track(script.tracks.rpm, t),
      idleRpm: script.idleRpm,
      redlineRpm: script.redlineRpm,
      throttle: track(script.tracks.throttle, t),
      speedMps: track(script.tracks.speedMps, t),
      tyreSlip: track(script.tracks.tyreSlip, t),
      surface: surfaceAt(script.surface, t) as Parameters<AudioEngine["update"]>[0]["surface"],
    });
    for (const event of script.events) {
      if (Math.round(event.time * script.updateHz) !== k) continue;
      switch (event.type) {
        case "countdown": audio.playCountdown(event.step === "GO" ? "GO" : Number(event.step) as 3 | 2 | 1); break;
        case "gearShift": audio.playGearShift(); break;
        case "boost": audio.playBoost(); break;
        case "collision": audio.playCollision(event.impulse!); break;
        default: throw new Error(`unknown event ${event.type}`);
      }
    }
  };
  const updates = Math.round(script.duration * script.updateHz);
  apply(0);
  const frames: number[] = [];
  for (let k = 1; k < updates; k++) {
    offline.suspend(k / script.updateHz).then(() => {
      frames.push(Math.round(offline.currentTime * script.sampleRate));
      apply(k);
      void offline.resume();
    }, (error) => log.push(`suspend ${k} rejected: ${error}`));
  }
  const rendered = await offline.startRendering();
  log.push(`suspend frames ${frames.slice(0, 8).join(",")} ...`);
  return { left: toBase64(rendered.getChannelData(0)), right: toBase64(rendered.getChannelData(1)), log };
}

(globalThis as unknown as { renderDrive: typeof renderDrive }).renderDrive = renderDrive;
