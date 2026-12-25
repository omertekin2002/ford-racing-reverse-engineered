#!/usr/bin/env python3
"""Particle billboards: runs the ORIGINAL 0x46faa0 + 0x470180 on the particles of a race snapshot moved in front of the camera,
captures states and vertices, compares with the formulas of docs/original/effects.md section 5.  effects_billboard.py [dump]"""

import sys
import os
import random
import struct

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from effects_port import F, Orig, TR, colour

H = os.path.dirname(os.path.abspath(__file__))


def main():
    ORIG = Orig()
    e = ORIG.e
    fx = ORIG.effects()
    R = random.Random(3)
    near = e.rf32(0x5B2D24)
    pr = e.rf32(e.ru32(0x58F6B0), 2)
    rect = e.rf32(0x73A470, 4)
    print(
        "projection",
        pr,
        "rect",
        rect,
        "near",
        near,
        "depth",
        struct.unpack("<2d", e.r(0x73A4B8, 16)),
    )
    camp = e.ru32(0x751884)
    cam = [[F(q) for q in e.rf32(camp + 16 * i, 3)] for i in range(4)]
    log = []
    buf = e.alloc(0x1C * 6 * 600)
    st = {"n": 0, "ord": 0, "bad": 0}
    view = e.rf32(0x753640, 16)
    names = {
        0x415CA0: "depth",
        0x416840: "rs",
        0x416A10: "tss",
        0x4169D0: "smp",
        0x4168D0: "tex",
    }
    for a in (0x41E310, 0x416650, 0x416620, 0x4281B0, 0x428910):
        e.hook(a, lambda e: 0)
    for a, n in names.items():
        e.hook(
            a,
            lambda e, n=n: (
                log.append((n, e.reg("eax"), e.reg("edx"), e.reg("ebx"), e.reg("ecx"))),
                0,
            )[1],
        )
    e.hook(0x41E260, lambda e: (log.append(("lock",)), buf)[1])
    e.hook(0x41DFC0, lambda e: (log.append(("draw", e.reg("edx"), e.reg("ebx"))), 0)[1])
    for it in range(200):
        e.save() if it == 0 else e.restore()
        del log[:]
        x = R.choice(fx)
        g = e.alloc(0x60)
        em = e.alloc(0xB0)
        p = e.alloc(0x50)
        e.w(g, bytes(0x60))
        e.w(em, bytes(0xB0))
        e.w(p, bytes(0x50))
        e.wu32(g, em, p)
        e.wu32(em + 4, x["i"] << 1 | 1)
        e.wu32(em + 0xAC, g)
        e.wu32(0x590684, g)
        z = R.uniform(1, 60)
        sx, sy = R.uniform(-0.7, 0.7) * z, R.uniform(-0.5, 0.5) * z
        w = [
            cam[3][i] + F(sx) * cam[0][i] + F(sy) * cam[1][i] + F(z) * cam[2][i]
            for i in range(3)
        ]
        size = R.uniform(0.1, 6)
        t = R.random()
        c0, c1 = x["c0"][0] | R.getrandbits(24), x["c1"][0] | R.getrandbits(24)
        e.wf32(p, *[float(q) for q in w], 1.0)
        e.wf32(p + 0x30, t, 1, 1, 0, size)
        e.wu32(p + 0x20, c0, c1, em)
        ty = (1 if x["add"] else 0) if x["zwrite"] else 2 if x["add"] else 3
        e.w(p + 0x2C, bytes([x["slot"], 0, ty]))
        e.wu32(p + 0x48, x["growth"] | x["colour"] << 8 | x["fade"] << 16)
        e.wf32(g + 8, *[float(q) for q in w], 1.0, 10.0)
        e.call(0x46FAA0)
        e.call(0x470180)
        d = [w[i] - cam[3][i] for i in range(3)]
        V = [
            F(F(d[0] * F(view[i]) + d[1] * F(view[4 + i])) + d[2] * F(view[8 + i]))
            for i in range(3)
        ]
        W = F(rect[2]) - F(rect[0])
        px = F(2) * F(size) * F(pr[0]) / V[2]
        q = dict(c0=c0, c1=c1, t=F(t))
        c = colour(q, x, 0, 0, 0)
        vis = px <= W
        if vis and px > W * F(0.75):
            c[3] = TR(F(c[3]) * ((W - px) / (W - W * F(0.75))))
        if vis and x["name"] == "MIST" and V[2] < 50:
            c[3] = TR(F(c[3]) * min(max(V[2] * F(1 / 50), F(0)), F(1)))
        if c[3] < 8:
            vis = False
        inv = F(1) / V[2]
        h = F(pr[1]) * F(size) * inv
        X = F(pr[0]) * V[0] * inv + (F(rect[0]) + (F(rect[2]) - F(rect[0])) * F(0.5))
        Y = (F(0.5) * (F(rect[3]) - F(rect[1])) + F(rect[1])) - F(pr[1]) * V[1] * inv
        if (
            X + h < rect[0]
            or X - h > rect[2]
            or Y + h < rect[1]
            or Y - h > rect[3]
            or V[2] < near
        ):
            vis = False
        n = sum(entry[2] for entry in log if entry[0] == "draw") // 2
        st["n"] += 1
        if n != int(vis):
            st["bad"] += 1
            print("visibility", x["name"], n, vis, float(px), c, X, Y, h)
            continue
        if not n:
            continue
        m = F(c[3]) * F(0.00392156886) if ty == 2 else F(1)
        top = [TR(F(q) * m) for q in c[:3]]
        bot = [TR((F(q) * m) * F(0.5)) for q in c[:3]]
        vs = [
            (
                e.rf32(buf + 0x1C * i, 4),
                e.r(buf + 0x1C * i + 16, 4),
                e.rf32(buf + 0x1C * i + 20, 2),
            )
            for i in range(6)
        ]
        if it < 3 or "dump" in sys.argv:
            print(
                x["name"],
                "z",
                float(V[2]),
                "size",
                size,
                "x,y,half",
                float(X),
                float(Y),
                float(h),
                "bgra",
                c,
                "top",
                top,
                "bot",
                bot,
            )
            [print("   ", v[0], list(v[1]), v[2]) for v in vs]
            print(
                "   ", [entry for entry in log if entry[0] != "tss"][-14:]
            ) if it < 3 else 0
        ok = all(
            abs(v[0][0] - float(X + (h if v[2][0] else -h))) < 0.01
            and abs(v[0][1] - float(Y + (h if v[2][1] else -h))) < 0.01
            and list(v[1]) == (bot if v[2][1] else top) + [c[3]]
            for v in vs
        )
        if not ok:
            st["bad"] += 1
            print("vertex", x["name"], top, bot, [list(v[1]) for v in vs])
    print(st)


main()
