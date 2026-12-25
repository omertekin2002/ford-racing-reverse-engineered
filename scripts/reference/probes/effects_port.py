#!/usr/bin/env python3
"""Particle system, wheel effects, sparks, snow and boost overlay of fr3.exe as plain float32 Python, checked against the
original machine code in the emulator.   (fr3-tools venv python)
  effects_port.py check      run every routine on random states, print agreement
  effects_port.py vectors    print the tables of docs/original/effects.md
Arithmetic as in the running game (x87 control word 0x1e7f: 53-bit, round toward ZERO): plain f64 operations; S() = store to a f32 variable = truncate.
F() = a constant or an input that already is an f32."""

import sys
import os
import struct
import math
import random
import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))
np.seterr(all="ignore")


def F(x):
    return float(np.float32(x))


SNAP = H + "/../../../artifacts/reference/snap_race0"


def TR(x):
    return int(x)  # 0x5336da + fistp = truncate toward zero


def S(x):  # store as f32, toward zero
    x = float(x)
    y = np.float32(x)
    return float(np.nextafter(y, np.float32(0))) if abs(float(y)) > abs(x) else float(y)


# ---------------------------------------------------------------- random numbers
class Lcg16:  # 0x899220: 16-bit state, returns the new state / 65536
    def __init__(s, seed):
        s.s = seed & 0xFFFF

    def i(s):
        s.s = (s.s * 0x196611 + 0x3C6EF35F) & 0xFFFF
        return s.s

    def r(s):
        return F(s.i()) * F(1 / 65536)


class Lcg32:  # 0x58f3d4: ANSI rand; r15() in 0..32767
    def __init__(s, seed):
        s.s = seed & 0xFFFFFFFF

    def i(s):
        s.s = (s.s * 0x41C64E6D + 0x3039) & 0xFFFFFFFF
        return (s.s >> 16) & 0x7FFF

    def r(s):
        return F(s.i()) * F(3.05185094e-05)


# ---------------------------------------------------------------- animation curves (table 0x89c474)
def curve(k, t):
    t = F(t)
    one = F(1)
    if k == 0:
        return F(0)
    if k == 1:
        return t
    if k == 2:
        return one - t
    if k == 3:
        return t * t
    if k == 4:
        x = one - t
        return one - x * x
    if k == 5:
        return one - t * t
    if k == 6:
        x = (t / F(0.2) if t <= F(0.2) else (one - t) / F(0.8)) + F(-1)
        return one - x * x
    if k == 7:
        x = t / F(0.2) + F(-1) if t <= F(0.2) else F(0)
        return one - x * x
    if k == 8:
        return math.sin(t * F(3.14159274))
    if k == 9:
        return math.sin(t * F(2.64159274) + 0.5)
    if k == 10:
        if t < F(0.5):
            x = t * F(2) + F(-1)
            return one - x * x
        return one


# ---------------------------------------------------------------- vectors
def length(v):
    return S(math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]))


def dir_matrix(d):  # 0x42ca90 -> 0x42a410(yaw = atan2(x, z), pitch = asin(y))
    yaw = S(math.atan2(d[0], d[2]))
    p = d[1]
    pit = S(math.atan2(p, math.sqrt(max(0, 1 - p * p))))
    sy, cy, sp, cp = (
        S(q)
        for q in (
            math.sin(float(yaw)),
            math.cos(float(yaw)),
            math.sin(float(pit)),
            math.cos(float(pit)),
        )
    )
    return [
        [cy, F(0), -sy],
        [S(-sy * sp), cp, S(-(cy * sp))],
        [S(cp * sy), sp, S(cp * cy)],
    ]


# ---------------------------------------------------------------- spawn 0x46e5e0 (one particle, 'age' seconds old)
def spawn(em, fx, pos, age, rng):
    p = dict(
        life=S(em["life"] - age),
        total=F(em["life"]),
        pos=list(pos),
        t=F(0),
        size=F(0),
        y0=pos[1],
        c0=em["c0"],
        c1=em["c1"],
        s0=em["s0"],
        s1=em["s1"],
    )
    v = [S(d * em["speed"]) for d in em["dir"]]
    if em["spread"] > 0:
        a = S((rng.r() - 0.5) * em["spread"] * 2)
        b = S((rng.r() - 0.5) * em["spread"] * 2)
        m = dir_matrix(em["dir"])
        sb, cb, sa, ca = S(math.sin(b)), S(math.cos(b)), S(math.sin(a)), S(math.cos(a))
        local = [
            S(cb * sa * em["speed"]),
            S(sb * em["speed"]),
            S(cb * ca * em["speed"]),
        ]
        v = [
            S(local[0] * m[0][i] + local[1] * m[1][i] + local[2] * m[2][i])
            for i in range(3)
        ]
    p["vel"] = v
    return p


def spawn_times(
    timer, rate, dt
):  # 0x46dcc0: ages of the particles born this tick, new timer
    t = S(timer - F(dt))
    out = []
    if rate > 0:
        while t < 0:
            out.append(-t)
            t = S(1 / rate + t)
    return out, t


# ---------------------------------------------------------------- particle step 0x46dfe0 + 0x46e4c0; False = dies
def step(p, fx, dt):
    dt = F(dt)
    if p["life"] <= 0:
        return False
    if p["life"] < p["total"]:  # not moved on the tick it is born with age 0
        k = dt * F(1.8) if fx["drag"] else F(0)
        for i in range(3):
            p["pos"][i] = S(p["vel"][i] * dt + p["pos"][i])
        p["vel"][0] = S(p["vel"][0] - p["vel"][0] * k)
        p["vel"][2] = S(p["vel"][2] - p["vel"][2] * k)
        p["vel"][1] = S(p["vel"][1] - fx["gravity"] * dt)
    t = S(1 - p["life"] / p["total"])
    t = min(max(t, F(0)), F(1))
    p["t"] = t
    if fx["bounce"] and p["pos"][1] < p["y0"]:
        p["pos"][1] = p["y0"]
        p["vel"][1] = S(-(p["vel"][1] * F(0.4)))
    old = p["size"]
    p["size"] = (
        S((p["s1"] - p["s0"]) * curve(fx["growth"], t) + p["s0"])
        if fx["growth"]
        else p["s0"]
    )
    if fx["base"]:
        p["pos"][1] = S((p["size"] - old) + p["pos"][1])
    p["life"] = S(p["life"] - dt)
    return True


# ---------------------------------------------------------------- colour of a drawn particle (0x46faa0)
def colour(
    p, fx, dist, half_px, view_w
):  # returns b,g,r,a before the additive premultiply; None = not drawn
    c0, c1 = ([(c >> s) & 255 for s in (0, 8, 16, 24)] for c in (p["c0"], p["c1"]))
    if fx["colour"] or fx["fade"]:
        a, b = curve(fx["colour"], p["t"]), curve(fx["fade"], p["t"])
        c = [TR((F(c1[i]) - F(c0[i])) * a + F(c0[i])) & 255 for i in range(3)] + [
            TR((F(c1[3]) - F(c0[3])) * b + F(c0[3])) & 255
        ]
    else:
        c = c0
    return c


# ---------------------------------------------------------------- wheel effects
def clamp255(x):
    return F(0) if x < 0 else F(255) if x > 255 else x


def lit(
    argb, light, k
):  # 0x5181d0: light = 3 floats r,g,b (ambient + directional, 0..2)
    a, r, g, b = argb >> 24, argb >> 16 & 255, argb >> 8 & 255, argb & 255
    o = []
    for c, lit in zip((r, g, b), light, strict=False):
        x = clamp255(F(c) * F(lit))
        o.append(TR(F(c) + (x - F(c)) * F(k)) & 255)
    return a << 24 | o[0] << 16 | o[1] << 8 | o[2]


def scaled(argb, k):  # 0x40ed40
    o = [TR(clamp255(F(argb >> s & 255) * F(k))) for s in (16, 8, 0)]
    return argb & 0xFF000000 | o[0] << 16 | o[1] << 8 | o[2]


def jitter(argb, rng):
    return scaled(argb, rng.r() * F(0.4) + F(0.8))  # 0x519d30


def ramp(cur, target, up, down, dt):  # one of the three ramps of 0x518630
    cur, target = F(cur), F(target)
    if cur < target:
        x = S(F(dt) * F(up) + cur)
        return min(x, target)
    if cur > target:
        x = S(cur - F(dt) * F(down))
        return max(x, target)
    return cur


def smoke_intensity(
    cur, wheel, ground, speed, slip, lat, gear, rpm, thr, brake, hand, steer, sst, dt
):
    """0x518630: smoke amount 0..1 of one wheel"""
    burn = side = brk = F(0)
    speed = F(speed)
    if ground:
        if (
            speed < 7
            and rpm >= 4500
            and not (sst > 0)
            and 0 < gear <= 2
            and slip > F(0.9)
        ):
            burn = F(0.9)
        if lat > F(0.2):
            side = (F(lat) + F(-0.2)) * F(5) * F(0.625)
            if wheel < 2 and speed < 10:
                side = side * F(0.1)
    if speed > 2:
        if brake > F(0.8):
            brk = (
                ((F(brake) + F(-0.8)) * F(5))
                * (
                    F(1) + F(steer)
                    if wheel == 0
                    else F(1) - F(steer)
                    if wheel == 1
                    else F(0)
                )
                * F(0.6)
            )
        if hand > F(0.95) and wheel >= 2:
            brk = max(brk, F(0.9))
        if speed < 10:
            brk = (speed + F(-2)) * F(0.125) * brk
        brk = min(max(brk, F(0)), F(1))
    v = max(
        ramp(cur, burn, 1.5, 0.25, dt),
        ramp(cur, side, 1.75, 1, dt),
        ramp(cur, brk, 1.75, 0.75, dt),
    )
    return min(v, F(1))


def rubber(w, m, light, rng):  # 0x5189b0: emitter settings of tyre smoke, None = off
    strength = min(F(w["amount"]), F(1))
    a = TR(strength * strength * F(96))
    if w["amount"] <= 0 or a <= 0:
        return None
    col = lit(a << 24 | 0xDCE2EE, light, 0.75)
    k = -(F(w["rpm"]) * F(0.001)) * F(3)
    sp = F(w["speed"])
    d = [(F(w["dir"][i]) * sp) * F(0.2) + m[2][i] * k for i in range(3)]
    left = w["i"] in (0, 2)
    for i in range(3):
        r = rng.r() * F(1.375)
        d[i] = (F(0.5) - r if left else r + F(-0.5)) * m[0][i] + d[i]
    rng.r()  # w component
    for i in range(3):
        d[i] = ((rng.r() + F(-0.5)) * F(2)) * m[2][i] + d[i]
    rng.r()
    d[1] = F(0)
    pos = [F(w["pos"][0]), F(w["pos"][1]) + F(0.08), F(w["pos"][2])]
    if sp <= F(7.5):
        life, rate = F(2), F(8)
    elif sp >= 45:
        life, rate = F(1), F(100)
    else:
        t = (sp + F(-7.5)) * F(0.0266666673)
        rate = t * F(92) + F(8)
        life = t * F(-1) + F(2)
    W = F(w["width"])
    rl = rng.r()
    q = [rng.r() for _ in range(4)]
    pos = [pos[i] + (q[i] * W) * m[0][i] for i in range(3)]
    pos = [pos[i] - m[0][i] * (W * F(0.5)) for i in range(3)]
    life = (life * F(0.4)) * rl + life
    return dict(
        pos=pos, vel=d, c0=col & 0xFFFFFF, c1=col, rate=rate, life=life
    )  # start alpha 0, end alpha a


def wheel_effect(kind, w, m, light, rng, big, overhang):
    """kind: 'grass' 0x519040, 'sand' 0x5195c0, 'snow' 0x519100, 'mud' 0x519300, 'stream' 0x5197c0. w: + ground, tex colours.
    big = the wheel index drawn for this car and tick (trunc(r*3) + 2). None = off, else emitter name and settings"""
    sp = F(w["speed"])
    if sp < 4 or w["rpm"] < 20:
        return None
    pos = [F(q) for q in w["pos"]]
    r, u, fw = m
    right = w["i"] & 1
    if kind == "grass":
        return dict(
            em="GRASS",
            pos=pos,
            vel=[fw[0] * F(-2.5), F(2), fw[2] * F(-2.5)],
            cols=[w["tex"]],
        )
    if kind == "stream":
        v = [
            (q * F(2) if right else -(q * F(2))) + uu
            for q, uu in zip(r, u, strict=False)
        ]
        n = F(1) / length(v)
        k = (F(0.0153846154) * sp) * F(3)
        return dict(em="STREAM", pos=pos, vel=[k * (q * n) for q in v], cols=[])
    v = [(sp * F(0.5)) * F(q) for q in w["dir"]]
    low = w["i"] != big
    col = lit(jitter(w["ground"], rng), light, 0.75)
    if low and w["i"] < 2:
        k = sp * F(0.1)
        v = [q + (rr * k if right else -(rr * k)) for q, rr in zip(v, r, strict=False)]
    if kind != "mud":
        return dict(
            em=kind.upper() + "_LOW" * low, pos=pos, vel=v, cols=[scaled(col, 1.4)]
        )
    return dict(
        em="MUD" + "_LOW" * low,
        pos=pos,
        vel=v,
        cols=[col, scaled(col, 0.95), scaled(col, 1.05)],
        growth=0 if w["i"] < 2 else 3 if overhang > F(0.9) else 1,
    )


def sparks(speed_vec, normal, contact, floor_y, rng, start):
    """0x46bd50: v = |speed|; n iterations i = start.. while < end. One particle per ring entry; see effects.md 6"""


# ================================================================ checks against the original
def fbits(x):
    return struct.unpack("<I", struct.pack("<f", float(x)))[0]


class Orig:
    def __init__(s):
        s.e = Emu(SNAP, fpcw=0x1E7F)
        s.e.save()

    def effects(s):
        e = s.e
        o = []
        for i in range(e.ru32(0x590648)):
            a = 0x899330 + i * 0xF8
            b = e.r(a, 0xF8)

            def g(k, b=b):
                return struct.unpack_from("<f", b, k)[0]

            def u(k, b=b):
                return struct.unpack_from("<I", b, k)[0]

            o.append(
                dict(
                    i=i,
                    name=b[:64].split(b"\0")[0].decode(),
                    gravity=F(g(0xC8)),
                    growth=b[0xF0],
                    colour=b[0xF1],
                    fade=b[0xF2],
                    base=b[0xF3] & 2,
                    bounce=b[0xF4],
                    drag=b[0xF5],
                    zwrite=b[0xF6],
                    add=b[0xF7],
                    s0=[F(g(0x80 + 4 * k)) for k in range(3)],
                    s1=[F(g(0x8C + 4 * k)) for k in range(3)],
                    c0=[u(0x98 + 4 * k) for k in range(3)],
                    c1=[u(0xA4 + 4 * k) for k in range(3)],
                    life=[F(g(0xB0 + 4 * k)) for k in range(3)],
                    spread=F(g(0xCC)),
                    rate=F(g(0xD0)),
                    n=(u(0xE4), u(0xE8), u(0xEC)),
                    slot=u(0xE0),
                )
            )
        return o


def close(a, b, eps=2e-6):
    return abs(float(a) - float(b)) <= eps * max(1, abs(float(b)))


def check():
    R = random.Random(5)
    orig = Orig()
    e = orig.e
    fx = orig.effects()
    res = {}

    def rec(n, ok):
        r = res.setdefault(n, [0, 0])
        r[0] += bool(ok)
        r[1] += 1

    for k in range(11):
        h = e.ru32(0x89C474 + 4 * k)
        for j in range(101):
            t = F(j / 100)
            rec("curve", close(curve(k, t), e.call(h, stack=[e.f(float(t))]).st0))
    # emitters + particles: one group with one emitter, own list head
    for _it in range(300):
        e.restore()
        x = R.choice(fx)
        g = e.alloc(0x60)
        em = e.alloc(0xB0)
        e.w(g, bytes(0x60))
        e.w(em, bytes(0xB0))
        e.wu32(g, em)
        e.wu32(g + 0x20, 1)
        e.wu32(0x590684, g)
        e.call(0x46D7C0, eax=g, edx=x["i"] << 1 | 1)
        vel = [R.uniform(-9, 9) for _ in range(3)]
        p0 = [R.uniform(-900, 900) for _ in range(3)]
        v = e.alloc(16)
        q = e.alloc(16)
        e.wf32(v, *vel, 0.0)
        e.wf32(q, *p0, 1.0)
        e.call(0x46DC30, eax=em)
        e.call(0x46E940, eax=em, edx=q)
        e.call(0x46E860, eax=em, edx=v)
        seed = R.randrange(65536)
        e.wu32(0x899220, seed)
        rng = Lcg16(seed)
        dt = R.choice([1 / 60, 1 / 30, 0.0166, 0.1])
        sp = length([F(a) for a in vel])
        inv = F(1) / sp
        d = [F(a) * inv for a in vel]
        P = []
        timer = F(0)
        pos = [F(a) for a in p0]
        ns, nc, nl = x["n"]
        si = ci = li = 0
        ok = True
        prev = None
        e.wf32(0x89C470, 0.0)
        ticks = R.choice([3, 30, 90])
        for _tick in range(ticks):
            e.call(0x46DC60, stack=[e.f(dt), 0, 0])
            ages, timer = spawn_times(timer, x["rate"], dt)
            old = (
                [F(0)] * 3
                if prev is None
                else [(prev[i] - pos[i]) * (F(1) / F(dt)) for i in range(3)]
            )
            prev = list(pos)
            for a in ages:
                c = dict(
                    life=x["life"][li],
                    speed=sp,
                    dir=d,
                    spread=x["spread"],
                    c0=x["c0"][ci],
                    c1=x["c1"][ci],
                    s0=x["s0"][si],
                    s1=x["s1"][si],
                )
                si = (si + 1) % ns
                ci = (ci + 1) % nc
                li = (li + 1) % nl
                P.insert(
                    0,
                    spawn(
                        c,
                        x,
                        [S((d[i] * sp + old[i]) * a + pos[i]) for i in range(3)],
                        a,
                        rng,
                    ),
                )
            P = [p for p in P if step(p, x, dt)]
        a = e.ru32(g + 4)
        n = 0
        for p in P:
            if not a:
                ok = False
                break
            w = e.rf32(a, 20)
            ok &= (
                all(
                    close(p["pos"][i], w[i], 3e-6)
                    and close(p["vel"][i], w[4 + i], 2e-6)
                    for i in range(3)
                )
                and close(p["size"], w[16])
                and close(p["life"], w[13])
                and close(p["t"], w[12])
            )
            a = e.ru32(a + 0x4C)
        rec("emitter + particles, " + ("%d" % len(P) and "whole life"), ok and not a)
        if not ok or a:
            print(
                "  differs:",
                x["name"],
                "dt",
                dt,
                "tick",
                ticks - 1,
                [(i, p["pos"], p["vel"], p["size"]) for i, p in enumerate(P)][:2],
                e.rf32(e.ru32(g + 4), 20),
            )
    for _it in range(400):
        e.restore()
        c = R.getrandbits(32)
        k = R.uniform(0, 1.6)
        rec(
            "0x40ed40 scale",
            e.call(0x40ED40, eax=c, stack=[e.f(k)]).eax == scaled(c, k),
        )
        s = R.randrange(65536)
        e.wu32(0x899220, s)
        rec("0x519d30 jitter", e.call(0x519D30, eax=c).eax == jitter(c, Lcg16(s)))
        car = e.alloc(8)
        cd = e.alloc(0x400)
        ob = e.alloc(0x100)
        ar = e.alloc(0x100)
        e.wu32(car + 4, cd)
        e.wu32(cd + 0xC4, ob)
        e.wu32(ob + 0x70, 4)
        e.wu32(ob + 0x74, ar)
        A = [R.uniform(0, 0.6) for _ in range(3)]
        B = [R.uniform(0, 1.2) for _ in range(3)]
        e.wf32(ar + 0x30, *A)
        e.wf32(ar + 0x40, *B)
        L = [F(b) + F(a) for a, b in zip(A, B, strict=False)]
        rec(
            "0x5181d0 lit",
            e.call(0x5181D0, eax=car, edx=c, stack=[e.f(0.75)]).eax == lit(c, L, 0.75),
        )
        # wheel record
        W = e.alloc(0x60)
        fxp = e.alloc(0x40)
        mo = e.alloc(0x100)
        ty = e.alloc(0x50)
        emi = e.alloc(0xB0)
        mat = e.alloc(64)
        e.w(emi, bytes(0xB0))
        e.wu32(emi + 0x88, 1, 1, 1)
        wh, gr = R.randrange(4), R.random() < 0.8
        sp = R.choice([R.uniform(0, 12), R.uniform(0, 60)])
        slip, lat = R.random(), R.random()
        gear = R.randrange(-1, 5)
        rpm = R.uniform(2000, 8000)
        br, hb, st = R.random(), R.choice([0, 1.0]), R.uniform(-1, 1)
        sst = R.choice([0, 0.5])
        cur = R.random()
        dt = 1 / 60
        e.wu32(W, car, mo)
        pos = [R.uniform(-500, 500) for _ in range(3)]
        dr = [R.uniform(-0.6, 0.6) for _ in range(3)]
        e.wf32(W + 8, *pos, 1.0)
        e.wf32(W + 0x18, *dr, 0.0)
        e.wu32(W + 0x30, wh)
        e.wu32(W + 0x38, int(gr))
        e.wu32(W + 0x3C, fxp, ty)
        wr = R.uniform(0, 2000)
        e.wf32(W + 0x48, wr, sp, lat, slip)
        e.wf32(mo + 0x8C, rpm)
        e.wf32(mo + 0x80, sst)
        e.w(mo + 0x11, bytes([gear & 255]))
        e.wf32(mo + 0x34, br, hb)
        e.wf32(mo + 0x44, st)
        e.wf32(fxp + 8, cur)
        e.wf32(ty + 0x30, 0.245)
        e.wu32(fxp + 0x30, emi)
        e.call(0x518630, eax=W, stack=[e.f(dt)])
        v = smoke_intensity(
            cur, wh, gr, sp, slip, lat, gear, rpm, 0, br, hb, st, sst, dt
        )
        rec("0x518630 smoke amount", close(e.rf32(fxp + 8), v, 1e-7))
        a = R.uniform(0, 1)
        e.wf32(fxp + 8, a)
        an = R.uniform(-3, 3)
        M = [
            [F(math.cos(an)), F(0), F(-math.sin(an))],
            [F(0), F(1), F(0)],
            [F(math.sin(an)), F(0), F(math.cos(an))],
        ]
        for i in range(3):
            e.wf32(mat + 16 * i, *[float(q) for q in M[i]], 0.0)
        e.wu32(0x8F7030, mat)
        e.wu32(0x899220, s)
        e.call(0x5189B0, eax=W)
        r = rubber(
            dict(amount=a, rpm=wr, speed=sp, dir=dr, i=wh, pos=pos, width=0.245),
            M,
            L,
            Lcg16(s),
        )
        on = e.ru32(emi)
        if r is None:
            rec("0x5189b0 rubber", on == 0)
            continue
        ev = e.rf32(emi, 0x20)
        evel = [ev[10 + i] * ev[14] for i in range(3)]
        rec(
            "0x5189b0 rubber",
            on == 1
            and all(
                close(r["pos"][i], ev[2 + i]) and close(r["vel"][i], evel[i], 4e-6)
                for i in range(3)
            )
            and close(r["rate"], ev[17])
            and close(r["life"], ev[18])
            and e.ru32(emi + 0x6C) == r["c0"]
            and e.ru32(emi + 0x78) == r["c1"],
        )
    # the other wheel effects
    names = [
        "GRASS",
        "SAND",
        "SAND_LOW",
        "MUD",
        "MUD_LOW",
        "STREAM",
        "RUBBER",
        "SNOW",
        "SNOW_LOW",
    ]
    for _it in range(1000):
        e.restore()
        kind, fn = R.choice(
            [
                ("grass", 0x519040),
                ("sand", 0x5195C0),
                ("snow", 0x519100),
                ("mud", 0x519300),
                ("stream", 0x5197C0),
            ]
        )
        car = e.alloc(8)
        cd = e.alloc(0x400)
        ob = e.alloc(0x100)
        ar = e.alloc(0x100)
        e.wu32(car + 4, cd)
        e.wu32(cd + 0xC4, ob)
        e.wu32(ob + 0x70, 4)
        e.wu32(ob + 0x74, ar)
        A = [R.uniform(0, 0.6) for _ in range(3)]
        B = [R.uniform(0, 1.2) for _ in range(3)]
        e.wf32(ar + 0x30, *A)
        e.wf32(ar + 0x40, *B)
        L = [F(b) + F(a) for a, b in zip(A, B, strict=False)]
        W = e.alloc(0x60)
        fxp = e.alloc(0x40)
        mat = e.alloc(64)
        wh = R.randrange(4)
        big = R.randrange(2, 5)
        sp = R.uniform(3, 60)
        wr = R.uniform(10, 900)
        pos = [R.uniform(-500, 500) for _ in range(3)]
        dr = [R.uniform(-0.6, 0.6) for _ in range(3)]
        g, t = R.getrandbits(32), R.getrandbits(32)
        ov = R.uniform(0.5, 1.3)
        s = R.randrange(65536)
        e.wu32(W, car, 0)
        e.wf32(W + 8, *pos, 1.0)
        e.wf32(W + 0x18, *dr, 0.0)
        e.wu32(W + 0x28, g, t, wh)
        e.wu32(W + 0x3C, fxp)
        e.wf32(W + 0x48, wr, sp)
        an = R.uniform(-3, 3)
        tl = R.uniform(-0.2, 0.2)
        M = [
            [F(math.cos(an)), F(tl), F(-math.sin(an))],
            [F(-tl), F(1), F(0)],
            [F(math.sin(an)), F(0), F(math.cos(an))],
        ]
        for i in range(3):
            e.wf32(mat + 16 * i, *[float(q) for q in M[i]], 0.0)
        e.wu32(0x8F7030, mat)
        ems = [e.alloc(0xB0) for _ in names]
        for _i, q in enumerate(ems):
            e.w(q, bytes(0xB0))
            e.wu32(q + 0x88, 3, 3, 3)
        e.wu32(fxp + 0x18, *ems)
        e.wu32(0x899220, s)
        e.hook(0x519EC0, lambda e, ov=ov: 3 if ov > 0.9 else 1)
        e.call(fn, eax=W, edx=big)
        r = wheel_effect(
            kind,
            dict(i=wh, speed=sp, rpm=wr, pos=pos, dir=dr, ground=g, tex=t),
            M,
            L,
            Lcg16(s),
            big,
            F(ov),
        )
        on = [n for n, q in zip(names, ems, strict=False) if e.ru32(q)]
        if r is None:
            rec("wheel " + kind, not on)
            continue
        q = ems[names.index(r["em"])]
        ev = e.rf32(q, 0x20)
        rec(
            "wheel " + kind,
            on == [r["em"]]
            and all(
                close(r["pos"][i], ev[2 + i])
                and close(r["vel"][i], ev[10 + i] * ev[14], 4e-6)
                for i in range(3)
            )
            and all(
                e.ru32(q + 0x6C + 4 * i) == c & 0xFFFFFF == e.ru32(q + 0x78 + 4 * i)
                for i, c in enumerate(r["cols"])
            )
            and ("growth" not in r or e.r(q + 0xA8, 1)[0] == r["growth"]),
        )
    for n, (a, b) in res.items():
        print(f"{n:32s} {a}/{b}")


if __name__ == "__main__":
    if sys.argv[1:] == ["check"]:
        check()
    if sys.argv[1:] == ["vectors"]:
        print("curves k: t = 0, .1, .2, .4, .6, .8, 1")
        [
            print(
                k,
                *["%.6g" % float(curve(k, t)) for t in (0, 0.1, 0.2, 0.4, 0.6, 0.8, 1)],
            )
            for k in range(11)
        ]
        print("lcg16 from 1:", [Lcg16.i(r) for r in [Lcg16(1)] for _ in range(4)])
        game = Orig()
        fx = {x["name"]: x for x in game.effects()}
        for name, v, seed in (
            ("RUBBER", (3.0, 0.0, 4.0), 1234),
            ("SAND", (0.0, 0.0, 10.0), 1234),
            ("GRASS", (1.0, 2.0, -1.0), 7),
        ):
            x = fx[name]
            rng = Lcg16(seed)
            sp = length([F(q) for q in v])
            d = [S(F(q) * S(1 / sp)) for q in v]
            em = dict(
                life=x["life"][0],
                speed=sp,
                dir=d,
                spread=x["spread"],
                c0=x["c0"][0],
                c1=x["c1"][0],
                s0=x["s0"][0],
                s1=x["s1"][0],
            )
            ages, timer = spawn_times(F(0), x["rate"], F(0.0166))
            print(
                name,
                "velocity",
                v,
                "seed",
                seed,
                "ages",
                [float(a) for a in ages],
                "timer",
                float(timer),
            )
            p = spawn(em, x, [S(d[i] * sp * ages[0]) for i in range(3)], ages[0], rng)
            for t in range(1, 31):
                step(p, x, 0.0166)
                if t in (1, 2, 10, 30):
                    print(
                        "  tick",
                        t,
                        "pos",
                        *["%.7g" % float(q) for q in p["pos"]],
                        "vel",
                        *["%.7g" % float(q) for q in p["vel"]],
                        "size %.7g life %.7g" % (float(p["size"]), float(p["life"])),
                        "bgra",
                        colour(p, x, 0, 0, 0),
                    )
        print("smoke amount after one tick of 1/60, from 0.3:")
        for a in (
            (2, True, 20, 0.1, 0.6, 2, 3000, 0, 0, 0, 0, 0),
            (0, True, 20, 0.1, 0.1, 2, 3000, 0, 1.0, 0, 0.5, 0),
            (1, True, 20, 0.1, 0.1, 2, 3000, 0, 1.0, 0, 0.5, 0),
            (3, True, 8, 0.1, 0.1, 2, 3000, 0, 0, 1.0, 0, 0),
            (2, True, 3, 0.95, 0, 1, 5000, 0, 0, 0, 0, 0),
            (2, False, 20, 0, 0, 2, 3000, 0, 0, 0, 0, 0),
        ):
            print(
                "  ",
                a,
                "%.7g"
                % float(smoke_intensity(0.3, *a[:3], a[3], a[4], *a[5:], 1 / 60)),
            )
