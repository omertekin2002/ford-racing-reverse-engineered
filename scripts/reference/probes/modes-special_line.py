#!/usr/bin/env python3
"""The drawn racing line of RACELINE: segments, vertices and distance fade of the original (0x467f50 data in snap_race0, colour 0x468820).  ~/.local/share/fr3-tools/venv/bin/python modes-special_line.py"""

import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


N = u(0x58FD58)


def f(a):
    return struct.unpack("<f", e.r(a, 4))[0]


nodes = u(0x58FD54)
print(
    "N",
    N,
    "d",
    f(0x58FD5C),
    "L",
    f(0x897180),
    "npts",
    u(0x897184),
    "tex",
    hex(u(0x58FD60)),
)
cnt = [u(nodes + 20 * i) for i in range(N)]
print(
    "counts", cnt[:40], "total", sum(cnt), {k: cnt.count(k) for k in sorted(set(cnt))}
)
v = u(u(0x58FD54) + 4)
for i in range(4):
    print([round(x, 4) for x in struct.unpack("<7f", e.r(v + 28 * i, 28))])

a = struct.unpack("<7f", e.r(v, 28))
print("width", math.dist((a[0], a[2]), (a[3], a[5])))
# colour fade
for m in (0, 50, 100, 120, 139, 150, -120):
    p = e.alloc(32)
    e.wf32(p + 0x18, (0.5 + m / f(0x897180)))
    e.u.mem_write(0x897188, bytes([0x34, 0x17, 0x9B, 0xFF]))
    print(m, hex(e.call(0x468820, eax=p, stack=[e.f(0.5)]).eax))
