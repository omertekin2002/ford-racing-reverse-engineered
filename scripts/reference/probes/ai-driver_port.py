#!/usr/bin/env python3
"""Straight port of the AI driver (0x4e6c20 and everything below it), checked against the original machine code.
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ai-driver_port.py [N random states] [seed] [mode]
Each case scrambles the cars of the race0 snapshot (position, lateral, speed, heading, behaviour, driver memory, wall flags ...), runs
0x4e6c20 in the emulator and AI.run() here, and compares throttle/brake/steer, the behaviour id and the driver memory.
  [difficulty 1..3] and [snapshot folder] may follow the mode.
  ... ai-driver_port.py misc              the same for skill, catch-up, power, grip and boost
  ... ai-driver_port.py vectors OUT.json  a few cases per behaviour with every input and the ORIGINAL's outputs (track JAPBF), for unit tests"""

import sys
import os
import math
import random
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

FMAX = struct.unpack("<f", b"\xff\xff\x7f\x7f")[0]


def S(x):  # store to f32 with truncation (the game runs the x87 in round-to-zero mode)
    if x != x or abs(x) == math.inf:
        return x
    y = struct.unpack("<f", struct.pack("<f", max(-FMAX, min(FMAX, x))))[0]
    if abs(y) > abs(x):
        i = struct.unpack("<i", struct.pack("<f", y))[0]
        y = struct.unpack("<f", struct.pack("<i", i - 1))[0]
    return y


def f1(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


C = {
    k: f1(v)
    for k, v in dict(
        p2=0.2,
        p0333=1 / 30,
        p16=0.16,
        p92=0.92,
        p707=0.707,
        p05=0.05,
        m0667=1 / 15,
        p6=0.6,
        p01333=1 / 75,
        p97=0.97,
        p1_1=1.1,
        p01=0.01,
        twopi=6.2831855,
        inv2pi=0.15915494,
    ).items()
}
for n, a in dict(
    p0333=0x55E5B0, p01333=0x55E778, m0667=0x55E650, inv2pi=0x55E58C, p01=0x57D7F4
).items():
    o = a - 0x544000 + 0x141E00
    C[n] = struct.unpack("<f", open(R + "/game/fr3.exe", "rb").read()[o : o + 4])[0]


def clamp(x, a, b):
    return a if x < a else b if x > b else x


def sgn(x):
    return -1.0 if x < 0 else 1.0


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def norm(v):
    length = S(math.sqrt(v[1] * v[1] + v[0] * v[0] + v[2] * v[2]))
    return [S(x * (1 / length)) for x in v[:3]] if length > 0 else [0.0] * 3


class Track:
    def __init__(s, e):
        t = e.ru32(0x8F9E30)
        n = s.n = e.ru32(t + 0x94)

        def arr(o, k):
            return e.rf32(e.ru32(t + o), n * k)

        def v(o):
            return [arr(o, 4)[4 * i : 4 * i + 3] for i in range(n)]

        s.pos, s.lat, s.tan = v(0), v(4), v(8)
        s.u, s.w, s.rl, s.rad, s.camb = (
            arr(o, 1) for o in (0x24, 0x28, 0x2C, 0x30, 0x34)
        )
        s.seg, s.fn, s.len, s.inv = e.rf32(t + 0x40, 4)

    @staticmethod
    def wrap(u):
        while u >= 1:
            u = S(u - 1)
        while u < 0:
            u = S(u + 1)
        return u

    def node(s, u):
        if u >= s.u[-1]:
            return s.n - 1
        a, b = 0, s.n - 1
        while True:
            m = (a + b) >> 1
            if u < s.u[m]:
                b = m
            elif u < s.u[m + 1]:
                return m
            else:
                a = m + 1

    def nb(s, i):
        n = s.n
        return (i - 1) % n, i, (i + 1) % n, (i + 2) % n

    @staticmethod
    def herm(t):
        t2 = t * t
        t3 = t2 * t
        return (
            S(2 * t3 - 3 * t2 + 1),
            S(3 * t2 - 2 * t3),
            S(t + (t3 - 2 * t2)),
            S(t3 - t2),
        )

    def raceline(s, u, i):  # 0x529ae0
        a, b, c, d = (s.rl[k] for k in s.nb(i))
        j = (i + 1) % s.n
        h = s.herm(S(s.wrap(S((u - s.u[i]) / (s.u[j] - s.u[i])))))
        return S(
            b * h[0] + c * h[1] + S((c - a) * 0.5) * h[2] + S((d - b) * 0.5) * h[3]
        )

    def curve(s, P, t):
        h = s.herm(t)
        a, b, c, d = P
        return [
            S(
                h[3] * S((d[k] - b[k]) * 0.5)
                + S(h[2] * S((c[k] - a[k]) * 0.5) + S(h[1] * c[k] + S(h[0] * b[k])))
            )
            for k in range(3)
        ]  # every partial sum is stored as f32 (0x42c5b0)

    def centre(s, u, i):
        return s.curve(
            [s.pos[k] for k in s.nb(i)], s.wrap(S((u - s.u[i]) * s.fn))
        )  # 0x5293a0

    def line(s, u, i, off, lim=50.0):  # 0x528950
        P = []
        for k in s.nb(i):
            o = clamp(S(s.rl[k] + off), -lim, lim)
            P.append([S(S(s.lat[k][m] * o) + s.pos[k][m]) for m in range(3)])
        return s.curve(P, s.wrap(S((u - s.u[i]) * s.fn)))

    def perp(s, u, i):  # 0x529350: unit vector across the racing line
        P = [
            [S(S(s.lat[k][m] * s.rl[k]) + s.pos[k][m]) for m in range(3)]
            for k in s.nb(i)
        ]
        d = max(S(5 * s.inv), f1(0.001))
        t = s.wrap(S((u - s.u[i]) * s.fn))
        a, b = (S(1 - d), 1.0) if t >= S(1 - d) else (t, S(t + d))
        a, b = s.curve(P, a), s.curve(P, b)
        x, y, z = norm([S(b[k] - a[k]) for k in range(3)])
        return z, y, -x


class Car:
    pass


def load(e, a):
    c = Car()
    c.a = a
    d = c.d = e.ru32(a + 4)

    def f(o):
        return e.rf32(d + o)

    def v(o):
        return e.rf32(d + o, 3)

    c.right, c.fwd, c.pos, c.vel = v(0x14), v(0x34), v(0x44), v(0x54)
    c.prog, c.u, c.v, c.acc = f(0x64), f(0x68), f(0xD4), f(0xE4)
    c.node = struct.unpack("<h", e.r(d + 0x12, 2))[0]
    c.off, c.rl, c.grip, c.ctl, c.beh = (
        f(0x100),
        f(0x104),
        f(0x108),
        e.ru32(d + 0x11C),
        e.ru32(d + 0x1F8),
    )
    cd = e.ru32(d + 0x208)
    dim = e.ru32(cd + 0x194)
    c.W, c.L = e.rf32(dim + 0x4C), e.rf32(dim + 0x54)
    c.fast = e.rf32(cd + 0x168)
    M = c.M = e.ru32(d + 0xC0)
    ph = e.ru32(d + 0x78)
    c.flags, c.ndot = e.ru32(ph + 0x20), e.rf32(ph + 0x24)
    c.hb = e.rf32(M + 0x38)
    c.crank = e.rf32(M + 0x90)
    c.steermax = e.call(0x512530, eax=e.ru32(cd + 0x1A4), stack=[0]).st0
    wh = e.ru32(e.ru32(M) + 0x9C)
    W = [e.ru32(wh + 0x100 + k * 0x10C) for k in range(4)]
    c.wdir = [
        S(e.rf32(W[0] + 0x20 + 4 * k) + e.rf32(W[1] + 0x20 + 4 * k)) for k in range(3)
    ]
    c.slipa = [e.rf32(w + 0xD4) for w in W]
    c.slip = [e.rf32(w + 0xD8) for w in W]
    o = e.alloc(16)
    st = e.ru32(e.ru32(M) + 0x2C)
    e.call(0x42C6D0, eax=o, edx=st, ebx=st + 0x530)
    c.yaw = e.rf32(o + 4)
    dr = c.dr = e.ru32(
        e.call(e.ru32(0x8DE8D0 + e.ru32(a) * 0x68), eax=a, edx=4).eax + 4
    )
    c.idx = e.ri32(dr + 0x2C) if hasattr(e, "ri32") else e.ru32(dr + 0x2C)
    c.t_rev = e.rf32(dr + 0x20)
    c.turn = e.ru32(dr + 0x34)
    c.gap, c.gap2 = struct.unpack("<2i", e.r(dr + 0x38, 8))
    return c


class AI:
    def __init__(s, e, T, cars, D, dt, mode=1, tuning=0.0, state=3):
        s.e, s.T, s.cars, s.D, s.dt, s.mode, s.tun, s.state, s.team = (
            e,
            T,
            cars,
            D,
            dt,
            mode,
            tuning,
            state,
            None,
        )  # cars in list (position) order; D = GAMEDATA row

    lat = staticmethod(lambda c: c.off + c.rl)

    def heading(s, c):
        return dot(c.fwd, s.T.tan[c.node])

    def extent(s, c):  # 0x4e8b80: size of the car measured across the road
        n = c.__dict__.get("perp") or s.T.perp(c.u, c.node)
        c.perp = n
        return S(S(abs(dot(n, c.right))) * c.W + S(abs(dot(n, c.fwd))) * c.L)

    def fdist(s, a, b):  # 0x4e8b10
        d = S((b.prog - a.prog) * s.T.len)
        while d > s.T.len:
            d = S(d - s.T.len)
        while d < 0:
            d = S(d + s.T.len)
        return d

    def vmax(s, c, R, i):  # 0x4e8660
        q = S(math.sqrt(max(c.grip, 1.0) * R))
        k = (
            c.fast
            if q >= 40
            else S((c.fast - 1) * clamp(S((q - 20) * C["p05"]), 0, 1) + 1)
        )
        g = S(c.grip * k)
        g = S(math.sin(s.T.camb[i]) * g + g)
        return math.sqrt(max(g, 1.0) * R)

    def bdist(s, a, b, acc):
        t = S(abs(b - a))
        t = S(t / acc) if b < a and t > 0 and acc > 0 else 0.0
        return (t, S((a + b) * t * 0.5)) if b < a else (0.0, 0.0)  # 0x4e8950

    def scan(s, c, dist, mul):  # 0x4e8780
        dist = clamp(dist, 0, 1000.0)
        i = c.node
        best = rmin = FMAX
        x = 0.0
        while x < dist:
            if i >= s.T.n:
                i -= s.T.n
            r = S(abs(s.T.rad[i] * mul))
            if r < rmin:
                dv = S(s.vmax(c, r, i) - c.v)
                rmin = r
                if dv < best:
                    best = dv
            x = S(x + s.T.seg)
            i += 1
        return best

    def ahead(s, c):  # 0x4e9df0
        x = S(clamp(S((c.v - 7) * C["p01333"]), 0, 1) * C["p6"])
        k = S(0.5 * math.sqrt(x) + 0.5) if x > 0 else 1.0
        return max(S(c.v * k), 1.0)

    def look(s, u, d):
        u = s.T.wrap(S(d * s.T.inv + u))
        return u, s.T.node(u)

    # ---- perception ----
    def gaps(s, c, P):  # 0x4e9960
        T = s.T
        cl = s.D["clear"]
        G = []
        hw = T.w[c.node] * 0.5
        lo, hi = S(-hw), S(hw)
        n = len(s.cars)
        k = s.cars.index(c)
        for j in range(n):  # the list is walked towards the front, wrapping
            o = s.cars[(k - 1 - j) % n]
            G.append(
                dict(
                    o=o,
                    dead=o.ctl in (2, 6) or o is c,
                    side=False,
                    ttc=0.0,
                    lo=0.0,
                    hi=0.0,
                    w=0.0,
                    d=0.0,
                )
            )
        me = S(s.lat(c))
        any_ = False
        for g in G:  # 0x4e90e0
            if g["dead"]:
                continue
            o = g["o"]
            ls = S((c.L + o.L) * 0.5)
            d = S(s.fdist(c, o))
            b = S(T.len - d)
            if b <= ls:
                d = b
            if d >= 500:
                g["dead"] = True
                continue
            g["d"] = S(d - ls)
            lat = S(s.lat(o))
            g["w"] = w = s.extent(o)
            h = w * 0.5 + cl
            g["lo"], g["hi"] = S(lat - h), S(lat + h)
            ow = S(T.w[o.node] * 0.5)
            if (
                g["lo"] >= 0
                and g["lo"] > ow
                or g["lo"] < 0
                and g["hi"] < 0
                and g["hi"] < -ow
            ):
                g["dead"] = True
                continue
            if abs(d) < ls:
                any_ = g["side"] = True
                if me > lat:
                    lo = max(lo, g["hi"])
                else:
                    hi = min(hi, g["lo"])
        if any_:
            for g in G:
                if not g["dead"] and (g["lo"] > hi or g["hi"] < lo):
                    g["dead"] = True
        best = mind = FMAX
        bi = None
        close = 0.0
        ok = 0
        cs = 0.0
        for g in G:  # 0x4e9360
            if g["dead"]:
                continue
            o = g["o"]
            t = 0.0
            if not g["side"]:  # 0x4e8e20
                uo = S(o.u + 1) if c.u > o.u else o.u
                dd = S((uo - c.u) * T.len - (c.L + o.L) * 0.5)
                cs = S(c.v * sgn(s.heading(c)) - o.v * sgn(s.heading(o)))
                ok = cs > 0
                t = max(S(dd / cs), 0.0) if ok else FMAX
            if abs(g["d"]) < 6 or ok and t < 20:
                ow = S(T.w[o.node] * 0.5)
                hi = min(hi, ow)
                lo = max(lo, -ow)
                if g["hi"] > hi and g["lo"] < hi:
                    hi = g["lo"]
                if g["lo"] < lo and g["hi"] > lo:
                    lo = g["hi"]
                g["ttc"] = t
                if t < best:
                    mind = min(mind, g["d"])
                    best = t
                    close = cs
                    bi = g
            else:
                g["dead"] = True
        P.close = close
        P.car = None
        P.ttc = P.dist = 0.0
        if bi and best < FMAX:
            P.car, P.dist, P.ttc = bi["o"], mind, best
            P.side = P.side or bi["side"]
        if c.ctl != 5:  # 0x4e9580: where the others will be
            for g in G:
                if g["dead"]:
                    continue
                o = g["o"]
                d = S(c.v * clamp(g["ttc"], 0, 10.0))
                u = o.u
                if 0 < d < 1000:
                    u = T.wrap(S(d * T.inv * 0.5 + u))
                x = S(T.raceline(u, T.node(u))) + (0.0 if o.beh == 8 else o.off)
                h = g["w"] * 0.5 + cl
                g["lo"], g["hi"] = S(x - h), S(x + h)
        G.sort(key=lambda g: 10000.0 if g["dead"] else g["lo"])
        N = sum(not g["dead"] for g in G)
        if lo >= hi:
            return [-C["p01"], C["p01"]]
        if N < 1:
            return [lo, hi]
        B = []
        opened = False
        first = True
        i = 0  # 0x4e9750
        while i < N:
            g = G[i]
            skip = False
            if not opened and not first:
                if (
                    g["hi"] > B[-1]
                    and g["hi"] < hi
                    and (i == N - 1 or G[i + 1]["lo"] > g["hi"])
                ):
                    B.append(g["hi"])
                    opened = True
                i += 1
                continue
            if not opened:
                B.append(lo)
                opened = True
                skip = g["lo"] <= lo
                first = False
            if not skip:
                if g["lo"] > B[-1]:
                    B.append(g["lo"])
                    i -= 1
                else:
                    B.append(hi)
                opened = False
            i += 1
        if opened:
            B.append(hi)
        return B

    def choose(s, c, P):  # 0x4e99e0
        B = s.gaps(c, P)
        me = S(s.lat(c))
        ext = s.extent(c)
        best = FMAX
        bi = -1
        P.found = 0
        for k in range(0, len(B) // 2 * 2, 2):
            w = S(B[k + 1] - B[k])
            mid = S(w * 0.5 + B[k])
            w = abs(w)
            d = S(abs(mid - me))
            if d > ext:
                d = S(d - (w - ext))
            if w >= ext and d < best:
                x = s.ahead(c) if P.car is None else max(S(abs(c.v) * P.ttc), 0.0)
                if x >= 1000:
                    P.found = 1
                    continue
                bi = k
                best = d
                near, far = (
                    (B[k], B[k + 1]) if abs(B[k]) <= abs(B[k + 1]) else (B[k + 1], B[k])
                )
                c.gap = k
                P.tlat = mid
                if w > ext:
                    P.tlat = S(sgn(S(far - near)) * ext * 0.5 + near)
        if bi >= 0:
            P.found = 1
            P.lo, P.hi = B[bi], B[bi + 1]
        else:
            P.lo, P.hi = B[0], B[1]
            c.gap = -1

    # ---- behaviours (0 = O.spd target speed, off = metres right of the racing line) ----
    def follow_line(s, c, P, out):  # 0x4e7380, id 8
        k = clamp(S((c.v - 10) * C["p0333"]), 0, 1)
        p = S(s.T.wrap(S(c.idx * C["p16"] * 14 + c.u)))
        w = S(((min(p, 0.5) - S(max(p, 0.5) - 0.5)) * 2 * 2 - 1) * s.D["var"])
        lim = max(S(P.hw - 1), 0.0)
        w = clamp3(w, min(-lim, c.rl), max(lim, c.rl))
        w = S((w - c.off) * k + c.off)
        out.off = clamp3(w, min(-lim, c.off), max(lim, c.off))
        out.steer, out.acc_t, out.spd, out.id = 2, 3, 200.0, 8
        return 1

    def tuck_in(s, c, out):
        out.spd, out.acc_t, out.steer, out.id, out.off = 0.0, 3, 2, 13, c.off
        return 1  # 0x4e78e0

    def follow_car(s, c, P, out):  # 0x4e7150, id 7
        if P.car is None:
            return 0
        need = S(P.close / c.acc * P.close + 5) if c.acc > 0 else 5.0
        if P.dist < 5 and c.v > 5:
            return s.tuck_in(c, out)
        if P.dist >= need:
            return 0
        s.follow_line(c, P, out)
        h = S(need * 0.5)
        if P.dist < h or c.acc * 0.5 < P.close:
            v = S(c.v - P.close * C["p1_1"])
        else:
            v = S((c.v - P.car.v) * clamp(S((P.dist - h) / h), 0, 1) + P.car.v)
        out.spd, out.id, out.acc_t = max(v, 0.0), 7, 3
        return 1

    def alongside(s, c, P, out):  # 0x4e7670, id 4
        u, i = s.look(c.u, max(c.v, 1.0))
        x = S(P.tlat - s.T.rl[i])
        out.off = P.lo if x < P.lo else P.hi if x > P.hi else x
        out.steer, out.acc_t, out.spd, out.id = 2, 3, 200.0, 4
        return 1

    def pass_car(s, c, P, out):  # 0x4e7760, id 1
        if P.car is None:
            return 0
        if not P.ingap:
            q = max(S(P.radius * P.radius - c.v * c.v), 1.0)
            out.off = S(
                sgn(P.tlat - S(s.lat(c))) * max(S(P.radius - math.sqrt(q)), 0.0)
            )
        else:
            u, i = s.look(c.u, max(S(c.v * 0.5), 1.0))
            out.off = S(s.lat(c) - s.T.rl[i])
        out.steer, out.acc_t, out.spd, out.id = 2, 3, 200.0, 1
        return 1

    def traffic(s, c, P, out):  # 0x4e6e40
        r = 1.0
        want = 0
        if P.car is None:
            return 0
        if P.found:
            q = S(c.v * c.v / c.acc) if c.acc > 0 else 0.0
            q = clamp(S(q + S(c.W * 0.5)), 5.0, 1000.0)
            dy = S(P.tlat - s.lat(c))
            h = c.W * 0.5
            lat = s.lat(c)
            P.ingap = want = int(P.lo <= lat - h and S(lat + h) <= P.hi)
            if P.close > 0:
                x = S((q - abs(dy * 0.5)) / q)
                x = S(math.sqrt(x)) if x > 0 else 0.0
                need = (
                    S(math.acos(x) * C["inv2pi"] * (q * C["twopi"]) * 2 / c.v + 0.5)
                    if c.v
                    else math.inf
                )
                P.spare = S(P.ttc - need)
                if P.spare < 10:
                    if P.ttc > need and need:
                        r = S(P.ttc / need)
                    r = clamp(r, 0.5, 100.0)
                    P.radius = S(q * r)
                want = 1
            if (
                not P.ingap
            ):  # 0x4e6db0: a gap must be clearly reachable before switching to it
                if (c.gap2 < 0 or c.gap != c.gap2) and P.spare <= 0.5:
                    P.found = 0
                else:
                    c.gap2 = c.gap
            else:
                P.found = 1
        R = s.T.rad[c.node]
        if not P.ingap and R < 500 and sgn((P.hi - P.lo) * 0.5 + P.lo) == sgn(R):
            if r > 0.5:
                return 0
            return s.follow_car(c, P, out)
        return s.pass_car(c, P, out) if want and P.found else s.follow_car(c, P, out)

    def keep_wheels(s, c, out, k):  # 0x4e8420
        if dot(c.fwd, c.vel) * k <= 1:
            return 0
        out.dir = norm(c.wdir)
        out.steer = 1
        return 1

    def reverse(s, c, out):  # 0x4e81f0, id 11
        s.keep_wheels(c, out, 1.0)
        if out.steer != 1:
            t = S(c.t_rev - s.dt)
            if s.heading(c) > C["p92"]:
                out.dir = list(c.fwd)
                t = 0.0
            else:
                out.dir = [S(x * -10) for x in c.right]
            out.steer = 1
            c.t_rev = t
        out.spd, out.acc_t, out.id, out.stage, out.brake = 10.0, 1, 11, 1, -c.acc

    def spin_turn(s, c, P, out):  # 0x4e7c10, id 14
        s.keep_wheels(c, out, -1.0)
        y = abs(c.yaw)
        t = c.turn
        if t == 2:
            x = S(sgn(s.lat(c)) * s.T.w[c.node] * 0.5)
            out.off = S((x - sgn(x) * 3.5) - c.rl)
            out.look = S(clamp(S(c.v * C["m0667"]), 0, 1) * -15 - 5)
            out.steer = 3
        else:
            k = -1.0 if t == 1 else 1.0
            out.dir = [S(x * k) for x in c.right]
            out.steer = 4
        out.spd = 30.0 if P.head < -0.25 else 5.0
        if c.v > 22:
            t = 1 if sgn(P.lat) == 1 else 3
        if y > 2.5 or c.v < 5:
            t = 2
        if P.head > C["p707"] or P.head > C["p2"] and y < 0.25:
            out.stage = 4
            c.turn = 2
            c.hb_on = False
            return 0
        out.id, out.stage, out.acc_t = 14, 1, 3
        c.hb_on = t != 2
        c.turn = t
        return 1

    def off_road(s, c, P, out):  # 0x4e8050, id 10
        lat = s.lat(c)
        x = S(-(S(lat) - sgn(S(lat)) * P.hw))
        u = s.T.wrap(S((1 - clamp(abs(x), 0, 5) * C["p2"]) * 10 * s.T.inv + c.u))
        p = s.T.centre(u, s.T.node(u))
        if dot(
            c.fwd, norm([S(p[k] - c.pos[k]) for k in range(3)])
        ) < 0.5 and s.spin_turn(c, P, out):
            return
        out.steer, out.off, out.acc_t, out.id, out.spd, out.stage = (
            2,
            x,
            3,
            10,
            200.0,
            1,
        )

    def wrong_way(s, c, P, out):  # 0x4e8010
        if s.keep_wheels(c, out, -1.0):
            return s.tuck_in(c, out)
        out.dir = [S(x * 10) for x in c.right]
        x = S(10 - c.v)
        out.acc, out.brake = (x, 0.0) if x >= 0 else (0.0, x)
        out.acc_t = out.steer = 1

    def recover(s, c, P, out):  # 0x4e67b0
        P.head = S(s.heading(c))
        P.lat = S(s.lat(c))
        P.hw = S(s.T.w[c.node] * 0.5)
        out.stage = 4
        front, rear = c.flags & 2, c.flags & 0x44
        if not (front and rear):
            if c.beh == 11:
                if rear or c.t_rev <= 0:
                    c.beh = 0
                else:
                    s.reverse(c, out)
            elif c.v < 20 and front and (P.head <= 0 or abs(c.ndot) > C["p707"]):
                c.t_rev = 10.0
                s.reverse(c, out)
        if out.stage != 1 and abs(P.lat) > P.hw + S(s.extent(c) * 0.5):
            s.off_road(c, P, out)
        if out.stage != 1 and (c.beh == 14 or P.head < -0.1):
            s.wrong_way(c, P, out)
            out.stage = 1
            return
        if c.hb > 0:
            c.hb_on = False
            c.turn = 2

    def drive(s, c, P, out):  # 0x4e6a90
        s.choose(c, P)
        out.stage = 1
        if P.side and s.alongside(c, P, out):
            return
        if s.traffic(c, P, out):
            return
        s.follow_line(c, P, out)
        out.acc_t = 3

    # ---- mode extras ----
    def block(s, c, out):  # 0x4eaae0 (OVERTAKE)
        k = s.cars.index(c)
        h = s.cars[(k + 1) % len(s.cars)]
        T = s.T
        if h.ctl == 5 and S(abs((c.prog - h.prog) * T.len)) < 200:
            m, lat = S(s.lat(c)), S(s.lat(h))
            lim = S(S(min(T.w[h.node], T.w[c.node]) * 0.5) - 0.5 * c.W)
            if abs(lat) < lim:
                x = S(lat - m)
                q = S((clamp(c.v, 10, 30) - 10) * C["p05"])
                q = S(abs(q * q * s.tun * x))
                out.off = clamp3(x, S(-q), q)
        out.spd = 30.0
        c.acc = max(S(c.acc * s.D["otpow"]), 7.0)

    def side_by_side(
        s, c, h, P, out, always
    ):  # 0x4ea530 (RELAY): steer in front of / behind car h
        T = s.T
        if not c.prog < h.prog:
            return
        g = S(abs((h.prog - c.prog) * T.len))
        if not always and not (T.rad[c.node] > 100 or 0 < g < 30):
            out.off = 0.0
            return
        m, lat = S(s.lat(c)), S(s.lat(h))
        lim = S(S(min(T.w[h.node], T.w[c.node]) * 0.5) - 0.5 * c.W)
        if not always and abs(lat) >= lim:
            return
        x = S(lat - m)
        x = S(c.off + x)
        q = S((clamp(c.v, 10, 30) - 10) * C["p05"])
        q = S(abs(q * q * x))
        out.off = clamp3(x, S(-q), q)
        if P.side:
            n = P.car
            dn = S(s.lat(n) - m)
            z = S(m + out.off - lat)
            if dn > 0 and z < c.W or dn < 0 and z < c.W:
                if not n.prog > c.prog:
                    out.spd = S(n.v + 20)
                elif n.ctl == 1:
                    out.spd = max(S(n.v - 5), 10.0)
                u, i = s.look(c.prog, c.v)
                out.off = S(S(c.rl + c.off) - T.raceline(u, i))

    def relay(
        s, c, P, out, cur, nxt, lane
    ):  # 0x4ea880: cur = runner bringing the baton, nxt = his team mate waiting, lane = -2 / +2
        T = s.T
        if c is cur:
            s.side_by_side(c, nxt, P, out, 1)
            g = S(s.fdist(c, nxt))
            if g <= S(T.inv * 10) or g >= T.len * 0.5:
                out.spd = 0.0
                return  # (sic) metres against 10 / length
            out.spd = FMAX
            b = s.bdist(c.v, nxt.v, c.acc)[1]
            if 0 < b and S(g - 10) < b:
                out.spd = 0.0
        else:
            u, i = s.look(c.u, max(c.v, 1.0))
            out.off = S(lane - T.rl[i])
            if nxt.prog - cur.prog <= T.inv * 30:
                out.spd = 25.0
                return
            if S(nxt.v - cur.v) > -5:
                out.spd = S(cur.v - 2.5)
            out.spd = max(out.spd, 25.0)

    def apply(s, c, out):  # 0x4e6ce0
        T = s.T
        if out.steer in (2, 3):  # 0x4e9ed0
            s.keep_wheels(c, out, -1.0)
            if out.steer != 1:
                u, i = s.look(c.u, out.look if out.steer == 3 else S(s.ahead(c)))
                p = T.line(u, i, out.off)
                out.dir = norm([S(p[k] - c.pos[k]) for k in range(3)])
                out.steer = 1
        elif out.steer == 4:
            out.dir = norm(out.dir)
        if out.acc_t == 3:
            dv = S(s.scan(c, s.bdist(c.v, 0.0, c.acc)[1], out.rmul))  # 0x4e9fa0
            if out.spd < c.v and S(out.spd - c.v) < dv:
                dv = S(out.spd - c.v)
            out.acc, out.brake = (0.0, dv) if dv < 0 else (dv, 0.0)
            a = max(clamp(S(x * f1(57.29578) * f1(1 / 90)), 0, 1) for x in c.slipa)
            b = max(clamp(S(x * C["p01"]), 0, 1) for x in c.slip)
            if a >= b > 0.5:
                out.acc = 0.5  # 0x4e84f0
            d = norm(c.vel)  # 0x4e8580
            if c.v > 5 and S(abs(dot(d, c.fwd))) < C["p97"]:
                out.dir = norm([S(c.fwd[k] + S(d[k] - c.fwd[k])) for k in range(3)])
                out.acc = 0.0
        if s.mode == 4:
            out.brake = 0.0

    def pedals(s, c, out):  # 0x4e03c0 -> throttle, brake, steer
        t, b = (
            (clamp(S(out.acc / c.acc), 0, 1), clamp(S(abs(out.brake) / c.acc), 0, 1))
            if c.acc > 0
            else (0.0, 0.0)
        )
        m = S(c.steermax)
        return t, b, S(S(clamp3(S(dot(c.right, out.dir)), -m, m)) / m)

    def run(s, c):  # 0x4e6c20
        P = Car()
        P.__dict__.update(
            car=None,
            side=False,
            ingap=0,
            found=0,
            spare=0.0,
            radius=0.0,
            tlat=0.0,
            lo=0.0,
            hi=0.0,
            close=0.0,
            ttc=0.0,
            dist=0.0,
        )
        out = Car()
        out.__dict__.update(
            dir=[0.0] * 3,
            brake=0.0,
            spd=200.0,
            acc=0.0,
            off=0.0,
            rmul=1.0,
            look=0.0,
            stage=3,
            id=0,
            steer=0,
            acc_t=0,
        )
        c.hb_on = None
        if s.state in (2, 4, 6):
            out.dir = list(c.fwd)
            out.steer = 1
            out.acc = S((math.sin(f1(0.01) * c.crank) + 1) * 0.5 * c.acc)
            out.acc_t, out.id = 2, 9  # 0x4e8360
        else:
            s.recover(c, P, out)
            if out.stage == 4:
                s.drive(c, P, out)
        c.beh = out.id
        if s.mode == 4:
            s.block(c, out)
        if s.mode == 8 and s.team and c in s.team[:2]:
            s.relay(c, P, out, *s.team)
        s.apply(c, out)
        return s.pedals(c, out), out, P


def lerp(a, b, t):
    return (b - a) * t + a


def skill(idx, base, spread, tuning, mode):  # 0x4df860: car+0x204
    if mode in (1, 2, 3, 5, 8) and tuning:
        base = clamp(tuning, 0, 1)
    return clamp(S(base + S(idx * f1(0.2) * spread - spread * 0.5)), 0, 1)


def catchup(
    prog, ctl, skills, G, length
):  # 0x4e10e0: car+0xec for cars in list order; G[row] = GAMEDATA rows 1 EASY, 3 HARD
    k = skills[-1]

    def L(n):
        return S(lerp(G[1][n], G[3][n], k))

    ah, be, st = (
        L("ahead"),
        L("behind"),
        L("start"),
    )  # the LAST car's skill serves for all
    fade = S(
        ((G[3]["stop"] - G[1]["stop"]) - (G[3]["start"] - G[1]["start"])) * k
        + G[1]["stop"]
    )  # sic: not stop - start
    H = A = 0.0
    nh = na = 0
    for p, c in zip(prog, ctl, strict=False):
        if c == 5:
            H = S(H + p)
            nh += 1
        elif c in (1, 2):
            A = S(A + p)
            na += 1
    ref = S(H / nh) if nh else S(A / na) if na else 0.0
    out = []
    for p, c in zip(prog, ctl, strict=False):
        if c not in (1, 2):
            out.append(0.0)
            continue
        d = S(-(ref - p) * length)
        if d > 0:
            x = clamp(S(-d / ah), -1.0, 0)
            x = S((1 - clamp(S((d - st) / fade), 0, 1)) * x)
        else:
            x = clamp(S(-d / be), 0, 1)
        out.append(clamp(x, -1.0, 1.0))
    return out


def power(
    k, catch, v, G, diff, tuning, mode
):  # 0x4e0cd0: engine torque multiplier M+0x154
    base = {6: G[diff]["draftpow"], 7: G[diff]["rlpow"]}.get(mode, 0.0)
    if mode in (6, 7) and tuning:
        base = tuning
    a, b = ("addstart", "add") if catch > 0 else ("substart", "sub")
    p = S(lerp(G[1][a], G[3][a], k) + base)
    p = S(lerp(G[1][b], G[3][b], k) * catch + p)
    if v < 25:
        t = S(1 - v * f1(0.04))
        p = S((max(p, 1.0) - p) * t + p)
    return clamp(p, 0.0, 10.0 if mode == 7 else 2.0)


def grips(
    la, lo, thr, brk, invm, surf=0, s=1.0
):  # 0x4e1500 -> car+0x108, 0x4e17f0 -> car+0xe4; la, lo = W+0xa0, W+0xa4 of the four wheels
    def mix(a, b):
        return (max(a, b) - min(a, b)) * s + min(a, b)

    F, B, D = (
        S(mix(la[0], la[1]) * 2),
        S(mix(la[2], la[3]) * 2),
        S(mix(lo[0], lo[1]) * f1(1.9)),
    )
    a, b = f1(0.66), f1(0.33)
    x = clamp(min(S(thr * a + b), S((1 - brk) * 0.5)), 0, 1)
    y = clamp(min(S(brk * a + b), S((1 - thr) * 0.5)), 0, 1)
    kf, kb = S(a + x * b), S(y * b + a)
    if surf in (31, 32):
        F = B = D = 24000.0
    return S((kf * F + kb * B) * invm), S(D * 2 * invm)


def boost(
    q, prog, u, boosts, straight, human_prog, human_burning, laps, T, dt
):  # 0x4ea1e0; returns (charge car+0x200, fire). Not called while the own boost burns or prog <= 0
    x = 0.0
    m = max(S(u / (1.0 / boosts)), 0.5) if boosts else 1.0
    d = S((prog - human_prog) * T.len)
    near = S(1 - clamp(S(abs(d) * f1(1 / 80)), 0, 1))
    duel = False
    if near > 0:
        x = S(dt * 0.125 + x)
    if prog > laps - S(T.inv * 250):
        x = S(dt * near + x)
    if human_burning:
        x = S(dt * 0.5 * near + x)
    if 0 < d < 50:
        x = S(dt * f1(2 / 9) * near + x)
        duel = True
    elif d > -50:
        x = S(dt * 0.25 * near + x)
        duel = True
    elif d < -75:
        x = S(dt * f1(4 / 3) + x)
    n = S(q + S(x * m))
    if n <= f1(0.9) or straight and (not duel or -150 < d < 100):
        q = n
    return (S(q - 10), True) if q >= 1 else (q, False)


def clamp3(x, a, b):
    return a if x < a else b if b < x else x  # order of tests as in the original


GD = {
    1: dict(var=1.5, clear=1.5, otpow=1.0),
    2: dict(var=1.0, clear=1.5, otpow=1.0),
    3: dict(var=0.95, clear=0.8, otpow=1.0),
}


def cars_in_order(e):
    s = e.call(0x4EB320).eax
    k = e.ru32(s) * 0x68
    a = e.call(e.ru32(0x8DCA2C + k), eax=s, edx=0x13).eax
    o = []
    while a:
        o.append(a)
        a = e.call(e.ru32(0x8DD99C + e.ru32(a) * 0x68), eax=a, edx=0x13).eax
    return o


def main(vec=None, mode=None, lev=1):  # argv: N seed mode [difficulty 1..3] [snapshot]
    if vec is not None:
        sys.argv[1:] = [
            "1200" if lev == 1 else "700",
            str(10 + lev),
            str(mode),
            str(lev),
        ]
    N = int(sys.argv[1]) if len(sys.argv) > 1 else 200
    per = {}
    rnd = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 1)
    mode = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    level = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    snap = sys.argv[5] if len(sys.argv) > 5 else R + "/artifacts/reference/snap_race0"
    e = Emu(snap, fpcw=0x1E7F)
    e.w(0x534E31, b"\x83\xc4\x0c\x90\x90")
    e.save()
    T = Track(e)
    L = cars_in_order(e)
    sess = e.ru32(e.call(0x4EB320).eax + 4)
    level and (e.wu32(sess + 0x7C, level), e.hook(0x4A1520, lambda e: level))
    e.dirty = {}
    diff = e.ru32(sess + 0x7C)
    print(
        "cars",
        [
            (
                hex(a),
                e.ru32(e.ru32(a + 4) + 0x11C),
                round(e.rf32(e.ru32(a + 4) + 0x64), 5),
            )
            for a in L
        ],
        "difficulty",
        diff,
    )
    D = {k: f1(v) for k, v in GD[diff].items()}
    dt = e.rf32(0x5948C8)
    e.hook(0x49C5A0, lambda e: mode)
    e.hook(0x4EA4A0, lambda e: 0)
    bad = 0
    seen = {}
    gf = e.ru32(0x5917B4)
    if mode == 4:
        e.wf32(sess + 0x6C, 0.7)
        e.dirty = {}
    for n in range(N):
        base = rnd.random()
        spread = rnd.choice((3, 15, 60, 200))
        for a in L:  # scramble
            spin = rnd.random() < 0.12
            d = e.ru32(a + 4)
            prog = S(
                rnd.choice((0, 0, 1)) + (base + rnd.uniform(-spread, spread) / T.len)
            )
            u = T.wrap(S(prog))
            i = T.node(u)
            w = T.w[i] * 0.5
            lat = rnd.uniform(-w, w) * (1.7 if spin else rnd.choice((1, 1, 1, 1, 1.4)))
            rl = T.raceline(u, i)
            v = rnd.choice((0, 3, 12, 25, 40, 60)) + rnd.random() * 5
            t, n_ = T.tan[i], T.lat[i]
            an = (
                rnd.gauss(0, 0.08)
                if not spin and rnd.random() < 0.85
                else rnd.uniform(-3.1, 3.1)
            )
            fw = [t[k] * math.cos(an) + n_[k] * math.sin(an) for k in range(3)]
            rt = [n_[k] * math.cos(an) - t[k] * math.sin(an) for k in range(3)]
            sl = rnd.gauss(0, 0.1)
            vel = [
                (fw[k] * math.cos(sl) + rt[k] * math.sin(sl))
                * v
                * rnd.choice((1, 1, 1, 1, -1))
                for k in range(3)
            ]
            pos = [
                T.pos[i][k] + n_[k] * lat + t[k] * (u - T.u[i]) * T.len
                for k in range(3)
            ]
            e.wf32(d + 0x14, *rt)
            e.wf32(d + 0x34, *fw)
            e.wf32(d + 0x44, *pos)
            e.wf32(d + 0x54, *vel)
            e.wf32(d + 0x64, prog, u)
            e.w(d + 0x12, struct.pack("<h", i))
            e.wf32(d + 0xD4, v)
            e.wf32(d + 0xE4, rnd.uniform(6, 14))
            e.wf32(d + 0x100, lat - rl, rl, rnd.uniform(6, 16))
            e.wu32(d + 0x1F8, rnd.choice((8, 8, 1, 7, 4, 11, 14, 10)))
            c = load(e, a)
            ph = e.ru32(d + 0x78)
            e.wu32(ph + 0x20, rnd.choice((0, 0, 0, 0, 2, 2, 4, 0x40, 0x46, 0x20)))
            e.wf32(ph + 0x24, rnd.uniform(-1, 1))
            e.wf32(c.M + 0x38, rnd.choice((0, 0, 0.5)))
            r2 = random.Random(n * 31 + a)
            lose = r2.random() < 0.15  # tyres: sometimes sliding / spinning hard
            for w in range(4):
                W = e.ru32(e.ru32(e.ru32(c.M) + 0x9C) + 0x100 + w * 0x10C)
                e.wf32(
                    W + 0xD4,
                    r2.uniform(0, 2 if lose else 0.3),
                    r2.uniform(0, 160 if lose else 30),
                )
            e.wf32(c.dr + 0x20, rnd.choice((0, 5, 0.001)))
            e.wu32(c.dr + 0x34, rnd.randint(1, 3))
            e.w(
                c.dr + 0x38,
                struct.pack("<2i", rnd.choice((-1, 0, 2)), rnd.choice((-1, 0, 2))),
            )
        order = sorted(L, key=lambda a: -e.rf32(e.ru32(a + 4) + 0x64)) if 0 else L
        cs = [load(e, a) for a in order]
        me = rnd.choice([c for c in cs if c.ctl == 1])
        st6 = rnd.random() < 0.03
        e.wu32(gf + 0xC10, 6 if st6 else 3)
        ai = AI(e, T, cs, D, dt, mode, e.rf32(sess + 0x6C))
        hb0 = e.ru32(me.M + 4)
        ai.state = 6 if st6 else 3
        if mode == 8:  # a RELAY hand-over: me and one other car of the team
            o = rnd.choice([c for c in cs if c is not me])
            cur, nxt = rnd.choice(((me, o), (o, me)))
            ai.team = (cur, nxt, -2.0)
            e.wu32(0x8E1354, cur.a, 0, nxt.a, 0)
            e.wu32(me.d + 0x1DC, 2)
        rec = (
            dict(
                mode=mode,
                difficulty=diff,
                tuning=ai.tun,
                dt=dt,
                race_state=ai.state,
                me=cs.index(me),
                relay=ai.team
                and [cs.index(ai.team[0]), cs.index(ai.team[1]), ai.team[2]],
                cars=[
                    {
                        k: v
                        for k, v in c.__dict__.items()
                        if k not in ("a", "d", "M", "dr")
                    }
                    for c in cs
                ],
            )
            if vec is not None
            else None
        )
        import json

        rec = rec and json.loads(json.dumps(rec))
        (th, br, st), out, P = ai.run(me)
        e.call(
            0x4E6C20,
            eax=e.call(e.ru32(0x8DE8D0 + e.ru32(me.a) * 0x68), eax=me.a, edx=4).eax,
        )
        got = (e.rf32(me.d + 0xFC), e.rf32(me.d + 0xE0), e.rf32(me.d + 0xF8))
        m2 = load(e, me.a)
        hb = {None: hb0 & 0x20, True: 0x20, False: 0}[me.hb_on]
        ok = (
            all(abs(a - b) < 2e-5 for a, b in zip(got, (th, br, st), strict=False))
            and m2.beh == me.beh
            and (m2.turn, m2.gap, m2.gap2) == (me.turn, me.gap, me.gap2)
            and abs(m2.t_rev - me.t_rev) < 1e-5
            and e.ru32(me.M + 4) & 0x20 == hb
            and abs(m2.acc - me.acc) < 1e-5
        )
        seen[me.beh] = seen.get(me.beh, 0) + 1
        if vec is not None and per.get(m2.beh, 0) < (3 if mode == lev == 1 else 1):
            per[m2.beh] = per.get(m2.beh, 0) + 1
            vec.append(
                dict(
                    rec,
                    out=dict(
                        throttle=got[0],
                        brake=got[1],
                        steer=got[2],
                        beh=m2.beh,
                        turn=m2.turn,
                        gap=m2.gap,
                        gap2=m2.gap2,
                        t_rev=m2.t_rev,
                        acc=m2.acc,
                        handbrake=hb == 0x20,
                    ),
                )
            )
        if not ok:
            bad += 1
            bad < 12 and print(
                "DIFF",
                n,
                "orig",
                [round(x, 6) for x in got],
                m2.beh,
                m2.turn,
                m2.gap,
                m2.gap2,
                m2.t_rev,
                "port",
                [round(x, 6) for x in (th, br, st)],
                me.beh,
                me.turn,
                me.gap,
                me.gap2,
                me.t_rev,
                "ingap",
                P.ingap,
                "car",
                bool(P.car),
                "side",
                P.side,
            )
        e.restore()
        e.heap = e.base + 0x1000
    print("cases", N, "different", bad, "behaviours seen", dict(sorted(seen.items())))


GF = (
    "addstart",
    "substart",
    "add",
    "sub",
    "ahead",
    "behind",
    "start",
    "stop",
    "pspread",
    "pshift",
    "prate",
    "var",
    "clear",
    "base",
    "spread",
    "otpow",
    "draftpow",
    "rlpow",
)


def misc(N=400, seed=1):
    rnd = random.Random(seed)
    e = Emu(R + "/artifacts/reference/snap_race0", fpcw=0x1E7F)
    e.save()
    T = Track(e)
    L = cars_in_order(e)
    ss = e.call(0x4EB320).eax
    sess = e.ru32(ss + 4)
    G = {
        d: dict(zip(GF, e.rf32(sess + 0x80 + d * 0x48, 18), strict=False))
        for d in (1, 2, 3)
    }
    st = {}
    e.hook(0x49C5A0, lambda e: st["mode"])
    e.hook(0x49C5B0, lambda e: st["laps"])
    bad = [0] * 5
    D = [e.ru32(a + 4) for a in L]
    dt = e.rf32(0x8E3550)
    dr = [
        e.ru32(e.call(e.ru32(0x8DE8D0 + e.ru32(a) * 0x68), eax=a, edx=4).eax + 4)
        for a in L
    ]

    def near(a, b, t=2e-05):
        return abs(a - b) <= t * max(1, abs(b))

    for _n in range(N):
        st["mode"] = mode = rnd.randint(1, 8)
        st["laps"] = laps = rnd.randint(1, 3)
        diff = rnd.randint(1, 3)
        tun = S(rnd.choice((0, 0.1, 0.55, 0.92, -0.16, 0.5)))
        e.wu32(sess + 0x7C, diff)
        e.wf32(sess + 0x6C, tun)
        base = rnd.random()
        prog = [
            S(base + rnd.uniform(-1, 1) * rnd.choice((20, 100, 600, 6000)) / T.len)
            for _ in L
        ]
        ks = []
        for a, d, r, p in zip(L, D, dr, prog, strict=False):
            e.call(0x4DF860, eax=a)
            g = e.rf32(d + 0x204)
            w = skill(e.ru32(r + 0x2C), G[diff]["base"], G[diff]["spread"], tun, mode)
            bad[0] += not near(g, w)
            ks.append(g)
            e.wf32(d + 0x64, p)
        ctl = [rnd.choice((1, 1, 1, 2, 5)) for _ in L]
        ctl = (
            ctl if ctl.count(5) < 4 else [1] * 6
        )  # 4 humans overrun the original's buffer: cannot happen
        [e.wu32(d + 0x11C, c) for d, c in zip(D, ctl, strict=False)]
        e.call(0x4E10E0)
        g = [e.rf32(d + 0xEC) for d in D]
        w = catchup(prog, ctl, ks, G, T.len)
        ok = all(near(a, b, 1e-4) for a, b in zip(g, w, strict=False))
        bad[1] += not ok
        ok or print("catchup", diff, prog, ctl, ks[-1], g, w)
        i = rnd.randrange(len(L))
        d = D[i]
        v = S(rnd.uniform(0, 60))
        k = S(rnd.random())
        e.wf32(d + 0x204, k)
        e.wf32(d + 0xD4, v)
        c = load(e, L[i])
        wh = e.ru32(e.ru32(c.M) + 0x9C)
        W = [e.ru32(wh + 0x100 + j * 0x10C) for j in range(4)]
        la, lo = ([S(rnd.uniform(3000, 12000)) for _ in W] for _ in "ab")
        [e.wf32(x + 0xA0, p, q) for x, p, q in zip(W, la, lo, strict=False)]
        th, br = rnd.choice(((1, 0), (0, 1), (0.4, 0), (0, 0.3), (0, 0)))
        e.wf32(c.M + 0x30, th, br)
        e.call(0x4E0CD0, eax=L[i])
        bad[2] += not near(e.rf32(c.M + 0x154), power(k, g[i], v, G, diff, tun, mode))
        x, y = grips(
            la, lo, S(th), S(br), e.rf32(e.ru32(c.M) + 0x14), e.r(wh + 0x106, 1)[0]
        )
        bad[3] += not (near(e.rf32(d + 0x108), x) and near(e.rf32(d + 0xE4), y))
        h = next(
            j
            for j, x in enumerate(L)
            if x == e.ru32(sess + 0x1B8 - 4 if 0 else sess + 0x1B4)
        )
        if i != h and prog[i] > 0:
            q = S(rnd.uniform(-1, 1))
            b = rnd.randint(0, 3)
            u = T.wrap(S(prog[i]))
            nd = T.node(u)
            e.wf32(d + 0x200, q)
            e.w(d + 0x1D9, bytes([b]))
            e.wf32(d + 0x68, u)
            e.w(d + 0x12, struct.pack("<h", nd))
            burn = rnd.choice((0, 2.0))
            e.wf32(e.ru32(D[h] + 0xC0) + 0x74, burn)
            e.wf32(c.M + 0x74, 0.0)
            z = 0.0
            j = nd
            straight = True
            while True:  # 0x4ea090: no corner tighter than 50 m in the next 250 m
                z = S(z + T.seg)
                if abs(T.rad[j]) < 50:
                    straight = False
                    break
                if z >= 250:
                    break
                j = (j + 1) % T.n
            f = e.call(0x4EA1E0, eax=L[i]).eax
            qq, ff = boost(q, prog[i], u, b, straight, prog[h], burn > 0, laps, T, dt)
            ok = near(e.rf32(d + 0x200), qq) and bool(f) == ff
            bad[4] += not ok
            if not ok and bad[4] < 5:
                print(
                    "boost",
                    q,
                    prog[i],
                    prog[h],
                    b,
                    u,
                    straight,
                    burn,
                    laps,
                    "->",
                    e.rf32(d + 0x200),
                    f,
                    "port",
                    qq,
                    ff,
                )
        e.restore()
        e.heap = e.base + 0x1000
    print(
        f"{N} cases; different: skill {bad[0]}, catchup {bad[1]}, power {bad[2]}, grip/decel {bad[3]}, boost {bad[4]}"
    )


def vectors(out):
    import json

    v = []
    for m, lane in ((1, 1), (4, 1), (8, 1), (1, 2), (1, 3)):
        main(v, m, lane)

    def sig(x):
        return (
            {k: sig(y) for k, y in x.items()}
            if isinstance(x, dict)
            else [sig(y) for y in x]
            if isinstance(x, list)
            else float("%.9g" % x)
            if isinstance(x, float)
            else x
        )

    json.dump(sig(v), open(out, "w"), separators=(",", ":"))
    print(len(v), "vectors")


if __name__ == "__main__" and sys.argv[1:2] == ["vectors"]:
    vectors(sys.argv[2])
elif __name__ == "__main__":
    misc() if sys.argv[1:] == ["misc"] else main()
