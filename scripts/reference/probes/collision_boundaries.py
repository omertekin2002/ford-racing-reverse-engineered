#!/usr/bin/env python3
"""Wall ("boundary") records of every track's 3dobjdb.BIN, by root and type name.  collision_boundaries.py [TRACK...]
Record, 28 bytes: u32 type index (bininfo table 8), f32 x, z, dir x, dir z, length, 1/length."""

import struct
import glob
import os
import sys
import collections

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")


class Rd:
    def __init__(s, b):
        s.b = b
        s.o = 0

    def u(s, n=1):
        v = struct.unpack_from(f"<{n}I", s.b, s.o)
        s.o += 4 * n
        return v[0] if n == 1 else v

    def skip(s, n):
        s.o += n


def bininfo(p):
    b = open(p, "rb").read()
    r = Rd(b)
    r.u()
    T = []
    first = None
    for i in range(11):
        if i == 10 and (r.o == len(b) or r.o == first):
            T.append([])
            break
        n = r.u()
        t = [r.u() for _ in range(n)]
        T.append([b[o : b.index(b"\0", o)].decode() for o in t])
        first = first or (t[0] if t else None)
    return T


def child(r):
    r.skip(8 + 24)
    r.skip(8 * r.u())
    for _ in range(r.u() & 255):
        child(r)


def camera(r):
    n = struct.unpack_from("<I", r.b, r.o + 12)[0]
    r.skip(108)
    for _ in range(n):
        camera(r)


def roots(p, nshapes):
    b = open(p, "rb").read()
    r = Rd(b)
    v = r.u()
    r.o = 4 * v
    out = []
    r.o = b.index(b"\xff" * 16)
    for _ in range(nshapes):
        assert b[r.o : r.o + 16] == b"\xff" * 16, hex(r.o)
        r.skip(16)
        sid = r.u()
        r.skip(84 * (r.u() & 63))
        n = r.u()
        bd = [struct.unpack_from("<I6f", b, r.o + 28 * i) for i in range(n)]
        r.skip(28 * n)
        r.skip(12 * r.u())
        r.skip(8 * (r.u() & 255))
        ns = r.u() & 0xFFFF
        r.skip(32 * ns)
        m = r.u()
        mb = []
        if m & 4:
            k = r.u()
            mb = [struct.unpack_from("<I6f", b, r.o + 28 * i) for i in range(k)]
            r.skip(28 * k)
        if m & 2:
            r.u()
            for _ in range(r.u() & 255):
                camera(r)
        if m & 8:
            r.skip(8 * (r.u() & 255))
        r.skip(4 * (r.u() & 255))
        r.skip(8)
        r.skip(4 * (r.u() & 255))
        r.skip(12)
        r.skip(8 * (r.u() & 255))
        c = r.u() & 255
        if m & 1:
            r.skip(4 * c)
        else:
            for _ in range(c):
                child(r)
        out.append((sid, bd, mb, ns, m))
    return out


if __name__ == "__main__":
    for d in sorted(glob.glob(R + "/game/3DDATA/TRACKS/*/")):
        t = os.path.basename(d[:-1])
        if sys.argv[1:] and t not in sys.argv[1:]:
            continue
        T = bininfo(d + "bininfo.BIN") if os.path.exists(d + "bininfo.BIN") else None
        if T is None:
            print(t, "no bininfo")
            continue
        try:
            rr = roots(d + "3dobjdb.BIN", len(T[0]))
        except Exception as x:
            print(t, "parse", repr(x))
            continue
        c = collections.Counter(
            T[7][w[0]] if w[0] < len(T[7]) else w[0] for _, b, _, _, _ in rr for w in b
        )
        cs = collections.Counter(
            T[0][s].rstrip("0123456789_") for s, b, _, _, _ in rr if b
        )
        print(
            t,
            "segments",
            sum(c.values()),
            dict(c),
            "mode boundaries",
            sum(len(x[2]) for x in rr),
            "roots with walls",
            dict(cs.most_common(4)),
            "with secondary",
            sum(1 for x in rr if x[1] and x[3]),
        )
