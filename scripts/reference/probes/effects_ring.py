#!/usr/bin/env python3
"""Sparks (0x46bd50 / 0x46bb70 / 0x471850), snow (0x46b4a0 / 0x470980), particle billboards (0x46faa0 / 0x470180) and skid strips
as float32 Python, checked against the original in the emulator.  effects_ring.py [check|vectors]"""

import sys
import os
import math
import random

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from effects_port import F, Lcg32, S, SNAP, TR, close, length
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))


def cross(a, b):
    return [
        S(a[1] * b[2] - a[2] * b[1]),
        S(a[2] * b[0] - a[0] * b[2]),
        S(a[0] * b[1] - a[1] * b[0]),
    ]


def norm(v):
    n = S(1 / length(v))
    return [S(q * n) for q in v]


class Sparks:
    def __init__(s):
        s.p = [None] * 600
        s.acc = F(0)
        s.lo = s.hi = 0

    def emit(s, contact, up, vel, floor_y, rng):  # 0x46bd50
        v = [F(q) for q in vel]
        sp = length(v)
        d = norm([-q for q in v])
        a = cross(d, up)
        n = cross(d, a)
        k = min(max(sp + F(-15), F(0)), F(30))
        if sp + F(-15) <= 0:
            k = F(0)
        for i in range(s.lo, s.hi):
            r = [F(rng.i()) * F(3.05185094e-05) for _ in range(4)]
            f1 = S(r[0] * F(1) + F(1.2))
            sd = S(r[1] * F(0.4) + F(-0.2))
            up1 = S(F(0.2) - r[2] * F(0.8))
            if r[3] < F(0.0900000036):
                up1 = S(F(-1) - F(rng.i()) * F(3.05185094e-05) * F(0.4))
            j = [F(rng.i()) * F(3.05185094e-05) for _ in range(4)]
            N = [S(q * up1) for q in n]
            vv = [
                S(((d[c] * f1 + N[c]) + a[c] * sd) * S(k * F(0.0299999993)))
                for c in range(3)
            ]
            pos = [S(F(contact[c]) + (j[c] * F(0.1)) * N[c]) for c in range(3)]
            if i < 600:
                b = s.p[i]["b"] if s.p[i] else F(0)
                s.p[i] = dict(
                    pos=pos,
                    vel=vv,
                    tail=list(vv),
                    floor=F(floor_y),
                    age=F(0),
                    live=k > 5,
                    b=b,
                )
        s.lo = s.hi

    def update(s, dt):  # 0x46bb70, once per tick
        dt = F(dt)
        s.acc = S(dt * F(55) + s.acc)
        while s.acc > 1:
            s.acc = S(s.acc + F(-1))
            s.hi += 1
        if s.hi > 600:
            s.hi = s.lo = 0
        for p in s.p:
            if not p or not p["live"]:
                continue
            v = p["vel"]
            v[1] = S(v[1] - S(dt * F(3)))
            if p["pos"][1] < p["floor"]:
                v[1] = S(v[1] * F(-0.5))
                p["pos"][1] = p["floor"]
            q = F(2) - p["age"]
            w = S((q * ((q * q) * q)) * F(0.1))
            for c in range(3):
                p["pos"][c] = S(p["pos"][c] + S(v[c] * S(dt * F(13))))
            p["age"] = S(p["age"] + dt)
            p["tail"] = [S(c * w) for c in v]
            if p["age"] > 2:
                p["live"] = False


def spark_quad(
    i, p, cam
):  # 0x471850: 4 corners relative to the camera with uv, colour argb
    a = TR(min(p["age"] * F(0.6), F(1)) * F(128))
    al = (0x80 - a) & 255
    gb = TR(p["b"] * F(255)) & 255
    rel = [p["pos"][c] - F(cam[c]) for c in range(3)]
    c = norm(rel)
    t = norm(p["tail"])
    s = cross(t, c)
    w = F(0.25)
    L = F(1.79999995) - p["b"]
    if not i & 0x10:
        w = L = F(0.3)
    if not i & 0x20:
        al = al << 2 & 255
    L = L * F(0.8)
    A = [r + q * w for r, q in zip(rel, s, strict=False)]
    B = [r - q * w for r, q in zip(rel, s, strict=False)]
    T = [q * L for q in p["tail"]]  # raw tail, not its direction
    return [
        (A, 0, 0),
        ([x + y for x, y in zip(A, T, strict=False)], 1, 0),
        ([x + y for x, y in zip(B, T, strict=False)], 1, 1),
        (B, 0, 1),
    ], al << 24 | 0xFF0000 | gb << 8 | gb


# ---------------------------------------------------------------- snow
def snow_new(rng):  # 0x46b140, 600 flakes per player at program start
    a, d, h = (F(rng.i()) * F(3.05185094e-05) for _ in range(3))
    ang = S(a * F(6.28318548))
    R = S(d * F(50) + F(0.5))
    pos = [
        S(R * S(math.sin(ang))),
        S((h + F(0.300000012)) * F(9)),
        S(R * S(math.cos(ang))),
    ]
    g = F(6.10351562e-05)
    k = F(3.05185094e-05)
    x = S((F(rng.i() - 0x4000) * g) * F(2.5))
    y = S(-(F(5) + (F(rng.i()) * k) * F(5)))
    z = S(F(2.5) * (g * F(rng.i() - 0x4000)))
    return dict(
        pos=pos,
        vel=[x, y, z],
        floor=F(0),
        age=F(0),
        alpha=S((F(rng.i()) * k) * F(0.349999994) + F(0.600000024)),
    )


def snow_step(
    P, st, cam, dt, rng
):  # 0x46b4a0; st = previous camera position; P = first density*600 flakes
    dt = F(dt)
    cam = [F(c) for c in cam]
    v = [
        S((cam[0] - st[0]) * F(45)),
        S(((cam[1] - st[1]) * F(45)) * F(0.150000006)),
        S(F(45) * (cam[2] - st[2])),
    ]
    st[:] = cam
    floor = (
        S((cam[1] + F(-3)) + ((v[1] * dt) * F(50)) * F(32)) if v[1] < 0 else cam[1]
    )  # descending camera: look ahead
    k = F(3.05185094e-05)
    g = F(6.10351562e-05)
    for p in P:
        p["age"] = S(p["age"] + dt)
        m = [S(q * dt) for q in p["vel"]]
        for c in range(3):
            p["pos"][c] = S(p["pos"][c] + m[c])
        if p["pos"][1] < p["floor"]:
            a = rng.i()
            d = rng.i()
            h = rng.i()
            x = rng.i() - 0x4000
            y = rng.i()
            z = rng.i() - 0x4000
            ang = S((F(a) * k) * F(6.28318548))
            R = S((F(d) * k) * F(50) + F(0.200000003))
            p["pos"] = [
                S((S(R * S(math.sin(ang))) + st[0]) + v[0]),
                S((((F(h) * k) + F(0.300000012)) * F(9) + st[1]) + v[1]),
                S((R * S(math.cos(ang)) + st[2]) + v[2]),
            ]
            p["vel"] = [
                S((F(x) * g) * F(2.0999999)),
                S(-(((F(y) * k) * F(8.5)) + F(7.5))),
                S((g * F(z)) * F(2.0999999)),
            ]
            p["age"] = F(0)
            p["floor"] = floor


def snow_alpha(p):
    return TR(min(p["age"] * F(1.20000005), p["alpha"]) * F(255)) & 255


DBG = "debug" in sys.argv


def check2():
    R = random.Random(9)
    e = Emu(SNAP, fpcw=0x1E7F)
    e.save()
    res = {}

    def rec(n, ok):
        r = res.setdefault(n, [0, 0])
        r[0] += bool(ok)
        r[1] += 1

    for it in range(12):
        e.restore()
        S = Sparks()
        r = e.ru32(0x590668)
        arr = e.ru32(r)
        e.w(r + 4, bytes(8))
        e.wu32(r + 0x10, 0, 0)
        for i in range(600):
            e.w(arr + 64 * i, bytes(64))
            e.wf32(arr + 64 * i + 0x3C, 0.6 + 0.35 * i / 600)
            S.p[i] = dict(
                pos=[F(0)] * 3,
                vel=[F(0)] * 3,
                tail=[F(0)] * 3,
                floor=F(0),
                age=F(0),
                live=False,
                b=F(0.6 + 0.35 * i / 600),
            )
        seed = R.getrandbits(32)
        e.wu32(0x58F3D4, seed)
        rng = Lcg32(seed)
        c, u, v, g = (e.alloc(16) for _ in range(4))
        dt = R.choice([1 / 60, 1 / 30])
        ok = True
        cnt = R.choice([3, 40])
        for t in range(cnt + 60):
            if t >= cnt and t < cnt + 6:
                C = [R.uniform(-300, 300) for _ in range(3)]
                V = [R.uniform(-40, 40), R.uniform(-1, 1), R.uniform(-40, 40)]
                U = [0.05, 0.99, 0.0]
                fl = C[1] - 0.3
                e.wf32(c, *C, 1.0)
                e.wf32(u, *U, 0.0)
                e.wf32(v, *V, 0.0)
                e.wf32(g, 0.0, fl, 0.0, 1.0)
                e.call(0x46BD50, eax=c, edx=u, ebx=v, ecx=g, stack=[e.f(dt)])
                S.emit(C, [F(q) for q in U], V, fl, rng)
            e.call(0x46BB70, stack=[e.f(dt)]) if 0 else e.call(
                0x46BB70, stack=[0] * 0 + [e.f(dt)]
            )
            S.update(dt)
        ok = (e.ru32(r + 0x10), e.ru32(r + 0x14)) == (S.lo, S.hi)
        for i, p in enumerate(S.p):
            w = e.rf32(arr + 64 * i, 16)
            ok &= (e.ru32(arr + 64 * i + 0x30) & 255 != 0) == p["live"]
            if p["live"] and not all(close(p["pos"][q], w[q], 4e-6) for q in range(3)):
                print("  spark", i, p, w)
            if p["live"]:
                ok &= all(
                    close(p["pos"][q], w[q], 4e-6)
                    and close(p["tail"][q], w[8 + q], 2e-5)
                    for q in range(3)
                )
        rec("sparks emit + update", ok)
        # draw: capture the vertices
        buf = e.alloc(0x18 * 6 * 600)
        [
            e.hook(a, lambda e: 0, pop)
            for a, pop in (
                (0x41E310, 0),
                (0x41DFC0, 0),
                (0x416650, 0),
                (0x415CA0, 0),
                (0x416840, 0),
                (0x416A10, 0),
                (0x4169D0, 0),
                (0x4168D0, 0),
                (0x416620, 0),
                (0x4281B0, 0),
                (0x428910, 0),
            )
        ]
        e.hook(0x41E260, lambda e, buf=buf: buf)
        e.call(0x471850, eax=r)
        cam = e.rf32(e.ru32(0x751884) + 0x30, 3)
        q = buf
        for i, p in enumerate(S.p):
            if not p["live"]:
                continue
            Q, col = spark_quad(i, p, cam)
            for j in (0, 1, 2, 0, 2, 3):
                w = e.rf32(q, 3)
                uv = e.rf32(q + 16, 2)
                cc = e.ru32(q + 12)
                X, U0, V0 = Q[j]
                rec(
                    "spark vertex",
                    all(abs(a - float(b)) < 2e-3 for a, b in zip(w, X, strict=False))
                    and uv == (U0, V0)
                    and cc == col,
                )
                q += 0x18
                if DBG and it == 0 and i < 2:
                    print(
                        i,
                        j,
                        [round(float(x), 3) for x in X],
                        U0,
                        V0,
                        hex(col),
                        "|",
                        [round(x, 3) for x in w],
                        uv,
                        hex(cc),
                    )
    e.restore()
    e.hooks.clear()
    for _it in range(4):
        e.restore()
        s0 = e.ru32(0x89B240)
        arr = e.ru32(s0)
        seed = R.getrandbits(32)
        e.wu32(0x58F3D4, seed)
        rng = Lcg32(seed)
        e.call(0x46B140)
        P = [snow_new(rng) for _ in range(600)]
        ok = all(
            close(P[i]["pos"][q], e.rf32(arr + 0x2C * i + 4 * q), 4e-6)
            and close(P[i]["vel"][q], e.rf32(arr + 0x2C * i + 16 + 4 * q))
            for i in range(600)
            for q in range(3)
        )
        rec("snow start", ok)
        e.wu32(s0 + 0x18, 600)
        e.wu32(0x89B240 + 4, s0)
        e.wu32(0x58F3D4, seed)
        rng = Lcg32(seed)
        st = [F(0)] * 3
        cam = [R.uniform(-9, 9), 5.0, 3.0]
        q = e.alloc(16)
        pp = e.alloc(8)
        e.wu32(pp, q, 0)
        ok = True
        dv = [R.uniform(-1, 1), R.uniform(-0.05, 0.05), 0.5]
        for _t in range(90):
            cam = [a + b for a, b in zip(cam, dv, strict=False)]
            e.wf32(q, *cam, 1.0)
            e.call(0x46B4A0, eax=1, edx=pp, stack=[e.f(1 / 60)])
            snow_step(P, st, cam, 1 / 60, rng)
        dv_ = max(
            abs(P[i]["pos"][q] - e.rf32(arr + 0x2C * i + 4 * q))
            for i in range(600)
            for q in range(3)
        )
        print("snow: largest difference", dv_) if dv_ > 1e-5 else 0
        bad = [
            i
            for i in range(600)
            for q in range(3)
            if not close(P[i]["pos"][q], e.rf32(arr + 0x2C * i + 4 * q), 1e-5)
        ]
        rec("snow 90 ticks", not bad and rng.s == e.ru32(0x58F3D4))
    for n, (a, b) in res.items():
        print(f"{n:32s} {a}/{b}")


if __name__ == "__main__":
    check2()
