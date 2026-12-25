#!/usr/bin/env python3
"""Dump the loaded track's render scene from a snapshot: placed objects by link type and flags, sky, lights, occluders, lists.
venv/bin/python render-world_scene.py SNAPSHOT_DIR"""

import sys
import os
import collections

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

e = Emu(sys.argv[1])
u, f = e.ru32, e.rf32


def s16(a):
    return e.r(a, 2)[0] | e.r(a, 2)[1] << 8


def cs(a):
    return e.r(a, 48).split(b"\0")[0].decode("latin1") if a else "?"


def db(h):
    return 0x751B40 + (h >> 8 & 15) * 0x118


def model(h):
    return u(db(h) + 0x1C) + (h >> 16) * 0x5C


def name(h):
    return cs(u(u(db(h) + 0x8C) + (h >> 16) * 4))


def geom(h):
    return e.call(0x43F240, eax=h).eax - 16  # mesh slot (0x58 bytes)


print(
    "track",
    cs(0x894BEC),
    "grid",
    u(0x894D20),
    "x",
    u(0x894D24),
    "cell",
    f(0x894D38),
    "origin",
    f(0x894D3C),
    f(0x894D40),
    "detail max",
    f(0x894D44),
)
print(
    "fog start %g end %g mode %d argb %08x wet %g haze %g snow %g flare %g headlight %g"
    % (
        f(0x894E1C),
        f(0x894E20),
        u(0x894E3C),
        u(0x894E38),
        f(0x894E28),
        f(0x894E2C),
        f(0x894E30),
        f(0x894E34),
        f(0x894E24),
    )
)
print(
    "sun light dir",
    f(0x894DFC, 4),
    "argb %08x ambient %08x" % (u(0x894DDC), u(0x894DD8)),
    "| flare dir",
    f(0x894E0C, 3),
    "have",
    u(0x894DE8),
    "argb %08x" % u(0x894DE0),
    "| specular %08x" % u(0x894DE4),
)
print(
    "textures: reflection %x specular %x sprite %x shadow-light %x"
    % (u(0x7BA54C), u(0x7BA548), u(0x894DD0), u(0x58FB18)),
    "occluders",
    u(0x8957C0),
)
root = u(0x894D58)
if root:
    n = s16(root + 8)
    c = collections.Counter()
    ex = {}
    for i in range(n):
        r = u(root + 0x30) + 36 * i
        h, lit, fl = u(r, 3)
        m = model(h)
        k = (
            hex(lit >> 16),
            hex(fl),
            "mode%x" % e.r(m + 0x17, 1)[0],
            "n%d/%d" % tuple(e.r(m + 0x11, 2)),
            "far %.4g" % f(m + 0x4C),
        )
        c[k] += 1
        ex.setdefault(k, name(h))
    print("OBJECTS", n)
    [print("  ", v, k, ex[k]) for k, v in c.most_common(60)]
for t, a in (("always drawn", 0x894D28), ("animated", 0x894D34), ("dynamic", 0x894D30)):
    print(t, u(a))
for i in range(u(0x894D28)):
    o = u(u(0x894D04) + 4 * i)
    print(
        "   ",
        name(u(o + 4)),
        "flags %08x" % u(o + 0x70),
        f(o + 0x40, 3),
        "far",
        f(model(u(o + 4)) + 0x4C),
    )
for i in range(u(0x894D34)):
    o = u(0x894D10) + 40 * i
    m = u(o + 4)
    print(
        "   ",
        name(u(m + 4)),
        "type",
        u(o),
        "loop",
        u(o + 0x1C),
        "len",
        f(u(o + 0x18) + 0x4C) if 0 else "",
        "flags %08x" % u(m + 0x70),
    )
print(
    "transforms",
    u(0x896C00),
    [(u(0x896C04 + 0x4C * i), f(0x896C08 + 0x4C * i)) for i in range(u(0x896C00))],
)
seen = collections.Counter()
for i in range(16):
    a = 0x894E40 + 0x98 * i
    if u(a) != 0xFFFFFFFF and u(a + 4) >> 16 == 0x75:
        print("   texture animation", [hex(x) for x in u(a, 8)], "period", f(a + 16))
print("flares", u(0x8970C4) if u(0x8970CC) else 0)
for h, n in ((u(0x894DA4), "SKYDOME"), (u(0x894DA8), "MINI_SKYDOME")):
    if h & 0xFF == 0xFF:
        print(n, "none")
        continue
    m = model(h)
    g = geom(h)
    print(
        n,
        hex(h),
        "radius",
        f(m + 0x48),
        "far",
        f(m + 0x4C),
        "slot flags %x/%x" % (s16(g + 0x2A), s16(g + 0x3A)),
        "parts",
        s16(g + 0x28),
        s16(g + 0x38),
    )
