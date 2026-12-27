#!/usr/bin/env python3
"""What Windows makes of the announcer's files: the MS ADPCM decoder of msadp32.acm and the voice mixer of DirectMusic's synthesizer, dmsynth.dll, run in unicorn.
  ~/.local/share/fr3-tools/venv/bin/python audio-music_windows.py [OUT.json [SECONDS]]
The two DLLs (Windows 10.0.19041.1, x86) come from Microsoft's symbol server into artifacts/reference/work/audio-effects/windows and are checked by hash (see audio-effects_windows.py).
Functions used: msadp32 0x1f4c (next step), 0x1f65 (next sample); dmsynth 0xf4e0 CDigitalAudio::Init, 0xf620 CDigitalAudio::VRELToVFRACT, 0x10740 CVoice::Init, 0xf9e0 CDigitalAudio::Mix with
0x17d80 MixMulti16, 0xaa50 CSynth::FinishMix. docs/original/music-speech-movies.md 3.5.
OUT.json: `decoded` file -> CRC-32 of its 16-bit samples; `gains` master volume -> factors of left and right; `voices` first frames of some lines at some volumes, as left and right in turn.
With SECONDS it takes random lines, places and volumes for so long; the tests of the crate read such a file too: AUDIO_MUSIC_WINDOWS=OUT.json."""

import importlib
import json
import math
import os
import random
import struct
import sys
import time
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
W = importlib.import_module("audio-effects_windows")
GAME = os.path.join(HERE, "../../../game/SND/SPEECH")
OUT = os.path.join(HERE, "../../../rust/crates/fr3-audio/tests/data/audio-music_windows.json")

W.FILES["msadp32.acm"] = ("31B36BDE9000", "0d01bd959b2369ae1fb03449cf2ecfeb9c8e4d18e002d6c36c4458268d25bce8")
W.FILES["dmsynth.dll"] = ("C3BEDCD421000", "04ebaf3c0e3a7d204ea5005400f89ee3d90c3690e7d582c782d462abf9b09489")
W.MATH["_CIlog10"] = (math.log10, 1, True)


def chunks(path):
    with open(path, "rb") as f:
        d = f.read()
    at, out = 12, {}
    while at + 8 <= len(d):
        size = struct.unpack_from("<I", d, at + 4)[0]
        out[d[at : at + 4]] = d[at + 8 : at + 8 + size]
        at += 8 + size + (size & 1)
    return out


class Dll(W.Dll):
    def bind(s, slot, name):
        super().bind(slot, name)
        if name == "MulDiv":
            at = s.alloc(16)
            s.u.mem_write(at, b"\x90\xc2\x0c\x00")
            s.on(at, s.mul_div)
            s.u.mem_write(slot, struct.pack("<I", at))

    def mul_div(s, u):
        a, b, c = s.words(u.reg_read(W.UC_X86_REG_ESP) + 4, 3, "i")
        x = (abs(a * b) + c // 2) // c
        u.reg_write(W.UC_X86_REG_EAX, (x if a * b >= 0 else -x) & 0xFFFFFFFF)


class Decoder:
    """Blocks as the format defines them; the two steps of the arithmetic are the DLL's. Their results are kept: there are few different arguments for the first one."""

    def __init__(s):
        s.d = W.Dll("msadp32.acm")
        s.steps = {}

    def step(s, nibble, delta):
        k = nibble, delta
        if k not in s.steps:
            s.steps[k] = s.d.call(0x1F4C, ecx=nibble, edx=delta)
        return s.steps[k]

    def decode(s, path):
        c = chunks(path)
        block = struct.unpack_from("<H", c[b"fmt "], 12)[0]
        pairs = struct.unpack_from("<14h", c[b"fmt "], 22)
        out = []
        for at in range(0, len(c[b"data"]), block):
            b = c[b"data"][at : at + block]
            c1, c2 = pairs[2 * b[0] : 2 * b[0] + 2]
            delta, newer, older = struct.unpack_from("<3h", b, 1)
            out += [older, newer]
            for x in b[7:]:
                for nibble in (x >> 4, x & 15):
                    sample = s.d.call(0x1F65, ecx=newer, edx=c1, args=(older, c2, nibble, delta))
                    older, newer = newer, sample - (1 << 32) if sample >> 31 else sample
                    delta = s.step(nibble, delta)
                    out.append(newer)
        return out[: struct.unpack("<I", c[b"fact"][:4])[0]]


class Synth:
    def __init__(s):
        s.d = Dll("dmsynth.dll")
        s.d.call(0x10740)

    def factor(s, volume):
        """VRELToVFRACT, 1/100 dB -> 1/4095."""
        return s.d.call(0xF620, ecx=volume)

    def gains(s, master):
        """`master` as the game sets it: plus the boost (HandleSetBoost: 600), channel volume 100 and panorama 64 (tables of the DLL), as CVoice::GetNewVolume adds them."""
        d = s.d
        channel = d.words(d.base + 0x15F0 + 4 * 100, 1, "i")[0]
        left, right = (d.words(d.base + 0x1C740 + 4 * i, 1, "i")[0] for i in (63, 64))
        return [s.factor(master + 600 + channel + side) for side in (left, right)]

    def voice(s, pcm, gains, frames):
        """The first frames of a voice: CDigitalAudio::Mix from silence to `gains` in 88 frames, then at rest, 44100 Hz against 22050, two buses; then FinishMix."""
        d = s.d
        data = d.alloc(2 * len(pcm) + 8)
        d.u.mem_write(data, struct.pack(f"<{len(pcm)}h", *pcm))
        audio, wave = d.alloc(0x100), d.alloc(0x40)
        d.u.mem_write(audio, bytes(0x100))

        def w32(at, *v):
            d.u.mem_write(at, struct.pack(f"<{len(v)}i", *v))

        w32(wave + 0x14, data)
        w32(audio, wave)
        w32(audio + 0x28, data)  # samples
        w32(audio + 0x2C, 2 << 12, 2 << 12, 0, 0, 0, len(pcm) << 12, len(pcm) << 12)  # pitch, pitch now, .., position, loop, end, length
        d.u.mem_write(audio + 0x1C, bytes([1]))  # 16 bits
        w32(audio + 0x74, 1)  # no loop
        buses = [d.alloc(2 * frames + 64) for _ in range(2)]
        for b in buses:
            d.u.mem_write(b, bytes(2 * frames + 64))
        at, last = 0, [0, 0]
        for n in (88, frames - 88):
            pointers, new, old = d.alloc(8), d.alloc(8), d.alloc(8)
            w32(pointers, *(b + 2 * at for b in buses))
            w32(new, *gains)
            w32(old, *last)
            # buffers, buses, stereo flag, frames, change of volume, new and old volumes, pitch, filter
            d.call(0xF9E0, ecx=audio, args=(pointers, 2, 0, n, 9600 if at == 0 else 0, new, old, 0, 0, 0, 0, 0))
            at, last = at + n, gains
        synth = d.alloc(0x300)
        d.u.mem_write(synth, bytes(0x300))
        for b in buses:
            d.call(0xAA50, ecx=synth, args=(b, frames, 0))
        both = [struct.unpack(f"<{frames}h", d.u.mem_read(b, 2 * frames)) for b in buses]
        return [x for pair in zip(*both, strict=True) for x in pair]


def more(seconds):
    decoder = Decoder()
    synth = Synth()
    out = dict(decoded={}, gains={m: synth.gains(m) for m in range(-9000, 1001, 7)}, voices=[])
    rng = random.Random(9)
    paths = sorted(os.path.join(folder, f) for folder, _, names in os.walk(GAME) for f in names if f.lower().endswith(".wav"))
    rng.shuffle(paths)
    end = time.time() + seconds
    while paths and time.time() < end:
        path = paths.pop()
        synth = Synth()  # its heap is never freed
        name = os.path.relpath(path, GAME)[:-4].upper()
        pcm = decoder.decode(path)
        out["decoded"][name] = zlib.crc32(struct.pack(f"<{len(pcm)}h", *pcm))
        for _ in range(3):
            master, start = rng.randint(-9000, 1000), rng.randrange(0, max(1, len(pcm) - 1000), 2)
            out["voices"].append(dict(file=name, start=start, master=master, frames=synth.voice(pcm[start:], synth.gains(master), 300)))
    with open(sys.argv[1], "w") as f:
        json.dump(out, f, separators=(",", ":"))
    print(len(out["decoded"]), "lines,", len(out["voices"]), "voices")


def main():
    decoder, synth = Decoder(), Synth()
    out = dict(decoded={}, gains={}, voices=[])
    for name in ("ENGLISH/rs01", "ENGLISH/rs04", "GERMAN/rs02", "ENGLISH/gen12"):
        folder, stem = name.split("/")
        path = next(os.path.join(GAME, folder, f) for f in os.listdir(os.path.join(GAME, folder)) if f.lower() == stem + ".wav")
        pcm = decoder.decode(path)
        out["decoded"][name.upper()] = zlib.crc32(struct.pack(f"<{len(pcm)}h", *pcm))
        loud = max(range(len(pcm)), key=lambda i: abs(pcm[i])) & ~1
        for master in (-5, -518, -9000):
            start = max(0, loud - 400)
            frames = synth.voice(pcm[start:], synth.gains(master), 300)
            out["voices"].append(dict(file=name.upper(), start=start, master=master, frames=frames))
    out["gains"] = {m: synth.gains(m) for m in list(range(-9000, 1001, 97)) + [-518, -5, 1000]}
    with open(sys.argv[1] if len(sys.argv) > 1 else OUT, "w") as f:
        json.dump(out, f, separators=(",", ":"))
    print(out["decoded"], out["gains"][-5], out["gains"][-518], [v["frames"][198:202] for v in out["voices"]])


if __name__ == "__main__":
    if len(sys.argv) > 2:
        more(float(sys.argv[2]))
    else:
        main()
