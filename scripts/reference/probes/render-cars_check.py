#!/usr/bin/env python3
"""Checks behind docs/original/render-cars.md (second pass). Emulator parts: tools venv python, race snapshot.
render-cars_check.py bytes          opacity and colour bytes are truncated (0x5336da), not rounded
render-cars_check.py blob           force shadow index -1 on every car: device calls of the static SHADOW blob
render-cars_check.py live N OUTDIR  original game: LOD/shadow index of 6 cars in line, then full braking (glow, lamp fade), screenshots"""

import sys
import os
import struct
import importlib

H = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [H, H + "/.."]


def bytes_():
    T = importlib.import_module("render-cars_trace")
    e = T.Emu(T.SNAP)
    o = e.ru32(0x8F4680)
    for v in (0.1, 0.2, 0.5, 0.99, 0.999):
        e.wf32(0x8F47B4, v)
        e.call(0x5152F0, eax=0)
        print("opacity", v, "->", e.r(o + 0x72, 1)[0], "(exact %.3f)" % (255 * v))
    p = e.alloc(64)
    for op in (0.499, 0.994):
        e.wu32(p, 0xFFFF000A, 0, 0, 0, 0xFF646464, 0x28C8C8C8)
        e.wf32(0x7BA4D4, op)
        e.call(0x441020, eax=p)
        print("specular c8 at", op, "->", hex(e.ru32(0x7BA4B4)))


def blob():
    T = importlib.import_module("render-cars_trace")
    t = T.Tracer()
    e = t.e
    T.externals(t)
    e.wu32(0x81F608, 0)
    T.mark(t, 0x45A8E0, "45a8e0")

    def off(u, a, s, _):
        for i in range(e.ru32(0x8F6E5C)):
            e.wu32(0x8F4680 + 0x13C * i + 0x128, 0xFFFFFFFF)

    e.u.hook_add(T.UC_HOOK_CODE, off, begin=0x51AC50, end=0x51AC50)
    try:
        e.call(0x51A750, max_insn=400_000_000)
    except Exception as x:
        print("stopped", x)
    i = [k for k, x in enumerate(t.log) if x[:2] == (">>", "45a8e0")]
    T.show(t.log, i[0], i[-1] + 14)
    for i in range(e.ru32(0x8F6E5C)):
        o = e.ru32(0x8F4680 + 0x13C * i)
        print(
            i,
            "box",
            e.rf32(e.call(0x43F2C0, eax=e.ru32(o + 4)).eax, 6),
            "strength",
            e.call(0x4666E0, eax=o).st0,
        )


def live(N, out):
    from navigate import Game

    with Game(int(N)) as g:
        g.unlock_all()
        g.race("JAPBF", car="ESCAPE", laps=2, ai=5)
        g.wait_go()
        g.handover()
        cs = g.cars()
        c = cs[0]
        d = g._u(g._u(0x8F4680 + 8) + 4)
        st = 0x8ECF88 + 0x31C * struct.unpack("<h", g.rd(d + 0x10, 2))[0]
        g.place(c, 0.12)
        for k, q in enumerate(cs[1:]):
            g.place(q, 0.12 + 0.0035 * (k + 1), (-3, 0, 3, -3, 3)[k])
        for _ in range(12):
            g.controls(c)
            g.step(3)
        for i in range(g._u(0x8F6E5C)):
            s = 0x8F4680 + 0x13C * i
            o = g._u(s)
            f = g._u(o + 0x70)
            print(
                i,
                "z %.1f" % g._f(o + 0x58),
                "LOD",
                f >> 10 & 63 if f & 0x200 else 0,
                "shadow",
                struct.unpack("<i", g.rd(s + 0x128, 4))[0],
            )
        g.shot(out + "/line.png")
        g.place(c, 0.12, 0, 35.0)
        m = 0
        for k in range(40):
            g.controls(c, 0, 1.0)
            g.step(1)
            m = max(m, *map(abs, g._f(st + 0x280, 4)))
            if k == 10:
                g.shot(out + "/brake.png")
        print("largest disc glow", m, "lamp fade", g._f(d + 0x224))
        for _k in range(8):
            g.controls(c)
            g.step(1)
            print("released", g._f(d + 0x224))


if __name__ == "__main__":
    a = sys.argv[1:] or ["bytes"]
    {"bytes": bytes_, "blob": blob, "live": live}[a[0]](*a[1:])
