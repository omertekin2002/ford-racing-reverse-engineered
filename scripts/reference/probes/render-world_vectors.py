#!/usr/bin/env python3
"""Test vectors from the original code: texture transforms (464260), texture frames, view planes (43f470), detail fade.  venv/bin/python render-world_vectors.py"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0")
N = "- WATERFALL WATER ARROWSLEFT ROTOR SURF WAVES WAVES2".split()


def anim(dt, p0, steps):
    e.wu32(0x896C00, 7)
    e.wu32(0x894D34, 0)
    e.wu32(0x894D80, 0)
    e.wu32(0x894D14, 0)
    for i in range(16):
        e.wu32(0x894E40 + 0x98 * i, 0xFFFFFFFF)
    for i in range(7):
        e.wu32(0x896C04 + 0x4C * i, i + 1)
        e.wf32(0x896C08 + 0x4C * i, p0)
    for _ in range(steps):
        e.call(0x464260, eax=1, stack=[e.f(dt)])
    for i in range(7):
        m = e.rf32(0x896C10 + 0x4C * i, 16)
        print(
            f"{N[i + 1]:10} p0 {p0:g} dt {dt:g} step {steps}: phase {e.rf32(0x896C08 + 0x4C * i):.7g}  u=({m[0]:.7g},{m[4]:.7g},{m[8]:.7g}) v=({m[1]:.7g},{m[5]:.7g},{m[9]:.7g})"
        )


anim(0.0166, 0.0, 1)
anim(0.0166, 0.0, 2)
anim(0.0166, 0.0, 31)
anim(0.1, 0.4, 3)
# texture frame: period .25, 3 frames, slot numbers 100..102 written into a table
t = e.alloc(4096)
s = e.alloc(0x200)
e.wu32(s + 0xF8, t)
[e.wu32(t + 4 * i, 1000 + i) for i in range(200)]
a = 0x894E40
e.wu32(0x896C00, 0)
e.wu32(a, 50, s, 3, 0, e.f(0.25), 0, 100, 101, 102, 0xFFFFFFFF)
r = []
for _i in range(9):
    e.call(0x464260, eax=1, stack=[e.f(0.1)])
    r.append(e.ru32(t + 200) - 1000)
print(
    "ANIMATED n=2-like, 3 frames, period .25, dt .1: shown slot after each call (own slot 50, frames 100 101 102):",
    r,
)
