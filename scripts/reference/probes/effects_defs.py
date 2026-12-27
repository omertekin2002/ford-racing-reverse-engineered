#!/usr/bin/env python3
"""Particle effect definitions as the ORIGINAL parsed them (table 0x899330, 0xf8 bytes each, count 0x590648) and
the texture slots, read from a race snapshot.   effects_defs.py [SNAPSHOT]     run with the fr3-tools venv python"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

e = Emu(sys.argv[1] if len(sys.argv) > 1 else R + "/artifacts/reference/snap_race0")


def s(a, n=64):
    return e.r(a, n).split(b"\0")[0].decode("latin1")


AN = "NONE LINEAR_UP LINEAR_DOWN SQUARE_UP_ACC SQUARE_UP_DEC SQUARE_DOWN SQUARE_UP_DOWN_20 SQUARE_UP_20 SIN SIN_HS SIN_RAMP_SUSTAIN".split()
print("slots", {i: s(0x8989A0 + i * 0x44) for i in range(e.ru32(0x58FEE4))})
for i in range(e.ru32(0x590648)):
    a = 0x899330 + i * 0xF8
    f = e.rf32(a, 62)
    u = e.ru32(a, 62)
    b = e.r(a, 0xF8)
    nsz, ncol, nlife = u[0xE4 // 4], u[0xE8 // 4], u[0xEC // 4]
    print(
        i,
        s(a, 64),
        "raw",
        " ".join(f"{k * 4:x}={u[k]:08x}({f[k]:.6g})" for k in range(16, 62) if u[k]),
    )
print(
    "pool free",
    e.ru32(0x89C4A0),
    "enabled",
    e.ru32(0x58FEEC),
    "handler table",
    [hex(x) for x in e.ru32(0x89C474, 11)],
)
