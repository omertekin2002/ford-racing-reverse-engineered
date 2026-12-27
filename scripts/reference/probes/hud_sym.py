#!/usr/bin/env python3
"""Symbolic listing of the LIVE code (fr3.exe after FR3AddOns undid the 16:9 hex patch), read from artifacts/reference/snap_race0.
The exe's own listing of overlay/hud.c is chopped up by that patch; use this one.
~/.local/share/fr3-tools/venv/bin/python hud_sym.py START[-END] ...      ('all' = every function 52a3d0..532340)"""

import sys
import os
import json
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
argv = sys.argv
sys.argv = argv[:1]
sys.path.insert(0, H)

sp = importlib.util.spec_from_file_location("symx", H + "/ai-driver_symx.py")
X = importlib.util.module_from_spec(sp)
sp.loader.exec_module(X)
m = X.m
S = H + "/../../../artifacts/reference/snap_race0"


def rd(a, n):
    for b, size, _p in json.load(open(S + "/index.json")):
        if b <= a < b + size:
            with open(f"{S}/{b:08x}", "rb") as f:
                f.seek(a - b)
                return f.read(n)


E = bytearray(m.E)
E[0x400 : 0x400 + 0x140600] = rd(0x401000, 0x140600)
m.E = bytes(E)
m.RETF |= {0x52DA00, 0x52DAC0, 0x52DD90, 0x52DE60}


def starts():
    r = set()
    for a in m.asm:
        if 0x52A3D0 <= a < 0x532340:
            refs = {f for f, line in m.ref.get(a, []) if not 0x583000 <= f < 0x585000}
            if refs or not m.ref.get(a):
                r.add(a)
    return sorted(r)


if __name__ == "__main__":
    A = argv[1:]
    st = starts() + [0x532340]
    if A == ["all"]:
        A = [f"{a:x}-{b:x}" for a, b in zip(st, st[1:], strict=False)]
    for x in A:
        lo, _, hi = x.partition("-")
        lo = int(lo, 16)
        if not hi:
            hi = (
                next((f"{b:x}" for b in st if b > lo), "")
                if 0x52A3D0 <= lo < 0x532340
                else ""
            )
        m.asm[lo] = X.lines(lo, int(hi, 16) if hi else None)
        m.show(lo)
