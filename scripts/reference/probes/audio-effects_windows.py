#!/usr/bin/env python3
"""What Windows does with the sound buffers of the original: the software mixer of dsound.dll and the WavesReverb of dsdmo.dll, run in unicorn.
  ~/.local/share/fr3-tools/venv/bin/python audio-effects_windows.py [OUT.bin]
The two DLLs (Windows 10.0.19041.1, x86) come from Microsoft's symbol server into artifacts/reference/work/audio-effects/windows and are checked by hash.
They only run in the emulator and are never committed. OUT.bin holds the test vectors of rust/crates/fr3-audio/tests: sections of name, count and i32 or f32 values.
Functions used: dsound 0x3372e DBToAmpFactor, 0x32a50 SRCFromInt16MonoSse2, 0x68130 SRCFromInt16GeneralSafe, 0x71613 SetMixFromChannelMaskF;
dsdmo 0x11110 InitSVerb, 0x11260 SetSVerb, 0x11790 SVerbMonoToMonoShort. docs/original/audio-effects.md 2.5, 8."""

import hashlib
import math
import os
import random
import struct
import sys
import urllib.request

import pefile
from unicorn import UC_ARCH_X86, UC_HOOK_CODE, UC_MODE_32, Uc
from unicorn.x86_const import (
    UC_X86_REG_EAX,
    UC_X86_REG_ECX,
    UC_X86_REG_EDX,
    UC_X86_REG_ESP,
    UC_X86_REG_FPCW,
    UC_X86_REG_FPTAG,
)

HERE = os.path.dirname(os.path.abspath(__file__))
DIR = os.path.join(HERE, "../../../artifacts/reference/work/audio-effects/windows")
FILES = {
    "dsound.dll": (
        "59A065C97f000",
        "7c2522d2cfd4d3322bb87f587910ff1844d071723fc435fe52499eb76ab9fdac",
    ),
    "dsdmo.dll": (
        "5281B9CA30000",
        "7dd70cc4cf93de5cad67cbd41ae2f0741223616355c6ba78d51fa779a96fc020",
    ),
}
# C library functions the DLLs import: (function, arguments, arguments on the x87 stack)
MATH = {
    "_CIpow": (pow, 2, True),
    "_CIsqrt": (math.sqrt, 1, True),
    "_CIcos": (math.cos, 1, True),
    "_CIsin": (math.sin, 1, True),
    "floor": (math.floor, 1, False),
}


def fetch(name):
    key, sha = FILES[name]
    path = os.path.join(DIR, name)
    if not os.path.exists(path):
        os.makedirs(DIR, exist_ok=True)
        url = f"https://msdl.microsoft.com/download/symbols/{name}/{key}/{name}"
        with urllib.request.urlopen(url) as r, open(path, "wb") as f:
            f.write(r.read())
    with open(path, "rb") as f:
        assert hashlib.sha256(f.read()).hexdigest() == sha, name
    return path


class Dll:
    """A DLL in the emulator: x87 at 53 bits, nearest, as Windows starts a thread."""

    def __init__(s, name):
        p = pefile.PE(fetch(name))
        image = p.get_memory_mapped_image()
        s.base = p.OPTIONAL_HEADER.ImageBase
        u = s.u = Uc(UC_ARCH_X86, UC_MODE_32)
        u.mem_map(s.base, (len(image) + 0xFFFF) & ~0xFFFF)
        u.mem_write(s.base, bytes(image))
        u.mem_map(0x60000000, 0x4000000)
        u.mem_write(0x60000000, b"\xf4" * 16)
        s.heap = 0x61000000
        for e in p.DIRECTORY_ENTRY_IMPORT:
            for i in e.imports:
                s.bind(i.address, (i.name or b"").decode())

    def bind(s, slot, name):
        at = s.alloc(64)
        if name == "_ftol2_sse":  # fisttp dword [esp]; pop eax
            code = b"\x83\xec\x08\xdb\x0c\x24\x58\x83\xc4\x04\xc3"
        elif name == "malloc":
            code = b"\x90\xc3"
            s.on(
                at,
                lambda u: u.reg_write(
                    UC_X86_REG_EAX, s.alloc(s.words(u.reg_read(UC_X86_REG_ESP) + 4)[0])
                ),
            )
        elif name in MATH:
            fn, n, on_x87 = MATH[name]
            m = s.alloc(32)
            pop = b"\xdd\x1d" if on_x87 else b"\xdd\x44\x24\x04\xdd\x1d"
            code = b"".join(pop + struct.pack("<I", m + 8 * i) for i in range(n))
            s.on(at + len(code), lambda u, m=m, n=n, fn=fn: s.compute(m, n, fn))
            code += b"\x90\xdd\x05" + struct.pack("<I", m + 24) + b"\xc3"
        else:
            code = b"\xc3"
        s.u.mem_write(at, code)
        s.u.mem_write(slot, struct.pack("<I", at))

    def compute(s, m, n, fn):
        a = struct.unpack(f"<{n}d", s.u.mem_read(m, 8 * n))
        s.u.mem_write(m + 24, struct.pack("<d", fn(*a[::-1])))

    def on(s, at, fn):
        s.u.hook_add(UC_HOOK_CODE, lambda u, _a, _n, _d: fn(u), begin=at, end=at)

    def alloc(s, n):
        a = s.heap
        s.heap += (n + 63) & ~31
        return a

    def words(s, a, n=1, f="I"):
        return struct.unpack(f"<{n}{f}", s.u.mem_read(a, 4 * n))

    def call(s, rva, ecx=0, edx=0, args=()):
        args = [
            struct.unpack("<I", struct.pack("<f", a))[0]
            if isinstance(a, float)
            else a & 0xFFFFFFFF
            for a in args
        ]
        sp = 0x60F00000 - 4 * len(args) - 4
        s.u.mem_write(sp, struct.pack(f"<{len(args) + 1}I", 0x60000000, *args))
        for r, v in (
            (UC_X86_REG_ESP, sp),
            (UC_X86_REG_ECX, ecx & 0xFFFFFFFF),
            (UC_X86_REG_EDX, edx),
            (UC_X86_REG_FPCW, 0x27F),
            (UC_X86_REG_FPTAG, 0xFFFF),
        ):
            s.u.reg_write(r, v)
        s.u.emu_start(s.base + rva, 0x60000000)
        return s.u.reg_read(UC_X86_REG_EAX)


def amplitudes(d):
    """Factor of 65535 for each level -10000..0 of SetVolume."""
    return [d.call(0x3372E, x) for x in range(-10000, 1)]


def resample(d, pcm, channels, frequency, rate, frames, restart=None):
    """The voice's rate converter in blocks of 10 ms, as CSWVoice calls it: ratio = device rate / frequency. `pcm` is long enough.
    restart: after so many output frames the buffer is stopped, put to its first frame and played again. That moves only the place where frames are
    read (CSWVoice::Stop 0x63bd0, SetPosition 0x63b89, Start 0x2ec80; CAudioSRC::Reset is the empty 0x2e5c0): the converter keeps its last frames."""
    ratio = struct.unpack("<f", struct.pack("<f", rate / frequency))[0]
    step = struct.unpack("<f", struct.pack("<f", 1.0 / ratio))[0]
    block = rate // 100
    src = d.alloc(2 * len(pcm) + 64)
    d.u.mem_write(src, struct.pack(f"<{len(pcm)}h", *pcm))
    history, out, p = d.alloc(256), d.alloc(4 * channels * block), d.alloc(64)
    d.u.mem_write(history, bytes(256))
    phase, index, at, result = 0.0, 0, 0, []
    for done in range(0, frames, block):
        if done == restart:
            at = 0
        way = struct.unpack("<f", struct.pack("<f", step * block))[0]
        need = int(way + phase + index) + 1  # CalcInputFrames 0x65190
        d.u.mem_write(
            p,
            struct.pack(
                "<3I2f5i",
                src + 2 * channels * at,
                out,
                history,
                phase,
                step,
                0,
                need * channels,
                block * channels,
                channels,
                index * channels,
            ),
        )
        d.call(0x32A50 if channels == 1 else 0x68130, args=(p,))
        phase = d.words(p + 0xC, 1, "f")[0]
        index = d.words(p + 0x24, 1, "i")[0] // channels
        at += need
        result += d.words(out, block * channels, "f")
    return result[: frames * channels]


def reverb(d, rate, pcm):
    """(integer coefficients, delays, output) with the parameters of FR3AddOns."""
    v, buf = d.alloc(0x94), d.alloc(0x14008)
    d.u.mem_write(buf, bytes(0x14008))
    d.call(0x11110, ecx=v, args=(float(rate),))
    d.call(0x11260, ecx=v, args=(-1.0, -8.0, 1500.0, 0.3))
    k = [
        d.words(v + o, 1, "i")[0]
        for o in (0x10, 0x18, 0x38, *range(0x40, 0x90, 8), 0x1C, 0x20, 0x24, 0x28)
    ] + list(d.words(v + 0x2C, 2, "i"))
    a = d.alloc(2 * len(pcm))
    d.u.mem_write(a, struct.pack(f"<{len(pcm)}h", *pcm))
    for i in range(0, len(pcm), 1000):  # in place, in pieces
        n = min(1000, len(pcm) - i)
        d.call(0x11790, ecx=n, edx=a + 2 * i, args=(a + 2 * i, v, buf))
    return k, struct.unpack(f"<{len(pcm)}h", d.u.mem_read(a, 2 * len(pcm)))


if __name__ == "__main__":
    R = random.Random(3)
    ds, fx = Dll("dsound.dll"), Dll("dsdmo.dll")
    out = {"amplitude": ("i", amplitudes(ds))}
    for name, src, mask in (("mono", 1, 4), ("stereo", 2, 3)):
        m = ds.alloc(16)
        assert ds.call(0x71613, src, 2, (mask, 3, m)) == 0
        print("matrix", name, ds.words(m, 2 * src, "f"))
    pcm = [int(20000 * math.sin(i / 9) + R.randrange(-9000, 9000)) for i in range(9000)]
    out["pcm"] = ("i", pcm)
    for ch, freq, rate in (
        (1, 22050, 48000),
        (1, 48000, 48000),
        (1, 31234, 44100),
        (1, 50000, 44100),
        (1, 120, 48000),
        (2, 44100, 48000),
        (2, 60000, 48000),
    ):
        out[f"src {ch} {freq} {rate}"] = (
            "f",
            resample(ds, pcm, ch, freq, rate, 1920 if ch == 1 else 1440),
        )
    for ch, freq, rate in ((1, 22050, 48000), (1, 50000, 48000), (2, 44100, 48000)):
        out[f"again {ch} {freq} {rate}"] = (
            "f",
            resample(ds, pcm, ch, freq, rate, 1440, restart=960),
        )
    noise = [R.randrange(-32768, 32768) if i < 2500 else 0 for i in range(5000)]
    out["noise"] = ("i", noise)
    for rate in (22050, 27000, 32000, 41000, 44100, 48000):
        k, y = reverb(fx, rate, noise)
        out[f"coefficients {rate}"] = ("i", k)
        out[f"reverb {rate}"] = ("i", y)
        print("reverb", rate, k)
    if len(sys.argv) > 1:
        with open(sys.argv[1], "wb") as f:
            for name, (kind, v) in out.items():
                f.write(struct.pack("<B", len(name)) + name.encode() + kind.encode())
                f.write(struct.pack(f"<I{len(v)}{kind}", len(v), *v))
    print({k: (t, len(v)) for k, (t, v) in out.items()})
