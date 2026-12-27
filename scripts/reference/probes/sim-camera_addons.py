#!/usr/bin/env python3
"""Vectors of FR3AddOns' own code for pictures between two ticks (P:2d20) and the free camera (P:b6d0, P:1b50, P:1ee0), one line of hex words each.
PY sim-camera_addons.py SNAPSHOT OUT    (P: addresses of the DLL at 0x10000000, see addons-plugin.md)

between  from[16] to[16] f wait | out[16]
keys     dt mask dx dy | on hidden frozen fov | matrix[16] of the picture that follows (the game's camera while it is off)
         The first line of a flight is  camera  m[16].  mask: bits in the order of `Keys` in camera/free.rs,
         then 1 << 17 = no race is loaded."""

import math
import random
import struct
import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu  # noqa: E402

FREQ = 10_000_000


def f(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def axes(rng, near=None, turn=0.05):
    a = [rng.uniform(-math.pi, math.pi), rng.uniform(-1.2, 1.2), rng.uniform(-0.5, 0.5)]
    p = [rng.uniform(-2000, 2000), rng.uniform(-20, 60), rng.uniform(-2000, 2000)]
    if near:
        a = [x + rng.uniform(-turn, turn) for x in near[0]]
        p = [x + rng.uniform(-1.6, 1.6) for x in near[1]]
    (sy, sp, sr), (cy, cp, cr) = map(math.sin, a), map(math.cos, a)
    fwd = [sy * cp, sp, cy * cp]
    r0, u0 = [cy, 0, -sy], [-sy * sp, cp, -cy * sp]
    r = [cr * x + sr * y for x, y in zip(r0, u0, strict=True)]
    u = [cr * y - sr * x for x, y in zip(r0, u0, strict=True)]
    return (a, p), [*r, 0.0, *u, 0.0, *fwd, 0.0, *p, 1.0]


class Plugin:
    def __init__(s, snap):
        s.e = e = Emu(snap)
        s.D = (0x4AB480 + 5 + e.ru32(0x4AB481)) % 2**32 - 0x100014D0
        s.now = 10**9
        s.held = set()
        s.cursor = [0, 0]
        s.mouse = [0, 0]
        e.wu32(
            s.P(0x10046198), e.ru32(s.P(0x10046198)) | 0x20
        )  # no AVX in the emulator
        s.imports()

    def P(s, a):
        return a + s.D

    def there(s, a):
        """The plugin names places of another build of the game (P:8230)."""
        return s.e.call(s.P(0x10008230), stack=[a]).eax

    def imports(s):
        """Stand-ins for the Windows functions that the free camera calls, found by their places in the import table."""
        e = s.e
        base = s.P(0x10000000)
        pe = base + e.ru32(base + 0x3C)
        d = base + e.ru32(pe + 0x80)
        slots = {}
        while e.ru32(d + 12):
            names, at = e.ru32(d) or e.ru32(d + 16), e.ru32(d + 16)
            i = 0
            while v := e.ru32(base + names + 4 * i):
                if v < 0x80000000:
                    slots[e.r(base + v + 2, 40).split(b"\0")[0].decode()] = (
                        base + at + 4 * i
                    )
                i += 1
            d += 20

        def arg(i):
            return e.ru32(e.reg("esp") + 4 + 4 * i)

        def quad(v):
            e.w(arg(0), struct.pack("<q", v))
            return 1

        def cursor(_):
            e.w(arg(0), struct.pack("<2i", *s.cursor))
            return 1

        def rect(_):
            e.w(arg(1), struct.pack("<4i", 0, 0, 640, 480))
            return 1

        def move(_):
            return s.set_cursor(arg(0), arg(1))

        window = 0x12345
        s.window = window
        for name, n, fn in (
            ("GetForegroundWindow", 0, lambda _: window),
            ("QueryPerformanceCounter", 1, lambda _: quad(s.now)),
            ("QueryPerformanceFrequency", 1, lambda _: quad(FREQ)),
            ("GetClientRect", 2, rect),
            ("ClientToScreen", 2, lambda _: 1),
            ("GetCursorPos", 1, cursor),
            ("SetCursorPos", 2, move),
            ("ClipCursor", 1, lambda _: 1),
            ("ShowCursor", 1, lambda _: 0 if arg(0) else -1),
            ("MapWindowPoints", 4, lambda _: 1),
            (
                "MapVirtualKeyA",
                2,
                lambda _: arg(0) & 0x7F,
            ),  # the "scan code" is the key's own number
        ):
            a = e.alloc(16)
            e.w(a, b"\xc3" * 16)
            e.wu32(slots[name], a)
            e.hook(a, fn, 4 * n)
        e.hook(s.P(0x10003450), lambda _: None)  # log
        e.hook(s.P(0x100099D0), lambda _: 1)  # change of the game's far plane
        e.wu32(s.there(0x5ABB50), window)
        for a in (0x4F9140, 0x4F9150):  # stop and start of the time
            e.hook(s.there(a), lambda _: None)

    def set_cursor(s, x, y):
        s.cursor = [x, y]
        return 1


KEYS = "F10 F11 F9 F7 PAGEUP PAGEDOWN Z C X W S A D Q E SHIFT ALT".split()


def main():
    snap, out = sys.argv[1:3]
    p = Plugin(snap)
    e, P = p.e, p.P
    lines = []
    rng = random.Random(5)
    a, b, c = (e.alloc(64) for _ in range(3))
    for i in range(400):
        near, m = axes(rng)
        _, n = axes(rng, near, (0.05, 0.6, 0.45)[i % 3])
        if i % 7 == 3:
            n[12] = m[12] + 2.47 + 0.01 * (i % 5)
        if i % 50 == 9:
            n = list(m)
        wait = (82, 165, 132, 180, 499)[i % 5]
        part = rng.random() if i % 9 else (i // 9) % 2
        e.wf32(a, *m)
        e.wf32(b, *n)
        e.w(P(0x100C7F90), struct.pack("<q", wait * FREQ // 10000))
        e.w(P(0x100C7F98), struct.pack("<q", FREQ))
        e.w(c, e.r(b, 64))
        e.call(P(0x10002D20), stack=[c, a, b, e.f(part)])
        w = [*e.ru32(a, 16), *e.ru32(b, 16), f(part), wait, *e.ru32(c, 16)]
        lines.append("between " + " ".join(f"{x:x}" for x in w))

    # the free camera: state of the keyboard at [8b3050] of the game, one byte a scan code, 0x80 = down
    board, view = p.there(0x8B3050), p.there(0x8F3640)
    code = {k: e.ru32(P(v)) for k, v in dict(F10=0x100C95D0, F11=0x100C95D4, F9=0x100C95D8, F7=0x100C95DC, PAGEUP=0x100C95E0, PAGEDOWN=0x100C95E4,
            Z=0x100C95E8, C=0x100C95EC, X=0x100C95F0).items()}  # fmt: skip
    code.update({k: ord(k) for k in "WSADQE"}, SHIFT=0x10, ALT=0x12)
    lines.append(f"# keys {code}")
    race = e.ru32(p.there(0x592270))
    assert race
    for flight in range(9):
        e.w(P(0x100C95B4), bytes(24))
        e.w(P(0x100C9AB8), bytes(256))
        e.wf32(P(0x100C960C), 90.0)
        e.w(P(0x100C9640), struct.pack("<q", p.now))
        _, m = axes(rng)
        if flight % 3 == 1:
            m[0:3] = [-x for x in m[0:3]]
        if flight % 3 == 2:
            m[4:7] = [-x for x in m[4:7]]
        lines.append("camera " + " ".join(f"{f(x):x}" for x in m))
        mask = 0
        for i in range(90):
            if i == 2:
                mask |= 1
            elif i % 4 == 0:
                mask = mask & 1 << 17 | rng.getrandbits(17) & rng.getrandbits(17) & ~3
                if i % 32 == 24:
                    mask |= 2
                if i % 40 == 36:
                    mask |= 1
            mask &= ~8 if flight % 2 else ~0
            if flight > 5 and rng.random() < 0.3:
                mask ^= 1 << 17  # no race is loaded
            e.wu32(p.there(0x592270), 0 if mask >> 17 & 1 else race)
            dt = rng.choice((0.0083, 0.0166, 0.0333, 0.25))
            p.now += round(dt * FREQ)
            dx, dy = (
                (0, 0) if i < 4 else (rng.randrange(-60, 60), rng.randrange(-200, 200))
            )
            p.cursor = [320 + dx, 240 + dy]
            keys = bytearray(256)
            for k, name in enumerate(KEYS):
                if mask >> k & 1:
                    keys[code[name] & 0x7F | (0x80 if name[:4] == "PAGE" else 0)] = 0x80
            e.w(board, bytes(keys))
            e.call(P(0x10001EE0), max_insn=5_000_000)
            e.wf32(view + 0x258, *m)
            r = e.call(P(0x1000B6D0), stack=[view + 0x258]).eax
            w = [f(f32(round(dt * FREQ)) / 1e7), mask, dx & 0xFFFFFFFF, dy & 0xFFFFFFFF, e.ru32(P(0x100C95B4)), e.ru32(P(0x100C95BC)), e.ru32(P(0x100C95C0)),
                 e.ru32(P(0x100C960C)), *e.ru32(r, 16)]  # fmt: skip
            lines.append("keys " + " ".join(f"{x:x}" for x in w))
    with open(out, "w") as t:
        t.write("\n".join(lines) + "\n")
    print(out, len(lines), "lines")


if __name__ == "__main__":
    main()
