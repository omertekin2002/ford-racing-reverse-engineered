#!/usr/bin/env python3
"""Races all 148 cars in the live original, six at a time, one picture after 9 s with the throttle down.
content-inventory_cars.py INSTANCE OUTDIR CAR,CAR,..."""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from fr3ref import Ref

r = Ref(sys.argv[1])
out = sys.argv[2]
C = sys.argv[3].split(",")
os.makedirs(out, exist_ok=True)
D = r.game + "/DATA/ASCII/GAMEPLAY/"
G = [C[i : i + 6] for i in range(0, len(C), 6)]
lg = out + "/log.tsv"
done = {line.split("\t")[0] for line in open(lg)} if os.path.exists(lg) else set()
G = [g for g in G if g[0] not in done]
try:
    while G:
        print("pid", r.start("640x480", wait=14), "left", len(G), flush=True)
        q = 1
        born = time.time()
        for _ in range(12):
            g = r.u32(0x5917B4)
            if g and r.u32(g + 0xBA8) == 0x13:
                break
            r.key("Return:.15")
            time.sleep(1.5)
        while G and time.time() - born < 800:
            S = G.pop(0)
            p = f"{D}QRACE_{q}.DAT"
            os.path.exists(p) and os.remove(p)
            q = q % 6 + 1
            t0 = time.time()
            open(p, "w").write(
                ":TRACK TOVAL1F\n:GAMEPLAY RACING\n:NUMBER_OF_LAPS 3\n"
                + "".join(
                    f":PARTICIPANT\n{chr(9) + ':PLAYER_INDEX PLAYER_ONE' + chr(10) if not i else ''}\t:CAR {c}\n\t:CONTROL {'AI' if i else 'PLAYER'}_ACTIVE\n"
                    for i, c in enumerate(S)
                )
                + ":END\n"
            )
            g = r.u32(0x5917B4)
            r.write(g + 0xB90, struct.pack("<I", 1))
            r.write(g + 0xBA0, struct.pack("<I", 0xE))
            try:
                while r.u32(g + 0xC10) != 6:
                    time.sleep(0.05)
                    if time.time() - t0 > 60:
                        raise OSError("timeout")
                t1 = time.time()
                while r.u32(g + 0xC10) == 6 and time.time() - t1 < 30:
                    r.key("Return")
                    time.sleep(0.2)
                r.xdo("keydown", "Up")
                time.sleep(9)
                r.shot(f"{out}/{S[0]}.png")
                r.xdo("keyup", "Up")
                open(lg, "a").write(
                    f"{S[0]}\tok\t{' '.join(S)}\tstate={r.u32(g + 0xC10)}\n"
                )
            except (OSError, struct.error) as x:
                open(lg, "a").write(
                    f"{S[0]}\tFAILED\t{' '.join(S)}\t{x}\tpid={r.pid()}\n"
                )
                if not r.pid():
                    break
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
