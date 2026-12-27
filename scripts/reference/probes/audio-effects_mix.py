#!/usr/bin/env python3
"""The sound of whole races as Windows mixes it: the voices of dsound.dll (CSWVoice with its rate converter, CSWFilter with CAudioSuperMix) run in the emulator
and get the calls of a race.

  ~/.local/share/fr3-tools/venv/bin/python audio-effects_mix.py COMMANDS OUT.f32 [SECONDS]
  ~/.local/share/fr3-tools/venv/bin/python audio-effects_mix.py --pack COMMANDS SUM.f32 OUT.bin      # test data: the calls without the samples and a hash of each block

COMMANDS: the calls to the sound buffers, pass by pass (rust/crates/fr3-play/examples/sound_commands.rs; that they are those of the original is what sound_calls.py and
the tests audio-effects_race and audio-effects_passes compare). OUT: the sum of all voices, stereo, 48000 Hz, f32. The device mixes in blocks of 10 ms: a call counts from the next
block on. rust/crates/fr3-audio/tests/audio-effects_mix.rs plays the same calls in the port. The effect is SVerbMonoToMonoShort of dsdmo.dll, given to the frames that a
voice reads next, as CEffectChain does (0x4c8ac, 0x4c93a)."""

import importlib
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from unicorn.x86_const import UC_X86_REG_ESP

W = importlib.import_module("audio-effects_windows")
RATE, BLOCK = 48000, 480
# arguments of the functions of other DLLs that take them from the stack themselves; the rest leaves them there
STDCALL = {
    "HeapAlloc": 3, "HeapFree": 3, "EnterCriticalSection": 1, "LeaveCriticalSection": 1, "InitializeCriticalSection": 1, "DeleteCriticalSection": 1,
    "SwitchToThread": 0, "RegOpenKeyExA": 5, "RegQueryValueExA": 6, "RegCloseKey": 1,
}  # fmt: skip


class Dll(W.Dll):
    """With the functions of Windows that the voices need."""

    def bind(s, slot, name):
        code = None
        if name == "_ftol2":  # as 64 bits in EDX:EAX
            code = b"\x83\xec\x08\xdd\x0c\x24\x58\x5a\xc3"
        if name in STDCALL:
            code = b"\x90\xb8\1\0\0\0\xc2" + struct.pack("<H", 4 * STDCALL[name])
        if name in ("HeapAlloc", "_aligned_malloc", "malloc"):
            argument = 2 if name == "HeapAlloc" else 0
            end = b"\xc2\x0c\0" if argument else b"\xc3"
            at, slot_for = s.alloc(64), s.alloc(4)
            code = b"\x90\xa1" + struct.pack("<I", slot_for) + end

            def make(u, argument=argument, slot_for=slot_for):
                n = s.words(u.reg_read(UC_X86_REG_ESP) + 4 + 4 * argument)[0]
                u.mem_write(slot_for, struct.pack("<I", s.alloc(n)))

            s.on(at, make)
        elif name == "_isnan":
            code = b"\x31\xc0\xc3"
        elif name in ("memcpy", "memmove", "memset", "memcmp"):
            # push esi; push edi; the three arguments; rep; pop edi; pop esi
            load = {"memset": b"\x8b\x7c\x24\x0c\x8b\x44\x24\x10"}.get(name, b"\x8b\x7c\x24\x0c\x8b\x74\x24\x10")
            work = {"memset": b"\xf3\xaa", "memcmp": b"\x39\xc0\xf3\xa6\x0f\x95\xc0\x0f\xb6\xc0"}.get(name, b"\xf3\xa4")
            keep = b"" if name == "memcmp" else b"\x8b\x44\x24\x0c"
            code = b"\x56\x57" + load + b"\x8b\x4c\x24\x14" + work + keep + b"\x5f\x5e\xc3"
        if code is None:
            return super().bind(slot, name)
        if name not in ("HeapAlloc", "_aligned_malloc", "malloc"):
            at = s.alloc(64)
        s.u.mem_write(at, code)
        s.u.mem_write(slot, struct.pack("<I", at))

    def method(s, this, slot, *args):
        """A method of an interface: the object itself is the first argument."""
        return s.call(s.words(s.words(this)[0] + 4 * slot)[0] - s.base, args=(this, *args))

    def wave(s, tag, channels, rate, bits):
        at = s.alloc(32)
        frame = channels * bits // 8
        s.u.mem_write(at, struct.pack("<HHIIHHH", tag, channels, rate, rate * frame, frame, bits, 0))
        return at


def ok(result, what):
    assert result < 0x80000000, f"{what}: {result:#x}"


class Voice:
    """A CLeapSecondaryRenderWaveBuffer: voice with converter into the auxiliary buffer, from there through the matrix into the sum (0x57f58)."""

    def __init__(v, mixer, sample):
        d = mixer.d
        v.mixer, v.d, v.sample = mixer, d, sample
        size = len(sample.pcm)
        v.data = d.alloc(size)
        d.u.mem_write(v.data, sample.pcm)
        out, none = d.alloc(4), d.base + mixer.null
        wave = d.wave(1, sample.channels, sample.rate, 16)
        v.aux = mixer.aux(sample.channels)
        ok(d.call(0x63172, ecx=wave, edx=1, args=(1, none, 0, v.aux[0], mixer.buffers, 0, out)), "voice")
        v.voice = d.words(out)[0]
        ok(d.call(0x64114, ecx=out), "matrix")
        unknown = d.words(out)[0]
        inputs, outputs = d.alloc(4), d.alloc(4)
        d.u.mem_write(inputs, struct.pack("<I", v.aux[0]))
        d.u.mem_write(outputs, struct.pack("<I", mixer.sum[0]))
        ok(d.call(0x624CB, ecx=none, edx=unknown, args=(1, inputs, 1, outputs, mixer.buffers, out)), "filter")
        v.filter = d.words(out)[0]
        # IAudioSuperMix and IAudioSRC of the two objects
        v.matrix = unknown - 4
        v.converter = d.words(v.voice + 0x334)[0] + 0x3C
        v.playing = v.looped = False
        v.position, v.volume, v.pan, v.frequency = 0, 0, 0, sample.rate
        v.effect, v.ahead = None, 0
        v.packet = d.alloc(24)
        d.u.mem_write(v.packet, struct.pack("<6I", v.data, size, 0, size, 0, 0))
        v.submit()
        v.attenuate()

    def submit(v):
        ok(v.d.call(0x63C84, ecx=v.voice, args=(v.packet,)), "packet")

    def attenuate(v):
        """SetAttenuation, 0x59490."""
        d = v.d
        levels = [v.volume - max(v.pan, 0), v.volume + min(v.pan, 0)]
        side = [cut(d.call(0x3372E, level) * float.fromhex("0x1.0001p-16")) for level in levels]
        # a stereo sample goes straight to its sides
        matrix = side if v.sample.channels == 1 else [side[0], 0.0, 0.0, side[1]]
        at = v.mixer.scratch
        d.u.mem_write(at, struct.pack(f"<{len(matrix)}f", *matrix))
        ok(d.call(0x64B80, args=(v.matrix, v.sample.channels, 2, at)), "coefficients")

    def rate(v):
        ok(v.d.call(0x653B0, args=(v.converter, struct.unpack("<f", struct.pack("<f", RATE / v.frequency))[0])), "rate")

    def place(v):
        """Bytes read, CSWVoice::GetPosition."""
        at = v.mixer.scratch
        v.d.call(0x6325A, ecx=v.voice, args=(at,))
        return v.d.words(at + 4)[0]

    def play(v, looped, rewind):
        if v.frequency < 1000:  # PitchFloor of FR3AddOns
            v.frequency = v.sample.rate
            v.rate()
        if not v.playing:
            if rewind:
                v.position = 0
            v.begin_effect()
            v.d.call(0x63B89, ecx=v.voice, args=(v.position,))
        if looped:
            v.d.call(0x63B5C, ecx=v.voice)
        v.d.call(0x2EC80, ecx=v.voice)
        v.playing, v.looped = True, looped

    def stop(v):
        if v.playing:
            v.position = v.place()
            v.d.call(0x63BD0, ecx=v.voice, args=(0x1000,))
            v.playing = False

    def rewind(v):
        v.position = 0
        if v.playing:
            v.d.call(0x63B89, ecx=v.voice, args=(0,))

    def begin_effect(v):
        """StartFxProcessing, 0x4c93a: empty, then the 32 frames before the first one."""
        if v.effect:
            v.effect.clear()
            v.d.u.mem_write(v.data, v.sample.pcm)
            size = len(v.sample.pcm)
            before = [(v.position - 64 + i) % size for i in range(64)]
            v.effect.run(bytes(v.sample.pcm[i] for i in before))
            v.ahead = v.position

    def feed_effect(v):
        """The frames that the converter is about to read go through the effect."""
        need = v.d.call(0x65190, args=(v.d.words(v.voice + 0x334)[0], BLOCK)) * 2
        size, at = len(v.sample.pcm), v.place()
        ready = (v.ahead - at) % size if v.ahead != at else 0
        while need > ready:
            n = min(need - ready, size - v.ahead)
            v.d.u.mem_write(v.data + v.ahead, v.effect.run(v.sample.pcm[v.ahead : v.ahead + n]))
            ready += n
            v.ahead = (v.ahead + n) % size
            if not v.looped and v.ahead == 0:
                break

    def reverb(v, on):
        v.effect = Effect(v.mixer.fx, v.sample.rate) if on and v.sample.effects else None
        v.d.u.mem_write(v.data, v.sample.pcm)
        if v.playing:
            v.position = v.place()
            v.begin_effect()

    def process(v):
        d = v.d
        if not v.playing:
            return
        if v.effect:
            v.feed_effect()
        d.u.mem_write(v.aux[1] + 0x40, bytes(4))
        d.call(0x63700, ecx=v.voice)
        d.call(0x62710, ecx=v.filter)
        if not d.words(v.voice + 0x2CC)[0]:  # OnPacketCompletion, 0x58f60
            d.call(0x63BD0, ecx=v.voice, args=(0x20,))
            v.submit()
            v.playing, v.position = False, 0


class Effect:
    def __init__(e, d, rate):
        e.d, e.v, e.buffer, e.work = d, d.alloc(0x94), d.alloc(0x14008), d.alloc(0x20000)
        e.clear()
        d.call(0x11110, ecx=e.v, args=(float(rate),))
        d.call(0x11260, ecx=e.v, args=(-1.0, -8.0, 1500.0, 0.3))
        e.start = bytes(d.u.mem_read(e.v, 0x94))

    def clear(e):
        e.d.u.mem_write(e.buffer, bytes(0x14008))
        if hasattr(e, "start"):
            e.d.u.mem_write(e.v, e.start)

    def run(e, pcm):
        if not pcm:
            return b""
        e.d.u.mem_write(e.work, bytes(pcm))
        e.d.call(0x11790, ecx=len(pcm) // 2, edx=e.work, args=(e.work, e.v, e.buffer))
        return bytes(e.d.u.mem_read(e.work, len(pcm)))


def cut(x):
    """Double to float as the DLL stores it (to nearest)."""
    return struct.unpack("<f", struct.pack("<f", x))[0]


class Sample:
    def __init__(s, rate, channels, effects, pcm):
        s.rate, s.channels, s.effects, s.pcm = rate, channels, effects, pcm


class Mixer:
    def __init__(m):
        m.clear()

    def clear(m):
        m.d, m.fx = Dll("dsound.dll"), W.Dll("dsdmo.dll")
        d = m.d
        d.u.mem_map(0, 0x1000)  # fs:0, the list of exception handlers
        for start in d.words(d.base + 0x2DB4, 16):  # what the DLL prepares when it is loaded
            if start:
                d.call(start - d.base)
        m.null = d.alloc(16) - d.base
        m.scratch = d.alloc(64)
        d.u.mem_write(d.base + 0x744E8, struct.pack("<I", 1))  # the heap
        m.buffers = d.alloc(0x3A00)
        d.call(0x5CB6E, ecx=m.buffers, args=(1, 100))
        m.sum = m.buffer(2)
        m.auxes = {}
        m.samples, m.voices = {}, {}

    def buffer(m, channels):
        """Its number and its address."""
        d, out = m.d, m.d.alloc(4)
        ok(d.call(0x5CC6D, ecx=m.buffers, args=(d.wave(3, channels, RATE, 32), out)), "buffer")
        number = d.words(out)[0]
        ok(d.call(0x5CD78, ecx=m.buffers, args=(number, out)), "buffer")
        return number, d.words(out)[0]

    def aux(m, channels):
        if channels not in m.auxes:
            m.auxes[channels] = m.buffer(channels)
        return m.auxes[channels]

    def run(m, call):
        op, a = call
        if op == 0:
            m.samples[a[0]] = Sample(a[1], a[2], a[3], a[5])
        elif op == 1:
            m.voices[a[0]] = Voice(m, m.samples[a[1]])
        elif op == 2:
            m.clear()
        elif op < 10 and a[0] in m.voices:
            v = m.voices[a[0]]
            if op == 3:
                v.play(bool(a[1]), bool(a[2]))
            elif op == 4:
                v.stop()
            elif op == 5:
                v.rewind()
            elif op in (6, 7):
                level = a[1] - (a[1] >> 31 << 32)
                if op == 6:
                    v.volume = level
                else:
                    v.pan = level
                v.attenuate()
            elif op == 8:
                v.frequency = max(a[1], 1)
                if v.frequency >= 100:
                    v.rate()
            elif op == 9:
                v.reverb(bool(a[1]))

    def block(m):
        d, (_, at) = m.d, m.sum
        data = d.words(at + 0x38)[0]
        d.u.mem_write(at + 0x40, bytes(4))
        d.u.mem_write(data, bytes(8 * BLOCK))
        for v in m.voices.values():
            v.process()
        return bytes(d.u.mem_read(data, 8 * BLOCK))


def passes(data):
    """(time in seconds, calls) of each pass."""
    count = {0: 5, 1: 2, 2: 0, 3: 4, 4: 1, 5: 1, 6: 2, 7: 2, 8: 2, 9: 2, 10: 5, 11: 4, 12: 2, 13: 1, 14: 2, 15: 4, 16: 1}
    at, now, calls = 0, None, []
    while at < len(data):
        op = data[at]
        at += 1
        if op == 255:
            if now is not None:
                yield now, calls
            now, calls = struct.unpack_from("<d", data, at)[0], []
            at += 8
            continue
        a = list(struct.unpack_from(f"<{count[op]}I", data, at))
        at += 4 * count[op]
        if op in (0, 11):
            n = 2 * a[-1]
            a.append(data[at : at + n])
            at += n
        calls.append((op, a))
    yield now, calls


def fnv(data):
    h = 0x811C9DC5
    for b in data:
        h = (h ^ b) * 0x01000193 & 0xFFFFFFFF
    return h


def pack(commands, total, out):
    """Length of the calls, the calls with the hash of its bytes in the place of each sample, the hash of each block."""
    with open(total, "rb") as f:
        total = f.read()
    with open(commands, "rb") as f:
        todo = list(passes(f.read()))
    size, calls = 8 * BLOCK, bytearray()
    used = {a[0] for _, c in todo for op, a in c if op == 3}
    for now, calls_now in todo:
        if (now - todo[0][0]) * RATE > len(total) // 8:
            break
        calls += b"\xff" + struct.pack("<d", now)
        for op, a in calls_now:
            if op == 0:
                calls += bytes([op]) + struct.pack("<5II", *a[:4], 2, fnv(a[5]))
            elif op == 2 or op < 10 and (op == 1 or a[0] in used):
                calls += bytes([op]) + struct.pack(f"<{len(a)}I", *a)
    with open(out, "wb") as f:
        f.write(struct.pack("<I", len(calls)) + calls)
        f.write(b"".join(struct.pack("<I", fnv(total[i : i + size])) for i in range(0, len(total), size)))


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    if sys.argv[1] == "--pack":
        return pack(*sys.argv[2:5])
    with open(sys.argv[1], "rb") as f:
        todo = list(passes(f.read()))
    longest = float(sys.argv[3]) if len(sys.argv) > 3 else math.inf
    start, m, at = todo[0][0], Mixer(), 0
    end = min(todo[-1][0] - start + 0.05, longest)
    with open(sys.argv[2], "wb") as f:
        for block in range(int(end * RATE / BLOCK)):
            while at < len(todo) and round((todo[at][0] - start) * RATE) <= block * BLOCK:
                for call in todo[at][1]:
                    m.run(call)
                at += 1
            f.write(m.block())


if __name__ == "__main__":
    main()
