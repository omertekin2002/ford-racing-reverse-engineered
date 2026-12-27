#!/usr/bin/env python3
"""Everything that fr3-career reads from the data files, as the running original holds it: names and texts of the plugin, cars, tracks, modes, cups,
rewards, tuning values, multipliers. Output: rust/crates/fr3-career/tests/data/content.txt, one line a record, floats as bits.
usage: career-profile_golden.py [SNAPSHOT]"""

import os
import struct
import sys
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("d", H + "/save-profile_dump.py")
D = importlib.util.module_from_spec(sp)
sp.loader.exec_module(D)
S = D.Snap(sys.argv[1] if len(sys.argv) > 1 else D.S + "snap_race0")
u = S.u


def P(a):
    """Address in the plugin: its image base moves"""
    return a - 0x100014D0 + (0x4AB480 + 5 + u(0x4AB481)) % 2**32


def st(a, n=64):
    return S.r(a, n).split(b"\0")[0].decode("latin1")


def ws(a):
    b = b""
    while (c := S.r(a + len(b), 2)) != b"\0\0":
        b += c
    return b.decode("utf-16le").replace("\n", "\\n")


def nodes(head):
    n = u(u(head) + 0x10)
    while n:
        yield n + 0x20
        n = u(n + 0x10)


out = []


def w(*a):
    out.append("\t".join(str(x) for x in a))


def bits(a, n):
    return " ".join(f"{x:08x}" for x in u(a, max(n, 2))[:n])


for i in range(u(P(0x10046004))):
    n, t = u(P(0x1008D408) + 4 * i), u(P(0x10089404) + 4 * i)
    w("text", i, ws(n), ws(t) if t else "")
index = {}
for r in nodes(0x594C90):
    index[r] = len(index)
    k = S.r(r + 2, 1)[0]
    liv = " ".join(
        f"{u(r + 0x60 + 20 * i)}:{st(r + 0x50 + 20 * i, 16)}" for i in range(k)
    )
    w(
        "car",
        S.r(r, 1)[0],
        S.r(r + 1, 1)[0],
        st(r + 3, 32),
        st(r + 0x23, 16),
        st(r + 0x33, 16),
        *u(r + 0x44, 3),
        liv,
        *u(r + 0x154, 4),
        bits(r + 0x164, 3),
        bits(r + 0x174, 6),
        struct.unpack("<H", S.r(r + 0x190, 2))[0],
        st(u(r + 0x194) + 0x5C),
    )
tracks = {}
for r in nodes(0x59522C):
    tracks[r] = len(tracks)
    w(
        "track",
        S.r(r, 1)[0],
        st(r + 1, 20),
        st(r + 0x15, 32),
        *u(r + 0x38, 6),
        u(r + 0x54),
        bits(r + 0x8C + 16, 20),
    )
for r in nodes(0x594CE4):
    w("mode", u(r + 0x40), st(r + 0x20, 32), *u(r + 0x44, 11))
for r in nodes(0x594CB4):
    n, m = u(r + 0x78, 2)
    w(
        "cup",
        u(r),
        st(r + 4, 32),
        st(r + 0x24, 16),
        st(r + 0x34, 16),
        u(r + 0x44),
        index[u(r + 0x48)],
        u(r + 0x98),
        u(r + 0xB4),
        " ".join(str(index[u(r + 0x4C + 4 * i)]) for i in range(n)),
        " ".join(
            f"{tracks[u(r + 0x60 + 4 * i)]}:{u(r + 0x80 + 4 * i)}:{u(r + 0x9C + 4 * i)}"
            for i in range(m)
        ),
    )
for t, a in enumerate(range(0x595234, 0x595260, 4)):
    for r in nodes(a):
        w("tuning", t, st(r, 16), bits(r + 0x10, 15))
w("mult", bits(0x8DB6F0, 6), bits(0x8DB708, 9), bits(0x8DB72C, 3))
if __name__ == "__main__":
    p = D.R + "/rust/crates/fr3-career/tests/data/content.txt"
    open(p, "w").write("\n".join(out) + "\n")
    print(len(out), "lines", os.path.getsize(p))
