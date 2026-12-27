#!/usr/bin/env python3
"""Test vectors of the two-player catch-up 0x511fc0 (leader / loser power adjustment), run by the original code on artifacts/reference/snap_race0.
usage: ~/.local/share/fr3-tools/venv/bin/python multiplayer_catchup.py"""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def f(a):
    return struct.unpack("<f", e.r(a, 4))[0]


def w(a, *v):
    return e.u.mem_write(
        a, b"".join(struct.pack("<f" if isinstance(x, float) else "<I", x) for x in v)
    )


gf = u(0x5917B4)
d = u(u(0x592278) + 4)
models = []
n = u(u(0x594AF0) + 0x10)
while n:
    models.append(n + 0x20)
    n = u(n + 0x10)
ent = [u(u(m) + 0xC) for m in models[:2]]  # car entities of two cars
w(gf + 0xB90, 3)
w(d + 0x1B4, *ent)
data = [u(x + 4) for x in ent]
print(
    "leader %.9g loser %.9g min %.9g max %.9g track length %.9g"
    % (f(d + 0x1A4), f(d + 0x1A8), f(d + 0x1AC), f(d + 0x1B0), f(u(0x8F9E30) + 0x48))
)
print("p1 laps, p2 laps -> model+0x78 of p1, p2 (hex)")
L = f(u(0x8F9E30) + 0x48)
for a, b in (
    (0.0, 0.0),
    (0.5, 0.5),
    (0.5, 0.5 - 39 / L),
    (0.5, 0.5 - 41 / L),
    (0.5, 0.5 - 70 / L),
    (0.5 - 70 / L, 0.5),
    (0.5, 0.5 - 100 / L),
    (0.5, 0.5 - 400 / L),
    (1.02, 0.99),
    (0.99, 1.02),
):
    for x, v in zip(data, (a, b), strict=False):
        w(x + 0x64, float(v))
        w(u(x + 0xC0) + 0x78, 9.0)
    e.call(0x511FC0)
    r = [f(u(x + 0xC0) + 0x78) for x in data]
    print(
        f"{f(data[0] + 0x64):.9g} {f(data[1] + 0x64):.9g} -> {r[0]:.9g} {r[1]:.9g}   ",
        *(struct.pack("<f", x)[::-1].hex() for x in r),
    )
