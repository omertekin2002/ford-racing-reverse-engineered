#!/usr/bin/env python3
"""Compact listing of original functions with float constants resolved.  physics-core_dis.py ADDR [ADDR...]  (or START-END)"""

import pickle
import re
import struct
import sys
import os
import bisect

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
dec, asm, ref = pickle.load(open(R + "/artifacts/reference/ghidra/idx.pkl", "rb"))
E = open(R + "/game/fr3.exe", "rb").read()
SEC = [
    (0x401000, 0x400, 0x140600),
    (0x542000, 0x140A00, 0x1400),
    (0x544000, 0x141E00, 0x57800),
    (0x8FE000, 0x199600, 0x16800),
]


def off(va):
    return next((o + va - v for v, o, s in SEC if v <= va < v + s), None)


N = {}
for line in open(R + "/docs/original/names.tsv"):
    p = line.rstrip("\n").split("\t")
    if len(p) > 1:
        N[int(p[0], 16)] = p[1]
s = sorted(asm)


def show(a):
    print(f"=== {a:08x} {N.get(a, '')}")
    tg = set(
        int(h, 16) for line in asm[a] for h in re.findall(r"J\w+ 0x([0-9a-f]{8})", line)
    )
    for line in asm[a]:
        ad = int(line[:8], 16)
        t = re.sub(r"^\S+\s+\S+\s+", "", line).strip()
        c = ""
        for h in re.findall(r"0x([0-9a-f]{6,8})", t):
            v = int(h, 16)
            if v in N:
                c += " " + N[v]
            if 0x544000 <= v < 0x59B800 and off(v) and "[" in t:
                b = E[off(v) : off(v) + 8]
                if "double" in t or "qword" in t.lower():
                    c += " =d%r" % struct.unpack("<d", b)
                elif t[0] == "F":
                    c += " =%.9g" % struct.unpack("<f", b[:4])
                else:
                    c += " =%#x" % struct.unpack("<I", b[:4])
        t = re.sub(
            r"(dword|byte|word) ptr ",
            lambda m: {"dword": "", "byte": "b", "word": "w"}[m[1]],
            t,
        ).replace("float ptr ", "")
        t = t.replace("0x00", "")
        print(("L" if ad in tg else " ") + f"{ad:06x} {t}" + (" ;" + c if c else ""))


for x in sys.argv[1:]:
    if "-" in x:
        lo, hi = (int(y, 16) for y in x.split("-"))
        [show(a) for a in s if lo <= a < hi]
    else:
        show(s[bisect.bisect_right(s, int(x, 16)) - 1])
