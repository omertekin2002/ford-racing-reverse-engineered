#!/usr/bin/env python3
"""List the obstacle entities (kind 10), the material database and body records of a snapshot."""

import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from collision_dump import F
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

e = Emu(sys.argv[1] if len(sys.argv) > 1 else R + "/artifacts/reference/snap_race0")


def s(a):
    return e.r(a, 32).split(b"\0")[0].decode("latin1")


n = e.ru32(e.ru32(0x594D40) + 0x10)
print("materials")
while n:
    m = n + 0x20
    print(
        " ",
        s(m),
        "b14",
        e.r(m + 0x14, 1)[0],
        "b15",
        e.r(m + 0x15, 1)[0],
        "massmul",
        e.rf32(m + 0x18),
        "sound",
        hex(e.ru32(m + 0x1C)),
        hex(e.ru32(m + 0x20)),
        "rgba",
        tuple(e.r(m + 0x24, 4)),
    )
    n = e.ru32(n + 0x10)
n = e.ru32(e.ru32(0x594C78) + 0x10)
print("bodies")
while n:
    b = n + 0x20
    sp = []
    q = e.ru32(b + 0x28)
    while q:
        sp.append(F(e.rf32(q, 5)))
        q = e.ru32(q + 0x14)
    ms = []
    q = e.ru32(b + 0x20)
    while q:
        ms.append(f"{e.ru32(q)}:" + F(e.rf32(q + 4, 5)))
        q = e.ru32(q + 0x18)
    print(" ", s(b + 1), "mass*", e.rf32(b + 0x48), "spheres", sp[:6], "masses", ms[:8])
    n = e.ru32(n + 0x10)
