#!/usr/bin/env python3
"""Per track: the render features its files use (part flags, special textures, texture transforms, special shapes, .cfg)."""

import os
import struct
import collections
import re
import importlib.util

P = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("ci", P + "/content-inventory_assets.py")
ci = importlib.util.module_from_spec(sp)
sp.loader.exec_module(ci)
rd, bininfo, INDEX = ci.rd, ci.bininfo, ci.INDEX


def slots(b):
    (n,) = struct.unpack_from("<I", b, 0)
    hs = [b[4 + 88 * i : 92 + 88 * i] for i in range(n)]
    o = 4 + 88 * n
    out = []
    for h in hs:
        gs = []
        for c in (
            struct.unpack_from("<H", h, 40)[0],
            struct.unpack_from("<H", h, 56)[0],
        ):
            g = []
            for _ in range(c):
                f, fl, tex, nv, ns, w8, w12 = struct.unpack_from("<BBHHHII", b, o)
                o += 16
                k = (
                    (5 if fl & 8 else 0)
                    + (fl & 1)
                    + (tex == 0xFFFF or f & 6 != 0)
                    + sum(f & x != 0 for x in (8, 16, 64, 128))
                )
                g.append(
                    (f, fl, tex, nv, ns, w8, w12, struct.unpack_from(f"<{k}I", b, o))
                )
                o += 4 * k
            gs.append(g)
        out.append((h, gs))
    return out


if __name__ == "__main__":
    tot = collections.Counter()
    sl = collections.Counter()
    g2 = collections.Counter()
    for t in sorted(
        {
            k.split("/")[2]
            for k in INDEX
            if k.startswith("3DDATA/TRACKS/") and k.endswith("/3DOBJS.XBX")
        }
    ):
        S = slots(rd(f"3DDATA/TRACKS/{t}/3DOBJS.XBX"))
        N = bininfo(f"3DDATA/TRACKS/{t}/BININFO.BIN")
        c = collections.Counter()
        for h, gs in S:
            fl = struct.unpack_from("<H", h, 42)[0]
            sl[f"{fl:x}/{struct.unpack_from('<H', h, 58)[0]:x}"] += 1
            for gi, g in enumerate(gs):
                for p in g:
                    c[
                        (gi, "pre" if fl & 1 else "unl", f"{p[0]:02x}", f"{p[1]:02x}")
                    ] += 1
        tot += c
        cf = {}
        key = f"3DDATA/TRACKS/CONFIGS/{t}.CFG"
        if key in INDEX:
            for line in open(INDEX[key], encoding="latin1"):
                m = re.match(r"\s*([A-Z_]+):\s*(.*)", line)
                if m:
                    cf[m[1]] = m[2].strip()
        sh = [s.upper() for s in N[0]]
        tx = [s.upper() for s in (N[10] if len(N) > 10 else [])]
        print(
            t,
            "cfg",
            cf,
            "| tex",
            [
                x
                for x in (
                    "TRACK_REFLECTION",
                    "TRACK_SPECULAR",
                    "SPECULAR_SPRITE",
                    "TRACK_LIGHT_FLARE",
                )
                if x in tx
            ],
            "| transforms",
            N[8],
            "| shapes",
            [x if x[0] != "_" else x for x in ("SKYDOME", "MINI_SKYDOME") if x in sh]
            + [s[len(t) :] for s in sh if s.startswith(t + "_")],
            "| refl prims",
            sum(v for k, v in c.items() if int(k[2], 16) & 16),
        )
    print("--- part flags (group, lit kind, byte0, byte1): count")
    [print(k, v) for k, v in tot.most_common()]
    print("--- slot flags", sl)
