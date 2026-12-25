#!/usr/bin/env python3
"""Loads tracks as quick races, one fresh start of the live original each, and prints how far it gets and the exception addresses.
content-inventory_crash.py INSTANCE OUTDIR TRACK:MODE[:CAR],..."""

import sys
import os
import time
import struct
import re

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from fr3ref import Ref

r = Ref(sys.argv[1])
out = sys.argv[2]
os.makedirs(out, exist_ok=True)
r.env["WINEDEBUG"] = "-all,+seh"
for it in sys.argv[3].split(","):
    t, m, car = (it.split(":") + ["MUSTANG_GTR"])[:3]
    last = None
    try:
        r.start("640x480", wait=14)
        p = f"{r.game}/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"
        os.path.exists(p) and os.remove(p)
        open(p, "w").write(
            f":TRACK {t}\n:GAMEPLAY {m}\n:NUMBER_OF_LAPS 1\n:PARTICIPANT\n\t:PLAYER_INDEX PLAYER_ONE\n\t:CAR {car}\n\t:CONTROL PLAYER_ACTIVE\n:END\n"
        )
        for _ in range(14):
            g = r.u32(0x5917B4)
            if g and r.u32(g + 0xBA8) == 0x13:
                break
            r.key("Return:.15")
            time.sleep(1.5)
        t0 = time.time()
        r.write(g + 0xB90, struct.pack("<I", 1))
        r.write(g + 0xBA0, struct.pack("<I", 0xE))
        while time.time() - t0 < 25:
            s = (r.u32(g + 0xBA0), r.u32(g + 0xBA8), r.u32(g + 0xC10))
            if s != last:
                print(
                    f"  {it} {time.time() - t0:5.2f} s stage {s[0]:#x} module {s[1]:#x} race state {s[2]}",
                    flush=True,
                )
                last = s
            if s[2] == 6:
                time.sleep(4)
                r.shot(f"{out}/{t}_{m}.png")
                print("  loaded, alive", r.pid())
                break
            time.sleep(0.03)
    except (OSError, struct.error) as x:
        print("  gone:", x)
    finally:
        r.stop()
        w = open(r.dir + "/wine.log", errors="replace").read()
        print(
            it,
            *[
                x[:170]
                for x in re.findall(r".*(?:c0000005|c00000|eip=00[4-9]|info\[).*", w)
            ][:8],
            sep="\n    ",
            flush=True,
        )
        d = r.game + "/DEBUG.LOG"
        os.path.exists(d) and print(
            "    log:",
            *open(d, errors="replace").read().split("\n")[-5:],
            sep="\n      ",
        )
