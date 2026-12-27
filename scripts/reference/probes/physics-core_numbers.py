"""Check the text-number parser (port.number = 0x42d430) against the MASS values the running game holds (snapshot race0)."""

import importlib.util
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from emu import Emu

os.chdir(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

s = importlib.util.spec_from_file_location(
    "port", "scripts/reference/probes/physics-core_port.py"
)
P = importlib.util.module_from_spec(s)
s.loader.exec_module(P)
S, A, M, D = P.S, P.A, P.M, P.D

e = Emu("artifacts/reference/snap_race0", fpcw=0x1E7F)
txt = open("game/DATA/ASCII/CARS/BODYDATA.DAT", errors="replace").read()
tot = b64 = 0
up = 0
for i in range(10):
    n = e.ru32(e.ru32(0x8ECF40 + 4 * i) + 0x10)
    while n:
        b = n + 0x20
        n = e.ru32(n + 0x10)
        c = 0x8ECF88 + 0x31C * e.r(b, 1)[0]
        body = e.r(e.ru32(c + 0x2A0) + 1, 20).split(b"\0")[0].decode()
        blk = re.split(r"\n:TYPE\s+", txt)
        bl = [x for x in blk if x.split()[0] == body][0]
        L = re.findall(r"\n:MASS\s+(\w+)\s+(\S+)\s+(\S+)\s+(\S+)\s+(\S+)", bl)[::-1]
        if not L:
            print("no own masses", body, re.findall(r"INHERIT\S*\s+\S+", bl))
            continue
        nd = e.ru32(c + 0x2C0)
        k = 0
        while nd:
            v = e.rf32(nd + 4, 3) + (e.rf32(nd + 0x14),)
            w = L[k]
            w = (w[2], w[3], w[4], w[1])
            for x, y in zip(v, w, strict=False):
                tot += 1
                b64 += P.number(y) != x
                up += P.f32(float(y)) != x
            nd = e.ru32(nd + 0x18)
            k += 1
        print(body, k, len(L))
print(tot, "numbers; mismatches port.number", b64, " correctly rounded", up)
