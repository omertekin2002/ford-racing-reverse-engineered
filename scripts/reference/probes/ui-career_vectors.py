#!/usr/bin/env python3
"""3D poses of REWARDS and TROPHIES (4c1de0, 4c77f0) and difficulty/ordinal helpers, from the original code (needs snap_race0).
usage: ~/.local/share/fr3-tools/venv/bin/python ui-career_vectors.py"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)
box = e.alloc(64)
e.hook(0x43D660, lambda e: 7)
e.hook(0x43E360, lambda e: box)


def run(fn, bb, name=b"X\0", tokens=0):
    v = e.alloc(0x180)
    e.w(v, b"\0" * 0x180)
    e.w(v + 0x48, name)
    e.wf32(box, *bb)
    e.wu32(0x8DABD8, v)
    e.wu32(0x591FF8, tokens)
    e.call(fn, eax=v)

    def f(o, n=3):
        return [
            round(x, 5) for x in ((e.rf32(v + o, n),) if n == 1 else e.rf32(v + o, n))
        ]

    return dict(
        objpos=f(0x18),
        objrot=f(0x24),
        campos=f(0x30),
        camrot=f(0x3C),
        pitch=f(0x174, 1),
        yaw=f(0x178, 1),
        centre=e.ru32(v + 0x17C),
    )


B = [
    (-1, 1, 0, 1, -1, 1),
    (-1, 1, 0, 3, -0.5, 0.5),
    (-4, 4, 0, 1, -0.5, 0.5),
    (-1, 1, 0, 1, -3, 3),
    (-1, 1, -1, 1, -1, 1),
]
for b in B:
    print("REWRD 4c1de0", b, run(0x4C1DE0, b))
for b in B:
    print("TROPH 4c77f0", b, run(0x4C77F0, b))
print("TROPH token", run(0x4C77F0, B[4], tokens=1))
print("TROPH CMP_GT", run(0x4C77F0, B[1], b"CMP_GT\0"))
