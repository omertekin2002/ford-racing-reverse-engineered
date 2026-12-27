#!/usr/bin/env python3
"""Race records, AI table value and mode numbers of the live races in rust/crates/fr3-sim/tests/data (state "start" or the first one), for fr3-career's test.
Output: rust/crates/fr3-career/tests/data/live_races.txt"""

import os
import struct
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
MODES = "alas_elimination florb_boost jap_raceline jap_relay jap_seconds_out jap_skills jap_timeattack japbf_racing oval_drafting oval_duel oval_overtake".split()
out = []


class First:
    """First state of an image (format: world_dump.py)"""

    def __init__(s, path):
        b = zlib.decompress(open(path, "rb").read()[4:])
        assert b[:8] == b"FR3MEM1\0"
        o = 16 + struct.unpack_from("<I", b, 12)[0]
        n = struct.unpack_from("<I", b, o)[0]
        o += 4
        s.segments = []
        for _ in range(n):
            at, size = struct.unpack_from("<II", b, o)
            s.segments.append((at, b[o + 8 : o + 8 + size]))
            o += 8 + size

    def read(s, a, n):
        for at, d in s.segments:
            if at <= a and a + n <= at + len(d):
                return d[a - at : a - at + n]
        raise KeyError(hex(a))

    def u(s, a):
        return struct.unpack("<I", s.read(a, 4))[0]

    def i(s, a):
        return struct.unpack("<i", s.read(a, 4))[0]


for f in (R + f"/rust/crates/fr3-sim/tests/data/{n}.bin" for n in MODES):
    m = First(f)
    r, u, i = m.read, m.u, m.i
    try:
        g = u(0x5917B4)
        s = u(u(0x592278) + 4)
        P = []
        p = u(g + 0x44)
        while p:
            P.append(
                ":".join(
                    [
                        r(p, 64).split(b"\0")[0].decode(),
                        *(str(i(p + x)) for x in (0x44, 0x48, 0x4C, 0x50, 0x58)),
                        f"{u(p + 0x5C):08x}",
                        f"{u(p + 0x60):08x}",
                    ]
                )
            )
            p = u(p + 0x68)
        mode = u(g + 0x30)
        T = {
            4: (0x8E123C, 0x8E1244, 0x8E1248, 0x8E1228),
            9: (0x8E15B8, 0x8E15BC, 0x8E15C0),
            10: (0x8E1398, 0x8E139C),
            11: (0x8E1620, 0x8E1614),
        }.get(mode, ())
        out.append(
            "|".join(
                [
                    os.path.basename(f),
                    r(g, 16).split(b"\0")[0].decode(),
                    str(mode),
                    str(u(g + 0x10)),
                    str(u(s + 0x7C)),
                    f"{u(s + 0x6C):08x}",
                    f"{u(u(0x8F9E30) + 0x48):08x}",
                    " ".join(P),
                    " ".join(f"{u(a):08x}" for a in T),
                ]
            )
        )
    except KeyError as x:
        print(os.path.basename(f), "has no", x)
open(R + "/rust/crates/fr3-career/tests/data/live_races.txt", "w").write(
    "\n".join(out) + "\n"
)
print("\n".join(out))
