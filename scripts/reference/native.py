#!/usr/bin/env python3
"""trace.py's Sim without the emulator: the original's functions run on a snapshot as machine code of this processor, about 50 times faster than in Unicorn, and with
the x87 of a real processor (sines of tiny angles, logarithms) as in the running game.

  from native import Native            # run with ~/.local/share/fr3-tools/venv/bin/python
  s = Native(SNAPSHOT, index=13);  s.tick();  s.cars() ..;  s.call(0x5284d0, stack=[..])    as trace.Sim; s.e is s
  s.watch(ADDR, KIND, places=False)    log each call of a function: s.seen() -> [(kind, eax, edx, ebx, [esp + 4], 12 bytes at edx, 12 bytes at ebx)] since the last time
  s.ret(ADDR, value=None)              the function returns at once
SNAPSHOT is a directory of navigate.py. Its pages are mapped at their own addresses into a small 32-bit process (native.c, compiled on first use), private: the files are
never changed. The process has no Windows behind it: what makes a system call stops with an error. Nothing is drawn."""

import atexit
import json
import os
import struct
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from emu import R  # noqa: E402
from navigate import View  # noqa: E402

BUILD = os.path.join(tempfile.gettempdir(), f"fr3-native-{os.getuid()}")
FLAGS = "-m32 -O1 -nostdlib -static -fno-pic -no-pie -fno-stack-protector -fno-asynchronous-unwind-tables -mgeneral-regs-only -Wl,--build-id=none -Wl,-Ttext-segment=0xe8000000"
HEAP, STACK = 0xE0000000, 0xE1FF0000


def far(distance):
    return struct.pack("<I", distance & 0xFFFFFFFF)


def program():
    source = HERE + "/native.c"
    out = f"{BUILD}/native-{int(os.path.getmtime(source))}"
    if not os.path.exists(out):
        os.makedirs(BUILD, exist_ok=True)
        subprocess.run(["gcc", *FLAGS.split(), "-o", f"{out}.{os.getpid()}", source], check=True)
        os.replace(f"{out}.{os.getpid()}", out)
    return out


class Native(View):
    def __init__(s, snapshot, index=None, fpcw=0x1E7F):
        s.e, s.fpcw, s.n, s.failed = s, fpcw, 0, None
        maps = [(a, n) for a, n, _ in json.load(open(snapshot + "/index.json"))]
        s.p = subprocess.Popen([program(), os.path.abspath(snapshot)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        atexit.register(s.close)
        s.p.stdin.write(struct.pack("<II", s._teb(snapshot, maps), len(maps)) + b"".join(struct.pack("<II", *m) for m in maps))
        hello = s._read(8)
        s.logger, s.shared = struct.unpack("<II", hello)
        s.mem = open(f"/proc/{s.p.pid}/mem", "r+b", 0)
        s.heap, s.done = HEAP, 0
        # as in trace.Sim: a silent announcer, no log files; an assertion stops
        for a in (0x475C80, 0x475D40, 0x475D60):
            s.ret(a, 0)
        for a in (0x40A4E0, 0x40A860):
            s.ret(a)
        s.wr(0x40A640, b"\xcc")
        if index:
            s.wr(0x592C10, struct.pack("<I", index))
        s.index = s._u(0x592C10)

    def _read(s, n):
        d = b""
        while len(d) < n:
            more = s.p.stdout.read(n - len(d))
            if not more:
                raise RuntimeError(f"the process ended with {s.p.wait()}")
            d += more
        return d

    @staticmethod
    def _teb(snapshot, maps):
        """The thread block of the game's main thread, found by its self pointer and stack (trace.make_emu)."""

        def page(a, n):
            for b, m in maps:
                if b <= a < b + m:
                    with open(f"{snapshot}/{b:08x}", "rb") as f:
                        f.seek(a - b)
                        return f.read(n)
            raise ValueError(hex(a))

        esp, teb = struct.unpack("<I", page(0x8FDC28, 4))[0], 0
        for a, n in maps:
            if 0x7F000000 <= a < 0x80000000 and n < 0x200000:
                b = page(a, n)
                for o in range(0, n, 0x1000):
                    if struct.unpack_from("<I", b, o + 0x18)[0] == a + o:
                        hi, lo = struct.unpack_from("<II", b, o + 4)
                        if lo <= esp < hi or not teb:
                            teb = a + o
        return teb

    def close(s):
        if s.p:
            s.p.kill()
            s.p.wait()
            s.p = None

    # ---- memory
    def rd(s, a, n):
        s.mem.seek(a)
        d = s.mem.read(n)
        if len(d) != n:
            raise OSError(f"read {a:#x}")
        return d

    def wr(s, a, d):
        s.mem.seek(a)
        s.mem.write(bytes(d))

    r, w = rd, wr

    def ru32(s, a, n=1):
        v = struct.unpack(f"<{n}I", s.rd(a, 4 * n))
        return v[0] if n == 1 else v

    def wu32(s, a, *v):
        s.wr(a, struct.pack(f"<{len(v)}I", *(x & 0xFFFFFFFF for x in v)))

    def alloc(s, n):
        a = s.heap
        s.heap += (n + 31) & ~15
        return a

    def scratch(s, n):
        s._q = getattr(s, "_q", 0) or s.alloc(256)
        return s._q

    # ---- code
    def ret(s, a, value=None):
        s.wr(a, b"\xc3" if value is None else b"\xb8" + struct.pack("<I", value) + b"\xc3")

    def watch(s, a, kind, places=False):
        from capstone import CS_ARCH_X86, CS_MODE_32, Cs

        # pushal; pushfl; push esp; push kind; call logger; add esp, 8; popfl; popal
        c, size = s.alloc(96), 0
        code = b"\x60\x9c\x54\x68" + struct.pack("<I", kind | 0x100 * places)
        code += b"\xe8" + far(s.logger - (c + len(code) + 5)) + b"\x83\xc4\x08\x9d\x61"
        for i in Cs(CS_ARCH_X86, CS_MODE_32).disasm(s.rd(a, 32), a):
            if i.mnemonic == "call" and i.size == 5:  # goes to the same place from its new one
                code += b"\xe8" + far(int(i.op_str, 16) - (c + len(code) + 5))
            elif i.mnemonic[0] == "j" or i.mnemonic in ("call", "ret"):
                raise ValueError(f"no room for a hook at {a:#x}")
            else:
                code += i.bytes
            size += i.size
            if size >= 5:
                break
        code += b"\xe9" + far(a + size - (c + len(code) + 5))
        s.wr(c, code)
        s.wr(a, b"\xe9" + far(c - (a + 5)))

    def seen(s):
        n = s._u(s.shared)
        out = []
        for i in range(s.done, n):
            d = s.rd(s.shared + 4 + 44 * (i % 65536), 44)
            out.append((*struct.unpack("<5I", d[:20]), d[20:32], d[32:44]))
        s.done = n
        return out

    def call(s, fn, eax=0, edx=0, ebx=0, ecx=0, stack=(), max_insn=0):
        sp = STACK - 4 * len(stack)
        if stack:
            s.wu32(sp, *stack)
        s.p.stdin.write(struct.pack("<7I", *(v & 0xFFFFFFFF for v in (fn, eax, edx, ebx, ecx, s.fpcw, sp))))
        a = s._read(44)
        error, eax, edx, ebx, ecx, eip, address, esp, m, x = struct.unpack("<8IQH2x", a)
        if error:
            if error == 5 and eip == 0x40A641:
                t = s.rd(s._u(esp + 4), 200).split(b"\0")[0].decode("latin1")
                raise RuntimeError(f"the exe asserts: {t!r}")
            try:
                words = struct.unpack("<400I", s.rd(esp, 1600))
            except OSError:
                words = ()  # the stack pointer is lost
            trail = " ".join(f"{v:x}" for v in words if 0x401000 <= v < 0x542000 and s.rd(v - 5, 1) == b"\xe8")
            raise RuntimeError(f"signal {error} at {eip:#x}, address {address:#x}; exe addresses on the stack: {trail}")
        e = (x & 0x7FFF) - 16383 - 63
        return R(eax, edx, ebx, ecx, (-1 if x & 0x8000 else 1) * m * 2.0**e if m and abs(e) < 1000 else 0.0)

    def tick(s, n=1):
        for _ in range(n):
            s.wu32(0x592C10, s.index)
            try:
                s.call(0x49A6A0, 0, 1)
            except RuntimeError as x:
                raise RuntimeError(f"tick {s.n}: {x}") from None
            s.n += 1

    def handover(s):
        for c in s.cars():
            if s._u(c[2] + 0x11C) == 5:
                s.call(0x4E6270, s._u(c[1] + 0xC))
