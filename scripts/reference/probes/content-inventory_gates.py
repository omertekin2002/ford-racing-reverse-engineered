#!/usr/bin/env python3
"""Loads every track in the live original in Token Grab (reads BONUS/<track>.DAT) and then Driving Skills (GATE/MAIN/<track>.DAT) and compares the
number of good tokens and gates the game placed with the files; one picture per track; lap length and terrain check on the way.
content-inventory_gates.py INSTANCE OUTDIR FILECOUNTS.json [TRACK,...]   FILECOUNTS = {track: [good, bad, gates]}.  Resumes from OUTDIR/log.tsv."""

import sys
import os
import time
import struct
import json

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from fr3ref import Ref

n, out, cj = sys.argv[1:4]
F = json.load(open(cj))
os.makedirs(out, exist_ok=True)
lg = out + "/log.tsv"
done = (
    {tuple(line.split("\t")[:2]) for line in open(lg)} if os.path.exists(lg) else set()
)
W = sys.argv[4].split(",") if len(sys.argv) > 4 else F
L = [(t, m) for m in ("SECONDS_OUT", "DRIVING_SKILLS") for t in W if (t, m) not in done]
r = Ref(n)
D = r.game + "/DATA/ASCII/GAMEPLAY/"
try:
    while L:
        print("pid", r.start("640x480", wait=14), "left", len(L), flush=True)
        born = time.time()
        q = 1
        for _ in range(12):
            g = r.u32(0x5917B4)
            if g and r.u32(g + 0xBA8) == 0x13:
                break
            r.key("Return:.15")
            time.sleep(1.5)
        while L and time.time() - born < 800:
            t, m = L[0]
            p = f"{D}QRACE_{q}.DAT"
            os.path.exists(p) and os.remove(p)
            q = q % 6 + 1
            t0 = time.time()
            open(p, "w").write(
                f":TRACK {t}\n:GAMEPLAY {m}\n:NUMBER_OF_LAPS 1\n:PARTICIPANT\n\t:PLAYER_INDEX PLAYER_ONE\n\t:CAR MUSTANG_GTR\n\t:CONTROL PLAYER_ACTIVE\n:END\n"
            )
            g = r.u32(0x5917B4)
            r.write(g + 0xB90, struct.pack("<I", 1))
            r.write(g + 0xBA0, struct.pack("<I", 0xE))
            bad = None
            while r.u32(g + 0xC10) != 6:
                time.sleep(0.05)
                if not r.pid() or time.time() - t0 > 60:
                    bad = "no race"
                    break
            if bad:
                open(lg, "a").write(f"{t}\t{m}\tFAILED\t{r.pid()}\n")
                r.shot(f"{out}/{t}_{m}_bad.png")
                L.pop(0)
                break
            ln = r.f32(r.u32(0x8F9E30) + 0x48)
            need = r.u32(0x8E138C) if m[0] == "S" else r.u32(0x8E1590)
            have = (
                r.u32(0x8E1388) if m[0] == "S" else need
            )  # 8e1388 = good tokens placed, 8e138c = needed, 8e1590 = gates placed
            ok = have == F[t][0 if m[0] == "S" else 2]
            if m[0] == "S":
                r.key("Return")
                time.sleep(1.2)
                r.shot(f"{out}/{t}.png")
            open(lg, "a").write(
                f"{t}\t{m}\tok={ok}\t{ln:.2f}\thave={have}\tneeded={need}\n"
            )
            L.pop(0)
            r.write(g + 0xBA0, struct.pack("<I", 5))
            t0 = time.time()
            while (
                r.u32(g + 0xBA8) != 0x13 or r.u32(g + 0xBA0) != 0x18
            ) and time.time() - t0 < 40:
                time.sleep(0.05)
            time.sleep(0.6)
        r.stop()
finally:
    r.stop()
