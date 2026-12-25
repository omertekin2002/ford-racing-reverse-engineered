#!/usr/bin/env python3
"""Packing of the network car state by the original code: directions 0x42baf0, lengths 0x42bc90, rotation 0x42cdd0, and back (0x42bd00, 0x42ceb0). Emulator python."""

import math
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn.x86_const import UC_X86_REG_ESI

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)
f = e.f
for v in ((1, 0, 0), (0, 0, 1), (0, -1, 0), (30, 0.5, -12), (0.1, 0.2, 0.3)):
    s = [f(x) for x in (*v, 0.0)]
    d = e.call(0x42BAF0, stack=s).eax
    n = e.call(0x42BC90, stack=s + [f(0.0), f(112.0)]).eax & 0xFFFF
    o = e.alloc(16)
    e.u.reg_write(UC_X86_REG_ESI, o)
    e.call(0x42BD00, eax=d, edx=n, stack=[f(0.0), f(112.0)])
    print(
        "vector",
        v,
        "dir %08x len(0..112) %d" % (d, n),
        "->",
        *("%.7g" % x for x in e.rf32(o, 3)),
    )


def rot(y, p, r):  # rows right, up, forward
    cy, sy, cp, sp, cr, sr = (
        math.cos(y),
        math.sin(y),
        math.cos(p),
        math.sin(p),
        math.cos(r),
        math.sin(r),
    )
    return [
        cy * cr + sy * sp * sr,
        cp * sr,
        -sy * cr + cy * sp * sr,
        0,
        -cy * sr + sy * sp * cr,
        cp * cr,
        sy * sr + cy * sp * cr,
        0,
        sy * cp,
        -sp,
        cy * cp,
        0,
        0,
        0,
        0,
        1,
    ]


for a in ((0, 0, 0), (0.5, 0, 0), (0, 0.3, 0), (0, 0, 0.2), (2.5, -0.1, 0.05)):
    m = e.alloc(64)
    e.wf32(m, *rot(*a))
    q = e.call(0x42CDD0, eax=m).eax
    o = e.alloc(64)
    e.call(0x42CEB0, eax=o, edx=q)
    print(
        "yaw pitch roll",
        a,
        "packed %08x = %d %d %d" % (q, q >> 21, q >> 11 & 1023, q & 2047),
        "-> forward",
        *("%.4f" % x for x in e.rf32(o + 32, 3)),
        "up",
        *("%.4f" % x for x in e.rf32(o + 16, 3)),
        "wanted forward",
        *("%.4f" % x for x in rot(*a)[8:11]),
    )
