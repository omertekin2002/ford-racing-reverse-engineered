#!/usr/bin/env python3
"""Independent checks from the original code on a race snapshot: draw-distance factor per view, translucent and opaque queue order, flare quads,
off-screen flare rejection and depth offset.  venv/bin/python render-world_check.py [SNAPSHOT]"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(
    sys.argv[1] if len(sys.argv) > 1 else H + "/../../../artifacts/reference/snap_race0"
)
u, f = e.ru32, e.rf32
V = u(0x8F6E68)


def view(t, m):
    e.call(0x515F00, eax=0x8F3600 + t * 0x2C0, edx=m)


for t, m in ((0, 3), (0, 4), (2, 3), (2, 4)):
    view(t, m)
    print("view type", t, "method", m, "k %.6g" % f(V + 0x20), "focal", f(V, 2))


def order(add, start, ds):
    L = e.alloc(64)
    e.wu32(L, 0, 0, 0)
    old = u(0x58FACC)
    e.wu32(0x58FACC, L)
    ns = []
    r = []
    for d in ds:
        n = e.alloc(64)
        e.w(n, b"\0" * 48)
        e.wf32(n + 0x14, d)
        ns.append(n)
        e.call(add, eax=n)
    p = u(L + start)
    while p:
        r.append(ns.index(p))
        p = u(p + 4)
    e.wu32(0x58FACC, old)
    return r


for ds in (
    [1, 2, 3],
    [5, 5, 5],
    [5, 9, 5],
    [5, 1, 5],
    [5, 5, 9, 5, 1, 5],
    [5, 1, 5, 9, 5],
):
    print("translucent distances", ds, "draw order", order(0x43FB40, 4, ds))
print("opaque queue of 3, draw order", order(0x43FB10, 0, [1, 2, 3]))
view(0, 3)
buf = e.alloc(0x400)
real = dict(e.hooks)
e.hook(0x445BB0, lambda e: buf)
fl = e.alloc(0x80)
pos = e.alloc(16)
cnt = e.alloc(4)


def quad(flags, size, vis, argb, cos, z, w):
    cam = u(0x751884)
    fw = f(cam + 0x20, 3)
    e.w(fl, b"\0" * 0x60)
    e.wf32(fl + 0x20, *(cos * x for x in fw))
    e.wf32(fl + 0x30, size)
    e.wf32(fl + 0x38, vis)
    e.w(fl + 0x48, bytes([flags]))
    e.wu32(fl + 0x49, argb)
    e.wf32(pos, 320, 240, z, 1 / w)
    e.call(0x445C10, eax=fl, edx=pos, ebx=cnt)
    return "corner (%.4f, %.4f) (%.4f, %.4f) argb %08x" % (
        *f(buf, 2),
        *f(buf + 0x1C, 2),
        u(buf + 16),
    )


for a in (
    (0, 2, 1, 0xFF806040, 0, 0.99, 10),
    (4, 2, 1, 0xFF806040, 0, 0.99, 100),
    (4, 2, 1, 0xFF806040, 0, 0.9945, 300),
    (2, 0.25, 0.5, 0xFFC0FFEE, 0, 1, 4000),
    (13, 1.2, 1, 0xFFFFFFFF, -0.9, 0.99, 10),
    (13, 1.2, 0.5, 0xFFFFFFFF, -0.9, 0.99, 10),
    (13, 1.2, 0.5, 0xFFFFFFFF, -1, 0.99, 10),
    (13, 1.2, 1, 0xFFFFFFFF, 0.3, 0.99, 10),
):
    print("flare flags %x size %g visible %g argb %08x cos %g z %g w %g:" % a, quad(*a))
# projection with the screen test: point at view (x, 0, z); table quad size in +0x40
cam = f(u(0x751884), 16)
e.wf32(0x81F5E4, 320)
e.wf32(0x81F60C, 240)
vp = f(0x73A470, 4)
print("viewport", vp)
# device projection as the race sets it (41dc40 copies it): z row from near, far
n, fr = 0.7344412, 4000.0
q = fr / (fr - n)
M = [457.00742 / 320, 0, 0, 0, 0, 457.00745 / 240, 0, 0, 0, 0, q, 1, 0, 0, -q * n, 0]


def proj(eng):
    e.wf32(eng.reg("eax"), *M)


e.hook(0x41DC40, proj)


def pt(x, z, q, bias, chk=1):
    p = e.alloc(16)
    e.wf32(p, *(cam[12 + i] + x * cam[i] + z * cam[8 + i] for i in range(3)), 1)
    e.wu32(fl + 0x40, q)
    r = e.call(0x446200, eax=fl, edx=p, ebx=pos, ecx=0, stack=[e.f(bias), chk])
    return r.eax, f(pos, 4)


for x, z, q0, b in (
    (0, 100, 4, 1.5),
    (0, 100, 4, 0),
    (70.02, 100, 4, 1.5),
    (70.4, 100, 4, 1.5),
    (70.6, 100, 4, 1.5),
    (70.6, 100, 8, 1.5),
    (71, 100, 8, 1.5),
    (71, 100, 4, 1.5),
    (0, 1, 4, 1.5),
):
    print(
        "point x %g z %g occlusion size %d bias %g ->" % (x, z, q0, b), pt(x, z, q0, b)
    )
