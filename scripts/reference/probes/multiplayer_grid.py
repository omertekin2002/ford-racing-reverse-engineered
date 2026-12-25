#!/usr/bin/env python3
"""Order of the cars after the original's own (unstable) sort 0x5261b0, for one and two humans and 0..5 AI cars added in menu order (human 1, human 2, AI 1 ...).
race_add_participant 0x525ca0 PREPENDS, so the list that is sorted is AI n .. AI 1, human 2, human 1.   Run with the emulator's python."""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def w(a, v):
    return e.u.mem_write(a, struct.pack("<I", v & 0xFFFFFFFF))


w(u(0x5917B4) + 0xB98, 3)
for a, old in (
    (0x53485A, "060fa00fa8"),
    (0x534E31, "0fa90fa107"),
):  # Unicorn has no segment table: skip the library sort's push/pop of ES FS GS
    assert e.r(a, 5).hex() == old, e.r(a, 5).hex()
    e.u.mem_write(a, b"\x90" * 5)
for hum in (1, 2):
    for ai in range(0, 7 - hum):
        rec = e.alloc(0x48)
        w(rec + 0x44, 0)
        names = {}
        head = 0
        k = 0
        for name, ctl in [(f"P{i + 1}", 5) for i in range(hum)] + [
            (f"AI{i + 1}", 1) for i in range(ai)
        ]:
            p = e.alloc(0x6C)
            names[p] = name
            w(p + 0x48, ctl)
            w(p + 0x58, k)
            w(p + 0x68, head)
            head = p
            k += 1
        w(rec + 0x44, head)
        w(rec + 0x28, k)
        e.call(0x5261B0, eax=rec)
        p = u(rec + 0x44)
        o = []
        while p:
            o.append((names[p], u(p + 0x58)))
            p = u(p + 0x68)
        print(
            f"{hum} human(s) + {ai} AI: grid index", " ".join(f"{i}={n}" for n, i in o)
        )
