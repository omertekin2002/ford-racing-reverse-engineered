#!/usr/bin/env python3
"""Loads tracks one after another in the live original as quick races (rewrites QRACE_n.DAT in the instance's own copy) and takes three pictures of each.
content-inventory_races.py INSTANCE OUTDIR TRACK[:CAR],...   (@FILE = race file DATA/ASCII/GAMEPLAY/FILE.DAT)   leaves a race by writing stage 5 (unload + menus) to gameflow +0xba0."""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from fr3ref import Ref

n, out, L = sys.argv[1:4]
L = [
    x
    for x in L.split(",")
    if not os.path.exists(f"{out}/{x.split(':')[0].strip('@')}_2.png")
]
os.makedirs(out, exist_ok=True)
r = Ref(n)
D = r.game + "/DATA/ASCII/GAMEPLAY/"


def put(i, t):
    t, _, car = t.partition(":")
    p = f"{D}QRACE_{i}.DAT"
    os.path.exists(p) and os.remove(p)
    if t[0] == "@":
        open(p, "w").write(open(f"{D}{t[1:]}.DAT", encoding="latin1").read())
        return
    open(p, "w").write(
        f":TRACK {t}\n:GAMEPLAY RACING\n:NUMBER_OF_LAPS 3\n:PARTICIPANT\n\t:PLAYER_INDEX PLAYER_ONE\n\t:CAR {car or 'MUSTANG_GTR'}\n\t:CONTROL PLAYER_ACTIVE\n:END\n"
    )


try:
    while L:
        print("pid", r.start("640x480", wait=14), flush=True)
        born = time.time()
        q = 1
        for _ in range(12):
            g = r.u32(0x5917B4)
            if g and r.u32(g + 0xBA8) == 0x13:
                break
            r.key("Return:.15")
            time.sleep(1.5)
        while L and time.time() - born < 780:
            t = L[0]
            nm = t.split(":")[0].strip("@")
            put(q, t)
            q = q % 6 + 1
            t0 = time.time()
            g = r.u32(0x5917B4)
            r.write(g + 0xB90, struct.pack("<I", 1))
            r.write(g + 0xBA0, struct.pack("<I", 0xE))
            bad = None
            while r.u32(g + 0xC10) != 6:
                time.sleep(0.1)
                if not r.pid() or time.time() - t0 > 45:
                    bad = "no race"
                    break
            if bad:
                print(
                    nm,
                    bad,
                    r.pid(),
                    "state",
                    r.pid() and (r.u32(g + 0xBA0), r.u32(g + 0xC10)),
                    flush=True,
                )
                r.shot(f"{out}/{nm}_bad.png")
                L.pop(0)
                break
            load = time.time() - t0
            time.sleep(1)
            r.shot(f"{out}/{nm}_0.png")
            ln = r.f32(r.u32(0x8F9E30) + 0x48)
            while r.u32(g + 0xC10) == 6 and time.time() - t0 < 60:
                r.key("Return")
                time.sleep(0.2)
            r.shot(f"{out}/{nm}_1.png")
            r.key("Up:5", gap=0)
            r.shot(f"{out}/{nm}_2.png")
            print(
                nm, r.get(g, "str"), f"load {load:.1f} s length {ln:.2f} m", flush=True
            )
            L.pop(0)
            r.write(g + 0xBA0, struct.pack("<I", 5))
            t0 = time.time()
            while (
                r.u32(g + 0xBA8) != 0x13 or r.u32(g + 0xBA0) != 0x18
            ) and time.time() - t0 < 25:
                time.sleep(0.1)
            time.sleep(0.8)
        r.stop()
finally:
    r.stop()
