#!/usr/bin/env python3
"""Liveries the original gives the rivals of a race file (0x526fa0 -> 0x4dd120) for a given game RNG seed. Run with the fr3-tools python.
content-inventory_liveries.py [SEED ...]"""

import sys
import os
import re
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.dirname(os.path.abspath(__file__))

e = Emu(R + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)
G = R + "/../../../game/DATA/ASCII/GAMEPLAY/"


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


LIV = "- A A1 A2 B B1 B2 C C1 C2 DEFAULT D1 D2".split()
e.save()


def run(f, seed):
    e.restore()
    race = e.alloc(0x60)
    e.w(race, bytes(0x60))
    e.w(0x592620, struct.pack("<I", seed))
    names = []
    for q in re.sub("//.*", "", open(G + f + ".DAT", encoding="latin1").read()).split(
        ":PARTICIPANT"
    )[1:]:
        car = re.search(r":CAR (\S+)", q)[1]
        pl = "PLAYER" in re.search(r":CONTROL (\S+)", q)[1]
        s = e.alloc(64)
        e.w(s, car.encode() + b"\0")
        rec = e.call(0x51F620, eax=s).eax
        p = e.alloc(0x6C)
        e.w(
            p, bytes(0x6C)
        )  # the record 0x525ca0 makes (its sprintf does not run in the emulator)
        e.wu32(p + 0x44, 0 if pl else -1, 5 if pl else 1, u(rec + 0x60) if pl else 0)
        e.wu32(p + 0x64, rec, u(race + 0x44))
        e.wu32(race + 0x44, p)
        if pl:
            e.wu32(race + 0x20, u(race + 0x20) + 1)
        names.append((car, p))
    e.call(0x526FA0, eax=race)
    return " ".join(f"{c}:{LIV[u(p + 0x4C)]}" for c, p in names)


for s in map(int, sys.argv[1:] or ("1", "12345")):
    for f in ("QRACE_1", "QRACE_4", "QRACE_6", "TRACK_3", "OPEN_3"):
        print(s, f, run(f, s))
