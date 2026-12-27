#!/usr/bin/env python3
"""Every particle emitter, falling-leaf box and street-lamp flare placed in the shipped tracks (BININFO.BIN + 3DOBJDB.BIN), and SNOW_DENSITY.
effects_emitters.py [TRACK...]     without arguments: one summary line per track; with a track: all positions"""

import sys
import os
import struct
import re
import importlib.util

A = sys.argv[1:]
P = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("ci", P + "/content-inventory_assets.py")
ci = importlib.util.module_from_spec(sp)
sp.loader.exec_module(ci)


class Rd:
    def __init__(s, b):
        s.b, s.o = b, 0

    def u(s, n=1):
        v = struct.unpack_from(f"<{n}I", s.b, s.o)
        s.o += 4 * n
        return v[0] if n == 1 else v

    def skip(s, n):
        s.o += n


def child(r):
    r.skip(8 + 24)
    r.skip(8 * r.u())
    for _ in range(r.u() & 255):
        child(r)


def cam(r):
    (n,) = struct.unpack_from("<I", r.b, r.o + 12)
    r.skip(CAM)
    for _ in range(n):
        cam(r)


CAM = 108


def root(r):
    assert r.u(4) == (0xFFFFFFFF,) * 4
    sid = r.u()
    for _ in range(r.u() & 63):
        r.skip(12 + 12 + 60)
    r.skip(28 * r.u())
    r.skip(12 * r.u())
    r.skip(8 * (r.u() & 255))
    n = r.u() & 0xFFFF
    rec = [struct.unpack_from("<II6f", r.b, r.o + 32 * i) for i in range(n)]
    r.skip(32 * n)
    m = r.u()
    if m & 4:
        r.skip(28 * r.u())
    if m & 2:
        r.u()
        for _ in range(r.u() & 255):
            cam(r)
    if m & 8:
        r.skip(8 * (r.u() & 255))
    r.skip(4 * (r.u() & 255))
    r.u(2)
    r.skip(4 * (r.u() & 255))
    r.u(3)
    r.skip(8 * (r.u() & 255))
    c = r.u() & 255
    if m & 1:
        r.skip(4 * c)
    else:
        for _ in range(c):
            child(r)
    return sid, rec


def scan(t):
    N = ci.bininfo(f"3DDATA/TRACKS/{t}/BININFO.BIN")
    r = Rd(ci.rd(f"3DDATA/TRACKS/{t}/3DOBJDB.BIN"))
    v = r.u()
    n = r.u()
    r.o = 4 * (17 if v == 17 else 18)
    R = {}
    for _ in range(n):
        i, rec = root(r)
        R[i] = rec
    S = [s.upper() for s in N[0]]
    T = t.upper()

    def f(k):
        return R[S.index(T + k)] if T + k in S else []

    em = []
    for g in f("_PARTICLES"):
        em += [
            (N[5][q[1] & 0xFFFF] if q[1] & 0xFFFF < len(N[5]) else "?",) + q[2:]
            for q in R[g[0] & 0xFFFF]
        ]  # link id = low half of word 1
    return N, em, f("_FALLING_LEAVES"), f("_LIGHT_FLARES")


if __name__ == "__main__":
    L = A or sorted(
        {
            k.split("/")[2]
            for k in ci.INDEX
            if k.startswith("3DDATA/TRACKS/") and k.endswith("/3DOBJDB.BIN")
        }
    )
    for t in L:
        try:
            N, em, lv, fl = scan(t)
        except Exception as x:
            print(t, "ERROR", repr(x))
            continue
        cf = ci.INDEX.get(f"3DDATA/TRACKS/CONFIGS/{t.upper()}.CFG")
        sn = (
            re.search(r"SNOW_DENSITY:\s*([\d.]+)", open(cf, encoding="latin1").read())
            if cf
            else None
        )
        sn = float(sn[1]) if sn else 0
        if em or lv or fl or sn or A:
            print(
                t,
                "snow",
                sn,
                "emitters",
                {k: sum(e[0] == k for e in em) for k in sorted({e[0] for e in em})},
                "leaf boxes",
                len(lv),
                "lamp groups",
                len(fl),
            )
        if A:
            for e in em:
                print(
                    "  ",
                    e[0],
                    "pos",
                    [round(x, 3) for x in e[1:4]],
                    "angles",
                    [round(x, 4) for x in e[4:]],
                )
            for e in lv:
                print(
                    "   leaves",
                    [round(x, 3) for x in e[2:5]],
                    [round(x, 4) for x in e[5:]],
                )
