#!/usr/bin/env python3
"""The parts the other effects probes do not cover, as float32 Python checked against the original code in the emulator:
skid strips 0x517e60, falling leaf boxes 0x46c480/0x46cc10, boost flame 0x4e06b0, exhaust smoke 0x4dca60, speed streaks 0x44d850/0x44d960/0x44da60,
boost blur table 0x45d010 and wedges 0x45d700, low-speed sparks 0x46bd50, half particles for two humans.   effects_rest.py [vectors]"""

import sys
import os

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H)
from effects_ring import *

K = F(3.05185094e-05)
V = "vectors" in sys.argv


def r15(g):
    return g.i() * K


def frac(x):
    x = S(x)
    return (
        x - math.trunc(x)
    )  # 0x42acd0: x - (integer x rounded by the FPU mode); the game runs with round toward zero


# ---------------------------------------------------------------- blur
def blur_table():
    T = []
    for j in range(32):
        g = S(j * F(0.0322580636) * F(0.760854483) + F(0.0122718466))
        t = S(math.tan(g))
        n = 1 / math.sqrt(t * t + 1)
        c, s = S(n / 32), S(t * n / 32)
        cl = lambda v: min(max(v, F(0)), F(1))
        o = [cl(S(1 - s)), cl(S(t + c)), cl(S(1 + s)), cl(S(t - c))]
        T.append([j, o + [S(q * F(0.1 if j & 1 else 0.2)) for q in o]])
    g = Lcg32(1)
    for n in range(32):
        k = g.i() % 32
        T[n], T[k] = T[k], T[n]
    return T


def blur_wedge(
    o, n, time, F_, rect, W, H_
):  # list of 4 mirrored quads: (x, y, u, v, alpha)
    a = TR((F(1) - o[1] * o[1]) * S(frac(n / 32 + F(time)) * F(F_)) * F(255)) & 255
    if a < 32:
        return []
    x0, y0, x1, y1 = rect
    cx, cy, hx, hy = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2
    return [
        [
            (
                cx + p * sx * hx,
                cy + q * sy * hy,
                (cx + p * sx * hx) / W,
                (cy + q * sy * hy) / H_,
                a if i < 2 else a >> 2,
            )
            for i, (p, q) in enumerate(
                ((o[0], o[1]), (o[2], o[3]), (o[4], o[5]), (o[6], o[7]))
            )
        ]
        for sx, sy in ((1, 1), (1, -1), (-1, 1), (-1, -1))
    ]


# ---------------------------------------------------------------- streaks
def streaks_new(g):
    S = []
    for i in range(42):
        a, b = r15(g), r15(g)
        a, b = (b, a) if i & 1 else (a, b)
        S.append(None)
        S[i] = [i & 1, None, None, a, b]
    return S


def streak_step(s, dt):  # s = [rising, scroll, fade]
    s[1] = frac(s[1] + F(dt) * F(1.5))
    d = S(F(dt) * F(3))
    if s[0]:
        s[2] = S(s[2] + d)
        if s[2] >= 1:
            s[2] = F(1) - frac(s[2])
            s[0] = 0
    else:
        s[2] = S(s[2] - d)
        if s[2] <= 0:
            s[2] = -frac(s[2])
            s[0] = 1


# ---------------------------------------------------------------- leaf boxes
def leaf_new(c, X, Y, Z, g):
    g.i()
    a = [r15(g) for _ in range(4)]
    b = [r15(g) for _ in range(4)]
    d = [r15(g) for _ in range(4)]
    h = F(-0.5)
    p = [
        S(
            S(S(c[i] + (a[i] + h) * X[i]) + (b[i] * F(2) + F(-0.6)) * Y[i])
            + (d[i] + h) * Z[i]
        )
        for i in range(3)
    ]
    q = F(6.10351562e-05)
    x = (F(g.i() - 0x4000) * q) * F(2.5) * F(0.9)
    y = -(r15(g) * F(5) + F(5)) * F(0.25)
    z = (F(g.i() - 0x4000) * q) * F(2.5) * F(0.9)
    g.i()  # last: a brightness nothing reads
    return [p, [S(x), S(y), S(z)], F(0)]


def leaf_box_step(L, c, X, Y, Z, g, dt):
    dt = F(dt)
    lim = S(c[1] + F(-11.5))
    for l in L:
        if lim - r15(g) > l[0][1]:
            a = [r15(g) for _ in range(4)]
            b = [r15(g) for _ in range(4)]
            d = [r15(g) for _ in range(4)]
            h = F(-0.5)
            l[0] = [
                S(
                    S(S(c[i] + (a[i] + h) * X[i]) + (F(2) - b[i] * F(0.3)) * Y[i])
                    + (d[i] + h) * Z[i]
                )
                for i in range(3)
            ]
            l[2] = F(0)
        l[2] = S(l[2] + dt)
        l[0] = [S(l[0][i] + l[1][i] * dt) for i in range(3)]


# ---------------------------------------------------------------- skid strips
class Skid:
    def __init__(s):
        s.kind = 0
        s.timer = F(0)
        s.strips = []
        s.open = None

    def call(s, kind, pos, h, N, X, fwd, d, ground, width, L, g, dt):
        if kind == 0 and s.kind == 0:
            return
        half = S(F(width) * F(0.6 if kind == 2 else 0.5))
        v = F(0.5)  # note: kind 0 (closing) uses .5
        if kind == 2:
            n = norm([L[2], F(0), -L[0]])
            v = (d[0] * n[0] + d[2] * n[2]) * F(0.5) + F(0.5)
        side = cross(cross(N, X), N)
        k = half * N[1]
        base = [pos[0], S(F(h) + F(0.02)), pos[2]]
        face = abs(d[0] * fwd[0] + d[1] * fwd[1] + d[2] * fwd[2])
        A = [S(base[i] + side[i] * k) for i in range(3)]
        B = [S(base[i] - side[i] * k) for i in range(3)]

        def add(a, rgb):
            s.open["p"].append((A, B, a << 24 | rgb, v))
            return len(s.open["p"]) < 8

        def new(kd, a, rgb):
            s.open = dict(kind=kd, p=[], rgb=rgb)
            s.strips.append(s.open)
            add(a, rgb)
            s.kind = kd
            s.timer = F(0)

        def close():
            add(0, s.open["rgb"])
            s.kind = 0
            s.timer = F(0)

        if kind == 0:
            close()
            return
        if kind != s.kind:
            if s.kind:
                close()
            c = 0
            if kind == 2:
                for sh in (16, 8, 0):
                    c |= ((ground >> sh & 255) // 2 + 128) << sh
            new(kind, 0, c)
            return
        face = S(face)
        a = TR((g.r() * F(64) + F(96)) * face) if kind == 1 else TR(face * F(64))
        a &= 255
        if s.timer <= 0:
            s.timer = F(0.0666666701)
            if not add(a, s.open["rgb"]):
                new(kind, a, s.open["rgb"])
        else:
            q = s.open["p"][-1]
            s.open["p"][-1] = (A, B, q[2], q[3])
            s.timer = S(s.timer - F(dt))


def main():
    R = random.Random(4)
    e = Emu(SNAP, fpcw=0x1E7F)
    e.save()
    res = {}

    def rec(n, ok):
        r = res.setdefault(n, [0, 0])
        r[0] += bool(ok)
        r[1] += 1

    # blur table: from the pristine exe, and the live one of the snapshot
    T = blur_table()
    t = e.ru32(0x58FCBC)
    live = [e.rf32(t + 32 * i, 8) for i in range(32)]
    for i in range(32):
        rec(
            "blur table and shuffle (running game)",
            all(close(a, b, 1e-6) for a, b in zip(T[i][1], live[i])),
        )
    if V:
        print("blur order of j:", [q[0] for q in T])
    buf = e.alloc(0x1C * 6 * 200)
    e.hook(0x41E260, lambda e: buf)
    for a in (0x45D390, 0x41E310, 0x45DA20):
        e.hook(a, lambda e: 0)
    for it in range(60):
        e.restore()
        f_, tm = R.random(), R.uniform(0, 100)
        e.wu32(0x58FCB0, 1)
        e.wu32(0x58FCB4, 1)
        e.call(0x45D550, stack=[e.f(tm), e.f(f_)])
        rect = e.rf32(0x73A470, 4)
        W, Hh = e.ru32(0x5B34A4), e.ru32(0x5B34A8)
        q = buf
        ok = True
        cnt = 0
        for n in range(32):
            Q = blur_wedge(T[n][1], n, tm, f_, rect, W, Hh)
            for quad in Q:
                got = [
                    (
                        e.rf32(q + 28 * i, 2) + e.rf32(q + 28 * i + 20, 2),
                        e.ru32(q + 28 * i + 16),
                    )
                    for i in range(4)
                ]
                q += 28 * 4
                cnt += 4
                ok &= sorted(
                    (
                        round(float(x[0]), 1),
                        round(float(x[1]), 1),
                        x[4] << 24 | 0x868686,
                    )
                    for x in quad
                ) == sorted(
                    (round(g[0][0], 1), round(g[0][1], 1), g[1]) for g in got
                ) or all(
                    min(
                        abs(x[0] - g[0][0])
                        + abs(x[1] - g[0][1])
                        + 640 * abs(x[2] - g[0][2])
                        + 480 * abs(x[3] - g[0][3])
                        + (g[1] != x[4] << 24 | 0x868686)
                        for g in got
                    )
                    < 0.02
                    for x in quad
                )
        rec("blur wedges", ok and cnt == e.ru32(0x58FCC8))
    e.hooks.clear()
    # streaks
    for it in range(20):
        e.restore()
        sd = R.getrandbits(32)
        e.wu32(0x58F3D4, sd)
        g = Lcg32(sd)
        e.call(0x44D850)
        S = []
        for i in range(42):
            a, b = r15(g), r15(g)
            got = (
                e.ru32(0x872D90 + 4 * i),
                e.rf32(0x872E38 + 4 * i),
                e.rf32(0x872EE0 + 4 * i),
            )
            if i == 0 and it == 0 and V:
                print("streak 0", got, float(a), float(b))
            sc, fd = b * F(0.25) + a * F(0.5), None
            S.append([got[0], F(got[1]), F(got[2])])
            rec(
                "streak start",
                got[0] == (i & 1) and 0 <= got[1] <= 1 and 0 <= got[2] <= 1,
            )
        dt = R.choice([1 / 60, 1 / 30])
        for t in range(200):
            e.call(0x51A470, stack=[e.f(dt)])
            [streak_step(s, dt) for s in S]
        rec(
            "streak motion 200 ticks",
            all(
                e.ru32(0x872D90 + 4 * i) == s[0]
                and close(e.rf32(0x872E38 + 4 * i), s[1], 1e-5)
                and close(e.rf32(0x872EE0 + 4 * i), s[2], 1e-5)
                for i, s in enumerate(S)
            ),
        )
        out = []
        e.hook(0x44DF10, lambda e: 0)
        e.hook(0x41BAD0, lambda e: (out.append(e.r(e.reg("eax"), 0x100)), 0)[1])
        st = R.uniform(0.1, 1)
        col = 0xFFFFFFFF
        x0, y0, x1, y1 = 0.0, 0.0, 640.0, 480.0
        e.call(
            0x44DD80,
            stack=[
                e.f(x0),
                e.f(y0),
                e.f(x1),
                e.f(y1),
                e.f(320.0),
                e.f(240.0),
                0xFF3F3F3F,
                col,
                e.f(st),
            ],
        )
        e.hooks.clear()
        n = 0
        ok = True
        cx, cy, rad = 320.0, 240.0, 80.0
        for i, s in enumerate(S):
            if s[2] <= 0:
                continue
            w, h = 640 / 12, 480 / 9
            P0, P1, m = (
                ((i * w, 0), (i * w + w, 0), 1)
                if i < 12
                else ((640, (i - 12) * h), (640, (i - 11) * h), 1)
                if i < 21
                else (((i - 21) * w, 480), ((i - 20) * w, 480), (abs(i - 27) / 6) ** 2)
                if i < 33
                else ((0, (i - 33) * h), (0, (i - 32) * h), 1)
            )
            q = out[n]
            n += 1
            fv = lambda o: struct.unpack_from("<f", q, o)[0]
            vs = [
                (
                    fv(0x40 * j + 0x10),
                    fv(0x40 * j + 0x14),
                    fv(0x40 * j + 0x18),
                    fv(0x40 * j + 0x1C),
                    fv(0x40 * j + 0xC),
                    struct.unpack_from("<I", q, 0x40 * j + 0x30)[0],
                )
                for j in range(4)
            ]
            if it == 0 and i in (0, 1) and V:
                print("streak quad", i, "state", [float(z) for z in s], "strength", st)
                [
                    print("   ", struct.unpack_from("<16f", q, 0x40 * j))
                    for j in range(4)
                ]
            inn = []
            for p in (P0, P1):
                l = math.hypot(p[0] - cx, p[1] - cy)
                inn.append((cx + (p[0] - cx) / l * rad, cy + (p[1] - cy) / l * rad))
            I = float(s[2]) * st * m
            cr = lambda c: TR(c * I)
            A, B = (0, 1) if not 0 else (1, 0)
            allf = [struct.unpack_from("<16f", q, 0x40 * j) for j in range(4)]
            pts = [(f[4], f[5]) for f in allf]
            exp = [P0, P1, inn[0], inn[1]]
            good = all(
                min(abs(a[0] - b[0]) + abs(a[1] - b[1]) for b in pts) < 0.02
                for a in exp
            )
            ok &= good
            va, vb = (1.0, 0.0) if not i & 1 else (0.0, 1.0)
            for p, u, v, c in (
                (P0, s[1], va, 255),
                (P1, s[1], vb, 255),
                (inn[0], s[1] + 1, va, 63),
                (inn[1], s[1] + 1, vb, 63),
            ):
                j = min(
                    range(4),
                    key=lambda j: abs(pts[j][0] - p[0]) + abs(pts[j][1] - p[1]),
                )
                b = q[0x40 * j + 0x30 : 0x40 * j + 0x33]
                ok &= (
                    abs(allf[j][6] - float(u)) < 1e-4
                    and allf[j][7] == v
                    and all(abs(z - TR(c * I)) <= 1 for z in b)
                    and allf[j][3] == (1.0 if c == 255 else 0.25)
                )
        rec("streak quads", ok and n == len(out))
    # leaf boxes
    for it in range(20):
        e.restore()
        sd = R.getrandbits(32)
        e.wu32(0x58F3D4, sd)
        g = Lcg32(sd)
        c = [F(R.uniform(-900, 900)) for _ in range(3)]
        an = R.uniform(-3, 3)
        s = [R.uniform(5, 40) for _ in range(3)]
        X, Y, Z = (
            [F(math.cos(an) * s[0]), F(0), F(-math.sin(an) * s[0])],
            [F(0), F(s[1] / 4), F(0)],
            [F(math.sin(an) * s[2]), F(0), F(math.cos(an) * s[2])],
        )
        b = 0x89B2F0
        e.wu32(0x590680, 1)
        ar = e.alloc(0x2000)
        e.wu32(b + 0x50, ar)
        for o, v in ((0x10, c), (0x20, X), (0x30, Y), (0x40, Z)):
            e.wf32(b + o, *[float(q) for q in v], 0.0)
        e.call(0x46C480, eax=0)
        L = [leaf_new(c, X, Y, Z, g) for _ in range(128)]
        same = lambda eps: (
            g.s == e.ru32(0x58F3D4)
            and all(
                close(L[i][0][k], w[k], eps) and close(L[i][1][k], w[4 + k], eps)
                for i in range(128)
                for w in [e.rf32(ar + 64 * i, 16)]
                for k in range(3)
            )
        )
        rec("leaf box start", same(2e-6))
        cam = e.alloc(16)
        pp = e.alloc(8)
        e.wu32(pp, cam, 0)
        d = R.choice([10, 100, 119, 121])
        e.wf32(cam, float(c[0]) + d, float(c[1]), float(c[2]), 1.0)
        dt = R.choice([1 / 60, 1 / 20])
        for t in range(150):
            e.call(0x46CC10, eax=pp, edx=2, stack=[e.f(dt)])
            if d < 120:
                leaf_box_step(L, c, X, Y, Z, g, dt)
        rec(
            "leaf box 150 ticks",
            same(1e-5)
            and all(
                close(L[i][2], e.rf32(ar + 64 * i + 0x38), 1e-5)
                for i in range(128)
                if d < 120
            ),
        )
    # skids: wheels sliding along a path on the snapshot's track
    cars = e.ru32(0x594AF0)
    m = e.ru32(cars + 0x10) + 0x20
    ph = e.ru32(m)
    P = e.rf32(e.ru32(ph + 0x2C) + 0x580, 3)
    L = [F(q) for q in e.rf32(e.ru32(0x898FF0), 3)] if 0 else None
    lp = e.alloc(16)
    for it in range(40):
        e.restore()
        W, phy, wh, whx, fx, gc, ty, mo = (
            e.alloc(n) for n in (0x60, 0x100, 0x440, 0x40, 0x40, 0x40, 0x40, 8)
        )
        e.wu32(mo, phy)
        e.wu32(phy + 0x9C, wh)
        i = R.randrange(4)
        e.wu32(wh + 0x10C * i + 0x100, whx)
        e.wu32(W + 4, mo)
        e.wu32(W + 0x30, i)
        e.wu32(W + 0x3C, fx, ty)
        e.wu32(fx, 0, 0, 0, 0, gc)
        e.wf32(ty + 0x30, 0.245)
        an = R.uniform(-3, 3)
        Xa = [F(math.cos(an)), F(0.02), F(-math.sin(an))]
        Fa = [F(math.sin(an)), F(0), F(math.cos(an))]
        N = norm([F(R.uniform(-0.2, 0.2)), F(1), F(R.uniform(-0.2, 0.2))])
        e.wf32(whx, *[float(q) for q in Xa], 0.0)
        e.wf32(whx + 0x20, *[float(q) for q in Fa], 0.0)
        dt = e.rf32(0x8E3550)
        sd = R.randrange(65536)
        e.wu32(0x899220, sd)
        g = Lcg16(sd)
        S = Skid()
        gr = R.getrandbits(32)
        e.wu32(W + 0x28, gr)
        start = e.ru32(0x8B09A4)
        q = e.alloc(16)
        da = R.uniform(-3, 3)
        D = [F(math.sin(da)), F(0), F(math.cos(da))]
        e.wf32(W + 0x18, *[float(z) for z in D], 0.0)
        if L is None:
            # light direction: what 0x45e720 returns (ESI = out)
            from unicorn.x86_const import UC_X86_REG_ESI

            e.u.reg_write(UC_X86_REG_ESI, lp)
            e.call(0x45E720)
            L = [F(z) for z in e.rf32(lp, 3)]
        kind = R.choice([1, 2])
        for t in range(R.choice([12, 70, 130])):
            if R.random() < 0.03:
                kind = R.choice([0, 1, 2])
            pos = [
                F(P[0] + t * 0.1 * float(D[0])),
                F(P[1]),
                F(P[2] + t * 0.1 * float(D[2])),
            ]
            h = pos[1]
            e.wf32(W + 8, *[float(z) for z in pos], 1.0)
            e.wf32(gc + 0x24, float(h), *[float(z) for z in N], 0.0)
            e.call(0x517E60, eax=W, edx=kind)
            S.call(kind, pos, h, N, Xa, Fa, D, gr, 0.245, L, g, dt)
        n = (e.ru32(0x8B09A4) - start) % 800
        ok = n == len(S.strips) and g.s == e.ru32(0x899220)
        for j, s in enumerate(S.strips):
            a = 0x89F4C0 + 0x58 * ((start + j) % 800)
            ok &= e.ru32(a + 0x34) == s["kind"] and e.ru32(a + 0x30) == 2 * len(s["p"])
            v = 0x7BA550 + 0x18 * e.ru32(a + 0x4C)
            for A, B, c, tv in s["p"]:
                for pt, u in ((A, 0.0), (B, 1.0)):
                    w = e.rf32(v, 6)
                    ok &= (
                        all(close(pt[k], w[k], 3e-6) for k in range(3))
                        and e.ru32(v + 12) == c
                        and w[4] == u
                        and close(tv, w[5], 1e-5)
                    )
                    v += 0x18
        rec("skid strips", ok)
    # boost flame, exhaust smoke
    for it in range(100):
        e.restore()
        car, cd, mo, phy, body, wh = (
            e.alloc(n) for n in (8, 0x400, 0x200, 0x100, 0x600, 0x440)
        )
        e.w(cd, bytes(0x400))
        e.wu32(car, 0, cd)
        e.wu32(cd + 0xC0, mo)
        e.wu32(mo, phy)
        e.w(phy, b"\1\1\1\1")
        e.wu32(phy + 0x2C, body)
        e.wu32(phy + 0x9C, wh)
        f_ = R.choice([0.0, R.random()])
        e.wf32(cd + 0x220, f_)
        Pb = [R.uniform(-500, 500) for _ in range(3)]
        e.wf32(body + 0x580, *Pb, 1.0)
        of = [[R.uniform(-2, 2) for _ in range(3)] for _ in range(4)]
        [e.wf32(wh + 0x10C * i + 0x50, *of[i], 0.0) for i in range(4)]
        em = [e.alloc(0xB0) for _ in range(2)]
        for q in em:
            e.w(q, bytes(0xB0))
            e.wu32(q + 0x88, 1, 1, 1)
        e.wu32(cd + 0x308, *em)
        sd = R.getrandbits(32)
        e.wu32(0x59261C, sd)
        g = Lcg32(sd)
        e.call(0x4E06B0, eax=car)
        a, b = r15(g) * F(0.015) + F(0.06), r15(g) * F(0.025) + F(0.25)
        rec(
            "boost flame",
            all(
                (e.ru32(q) == 0)
                if f_ == 0
                else e.ru32(q) == 1
                and all(
                    close(F(Pb[k]) + F(of[2 + j][k]), e.rf32(q + 8 + 4 * k))
                    for k in range(3)
                )
                and close(a, e.rf32(q + 0x54))
                and close(b, e.rf32(q + 0x60))
                and e.ru32(q + 0x6C) == TR(F(f_) * F(192)) << 24 | 0xFFFFFF
                and e.ru32(q + 0x78) == TR(F(f_) * F(32)) << 24 | 0x4DA4C2
                and e.rf32(q + 0x38) == 0
                for j, q in enumerate(em)
            ),
        )
        ob, dat, eng, pt = (e.alloc(n) for n in (0x100, 0x200, 0x40, 0x40))
        vis, op = R.choice([1, 1, 1, 0]), R.choice([255, 129, 128, 200])
        e.wu32(cd + 0xC4, ob)
        e.wu32(ob + 0x70, op << 16 | vis)
        e.wu32(cd + 0x80, 1)
        e.wu32(cd + 0x208, dat)
        e.wu32(dat + 0x1A8, eng)
        e.wf32(eng + 0x30, 7000.0)
        rpm = R.uniform(800, 7000)
        sp = R.uniform(-13, 13)
        e.wf32(cd + 0xD4, sp)
        e.wf32(cd + 0xDC, rpm)
        cl = R.random()
        e.wf32(mo + 0x94, cl)
        ang = R.uniform(-3, 3)
        M = [
            [math.cos(ang), 0, -math.sin(ang)],
            [0, 1, 0],
            [math.sin(ang), 0, math.cos(ang)],
        ]
        [e.wf32(cd + 0x14 + 16 * i, *M[i], 0.0) for i in range(3)]
        e.wf32(cd + 0x44, *Pb, 1.0)
        vel = [R.uniform(-5, 5) for _ in range(3)]
        e.wf32(cd + 0x54, *vel, 0.0)
        e.wu32(cd + 0x21C, 1)
        e.wu32(cd + 0x25C, pt)
        lo = [R.uniform(-2, 2) for _ in range(3)]
        e.wf32(pt + 4, *lo)
        e.wf32(pt + 0x10, 0, 0, 0)
        q = em[0]
        e.w(q, bytes(0xB0))
        e.wu32(q + 0x88, 1, 1, 1)
        e.wu32(cd + 0x2F4, q)
        e.call(0x4DCA60, eax=car)
        on = vis and op > 128 and abs(sp) < 10
        if not on:
            rec("exhaust smoke", e.ru32(q) == 0)
            continue
        r_ = rpm / 7000
        k = 4 * (1 if cl > 0.5 else r_)
        v = [M[2][i] * k + vel[i] for i in range(3)]
        v[1] = 1 - r_
        w = e.rf32(q, 0x20)
        rec(
            "exhaust smoke",
            e.ru32(q) == 1
            and all(
                abs(w[10 + i] * w[14] - v[i]) < 1e-4
                and abs(w[2 + i] - (Pb[i] + sum(lo[j] * M[j][i] for j in range(3))))
                < 1e-3
                for i in range(3)
            )
            and abs(w[17] - (r_ * 5 + 9)) < 1e-4
            and abs(w[16] - (1 - r_) * 0.5) < 1e-5,
        )
    # sparks below 15 m/s still use up the saved entries
    r = e.ru32(0x590668)
    for sp in (3.0, 14.0, 19.0, 21.0):
        e.restore()
        e.wu32(r + 0x10, 0, 200)
        a, b, c, d = (e.alloc(16) for _ in range(4))
        e.wf32(b, 0, 1, 0, 0)
        e.wf32(c, sp, 0, 0, 0)
        ar = e.ru32(r)
        e.call(0x46BD50, eax=a, edx=b, ebx=c, ecx=d, stack=[e.f(1 / 60)])
        rec(
            "sparks: entries used at any speed, alive only above 20",
            e.ru32(r + 0x10) == 200
            and all(e.ru32(ar + 64 * i + 0x30) == int(sp > 20) for i in range(200)),
        )
    # two humans: share 0.5
    for share, want in ((1.0, 16), (0.5, 8)):
        e.restore()
        e.call(0x469860, stack=[e.f(share)])
        gp = e.alloc(0x60)
        em = e.alloc(0xB0)
        e.w(gp, bytes(0x60))
        e.w(em, bytes(0xB0))
        e.wu32(gp, em)
        e.wu32(gp + 0x20, 1)
        e.wu32(0x590684, gp)
        fx = {x["name"]: x for x in Orig.effects(type("o", (), dict(e=e))())}["FIRE"]
        e.call(0x46D7C0, eax=gp, edx=fx["i"] << 1 | 1)
        e.wf32(0x89C470, 0.0)
        e.call(0x46DC30, eax=em)
        free = e.ru32(0x89C4A0)
        for t in range(4):
            e.wf32(em + 0x3C, 0.0)
            e.call(0x46DC60, stack=[e.f(0.25), 0, 0])
        rec("particle share %g" % share, free - e.ru32(0x89C4A0) == want)
    for n, (a, b) in res.items():
        print(f"{n:52s} {a}/{b}")


main()
