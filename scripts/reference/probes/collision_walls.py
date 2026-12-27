#!/usr/bin/env python3
"""Dump the loaded track's cell grid, barrier (wall) segments and ground-mesh statistics from a snapshot."""

import sys
import os
import struct
import collections
import math

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")


def grid(e):
    return dict(
        rows=e.ru32(0x894D00),
        nx=e.ru32(0x894D20),
        nz=e.ru32(0x894D24),
        size=e.rf32(0x894D38),
        x0=e.rf32(0x894D3C),
        z0=e.rf32(0x894D40),
    )


def cell(e, g, ix, iz):
    return e.ru32(e.ru32(g["rows"] + 4 * iz) + 4 * ix)


def walls(e, c):
    """45e560 -> (pointer, count) of 0x1c-byte segments"""
    if not c or not e.ru32(c + 4):
        return 0, 0
    m = e.call(0x438810, eax=e.ru32(e.ru32(c + 4) + 4)).eax
    if not m or not e.r(m + 0x17, 1)[0] & 0x40:
        return 0, 0
    p = e.ru32(m + 0x24)
    return e.ru32(p + 4), e.ru32(p)  # model+0x24 -> {count, segments}


if __name__ == "__main__":
    e = Emu(sys.argv[1] if len(sys.argv) > 1 else R + "/artifacts/reference/snap_race0")
    g = grid(e)
    print({k: v if k != "rows" else hex(v) for k, v in g.items()})
    tot = 0
    n = 0
    hd = collections.Counter()
    hh = collections.Counter()
    outside = 0
    ex = []
    for iz in range(g["nz"]):
        for ix in range(g["nx"]):
            c = cell(e, g, ix, iz)
            if c:
                n += 1
            p, k = walls(e, c)
            tot += k
            for i in range(k):
                w = struct.unpack("<I6f", e.r(p + 28 * i, 28))
                hd[w[0]] += 1
                hh[round(w[6], 4)] += 1
                mx = g["x0"] + ix * g["size"]
                mz = g["z0"] + iz * g["size"]
                x2, z2 = w[1] + w[3] * w[5], w[2] + w[4] * w[5]
                if not (
                    mx - 0.01 <= w[1] <= mx + g["size"] + 0.01
                    and mz - 0.01 <= w[2] <= mz + g["size"] + 0.01
                    and mx - 0.01 <= x2 <= mx + g["size"] + 0.01
                ):
                    outside += 1
                if len(ex) < 6:
                    ex.append((ix, iz, hex(w[0]), *w[1:], math.hypot(w[3], w[4])))
    print(
        "cells",
        n,
        "segments",
        tot,
        "word0",
        hd.most_common(8),
        "last",
        hh.most_common(8),
        "poking out of the cell",
        outside,
    )
    print(*ex, sep="\n")
