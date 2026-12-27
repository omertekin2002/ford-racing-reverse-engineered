#!/usr/bin/env python3
"""Executable form of docs/original/car-tyres-suspension.md: every formula of the spec, compared BIT FOR BIT with the original machine code.
  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY scripts/reference/probes/car-tyres-suspension_model.py [test ...]      random states of the 6 grid cars (N=rounds in the environment, default 40)
  $PY scripts/reference/probes/car-tyres-suspension_model.py --vectors       the test-vector tables of the document
Arithmetic (x87 control word 0x1e7f, physics-core.md section 1): every + - * / sqrt is rounded to 53 bits TOWARD ZERO (class X below overloads the operators), every S(..) is a store
that TRUNCATES to f32. F64=1 in the environment uses ordinary nearest f64 operations instead: that is NOT enough here (see the document, section 0).
The functions work on a memory object m (m.f, m.u, m.b, m.wf, m.wu, m.wb) with the game's own offsets; c holds the pointers of one car."""

import sys
import os
import math
import random
import importlib
import importlib.util

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path[:0] = [R + "/scripts/reference", R + "/scripts/reference/probes"]
V = importlib.import_module("car-drivetrain_vectors")
V.PC = 0x1E7F
K = importlib.import_module("physics-core_check")
P = K.P
P.EXACT = os.environ.get("F64") is None  # F64=1: vector helpers in nearest f64


class X(
    float
):  # a value on the x87 stack: operators with the original's per-operation chop
    __slots__ = ()

    def __add__(a, b):
        return X(P.A(float(a), float(b)))

    __radd__ = __add__

    def __sub__(a, b):
        return X(P.B(float(a), float(b)))

    def __rsub__(a, b):
        return X(P.B(float(b), float(a)))

    def __mul__(a, b):
        return X(P.M(float(a), float(b)))

    __rmul__ = __mul__

    def __truediv__(a, b):
        return X(P.D(float(a), float(b)))

    def __rtruediv__(a, b):
        return X(P.D(float(b), float(a)))

    def __neg__(a):
        return X(-float(a))

    def __abs__(a):
        return X(abs(float(a)))


def x3(fn):
    return lambda *a: [X(v) for v in fn(*a)]


def S(x):
    return X(P.S(float(x)))


def f32(x):
    return X(P.f32(x))


def dot(a, b):
    return X(P.dot(a, b))


cross, norm, rot, rotT = map(x3, (P.cross, P.norm, P.rot, P.rotT))
add_force = P.add_force


def sqrt(x):
    return X(P.Q(float(x)))


atan2, sin, cos, tan, acos = (
    lambda *a, g=g: X(g(*a))
    for g in (math.atan2, math.sin, math.cos, math.tan, math.acos)
)


class Mem(K.Mem):
    def f(s, a):
        return X(K.Mem.f(s, a))


def v3(m, a):
    return [m.f(a), m.f(a + 4), m.f(a + 8)]


def mat(m, a):
    return [v3(m, a), v3(m, a + 16), v3(m, a + 32)]


def clamp(x, a, b):
    return a if x < a else b if x > b else x


D2R, R2D, TAU, PI = f32(0.0174532924), f32(57.2957802), f32(6.28318548), f32(3.14159274)
HUMAN, AI = 5, 1


class Car:
    """pointers of car i of a snapshot (also sets the per-car globals like 0x50c910 does)"""

    def __init__(s, e, i):
        s.e = e
        s.i = i
        s.m, s.st = V.car(e, i)
        s.ph = e.ru32(s.m)
        s.b = e.ru32(s.ph + 0x2C)
        s.pt = e.ru32(s.ph + 0x9C)
        s.ent = e.ru32(e.ru32(s.ph + 0xC) + 4)
        s.setup, s.ctl, s.body = (e.ru32(s.st + o) for o in (0x294, 0x298, 0x2A0))
        s.kind = e.ru32(s.ent + 0x11C)
        s.p = [s.pt + w * 0x10C for w in range(14)]
        s.W = [e.ru32(q + 0x100) for q in s.p[:4]]
        s.ty = [e.ru32(s.st + 0x2B0 + 4 * w) for w in range(4)]

    def g(s, a):
        return s.e.rf32(a)

    def v(s, a):
        return s.e.rf32(a, 3)

    def M(s, a):
        return [s.v(a), s.v(a + 16), s.v(a + 32)]


def ax(c, w, o):
    return c.g(
        c.setup + o + 4 * (1 + w // 2)
    )  # setup value of the wheel's axle; o = offset of the pair - 4


def table(m, ty, off, n):  # a table that is not authored is taken from the parent tyre
    while not m.u(ty + off):
        ty = m.u(ty + 0x14)
    a = m.u(ty + off)
    return [m.f(a + 4 * k) for k in range(n)]


def lerp10(t, x):  # 0x5017a0 -> not stored
    i = min(max(int(x), 0), len(t) - 2)
    return (t[i + 1] - t[i]) * clamp(S(x - i), 0.0, 1.0) + t[i]


def combined(
    t, cols, slip, ang
):  # 0x5010c0 (11 columns) / 0x501250 (21 columns) -> not stored
    rows = len(t) // cols
    d = S(abs(ang) * R2D)
    r = 0
    while r < rows - 1 and t[r * cols] < d:
        r += 1
    r = max(r - 1, 0)
    a = S(S(d - t[r * cols]) / (t[(r + 1) * cols] - t[r * cols]))
    x = slip * f32(0.1) if cols == 11 else slip * 0.19  # 0.19 is a double
    i = min(max(int(x), 0), cols - 3)
    k = clamp(S(S(x) - i), 0.0, 1.0)

    def q(c):
        return a * (t[(r + 1) * cols + c] - t[r * cols + c]) + t[r * cols + c]

    return q(i + 1) + (q(i + 2) - q(i + 1)) * k


LONG, LAT = (0x44, 99, 11), (0x48, 210, 21)


def look(m, ty, T, slip, ang):
    return combined(table(m, ty, T[0], T[1]), T[2], slip, ang)


def patch(m, ty, cc):  # 0x5222e0: area * |cos|^108
    a = S(m.f(ty + 0x2C) * m.f(ty + 0x30))
    if cc != 0:
        q = cc * cc
        q = q * (q * q)
        q = q * (q * q)
        q = q * (q * q)
        a = S(abs(q * q) * a)
    return max(a, 0.0)


def grip(m, c, w, load):  # 0x500ed0
    W, p, ty = c.W[w], c.p[w], c.ty[w]
    mu = clamp(m.f(0x8F9574 + m.b(p + 0x106) * 0x24 + 0x10), 0.0, 1.0)
    area = patch(m, ty, m.f(W + 0xC0))
    q = clamp(S(area / f32(0.1)), 0.0, 1.0)
    h = f32(0.15)
    s = S((1 - h) + (1 - q) * h)
    vl = S(lerp10(table(m, ty, 0x4C, 10), S(load * f32(0.01))) * 100)
    F = S((m.f(W + 0xB0) * m.f(p + 0x78)) * (area * f32(5.4) + f32(0.8)))
    mu = S(mu * s)
    m.wf(W + 0xAC, mu)
    F = S(S((F * vl) * mu) * m.f(0x595230))
    return S(F * 1.25) if c.kind == AI else F


def basis(n, h):  # 0x42a800: rows right, up, forward
    if abs(n[1]) <= f32(1e-4):
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    s, k = S(sin(h)), S(cos(h))
    F = [s, S(-(n[0] * s + n[2] * k) / n[1]), k]
    length = 1 / sqrt(dot(F, F))
    F = [S(x * length) for x in F]
    return [cross(n, F), list(n), F]


def wv4(m, a, v):
    P.wv(m, a, list(v) + [0.0])


def tyre(m, c, w):  # 0x4ff9d0
    p, W, ty = c.p[w], c.W[w], c.ty[w]
    inv = m.f(0x5948D0)
    n = v3(m, p + 0x74)

    def g(o):
        return m.f(W + o)

    def put(o, x):
        return m.wf(W + o, x)

    if w <= 1:
        B = basis(n, S(g(0xD0) + m.f(c.ph + 0x1C)))
    else:
        r = cross(n, v3(m, c.b + 0x20))
        B = [r, n, cross(r, n)]
    [wv4(m, W + 16 * i, B[i]) for i in range(3)]
    load = S(g(0xF0) * m.f(0x5948C4) + m.f(ty + 0x34))
    R0 = m.f(ty + 0x28)
    if load <= 0:
        [
            put(o, 0.0)
            for o in (0xA8, 0xD8, 0x90, 0x94, 0x98, 0x9C, 0x80, 0x84, 0x88, 0x8C)
        ]
        [put(o, 1.0) for o in (0xD4, 0xDC, 0xE4, 0xE8)]
        return
    P0 = v3(m, p + 0x50)
    v = [
        S(x + y)
        for x, y in zip(v3(m, c.b + 0x5D0), cross(P0, v3(m, c.ph + 0x8C)), strict=False)
    ]
    sp = S(sqrt(dot(v, v)))
    u = [S(x * (1 / sp)) for x in v] if sp > 0 else v
    ws = S(((g(0xC4) * f32(1 / 60)) * R0) * TAU)
    vl = S(dot(v, B[2]))
    slip = 20.0 if vl == 0 else S((1 - abs(ws / vl)) * 100)
    sg = -1.0 if ws > vl else 1.0
    slip = clamp(abs(slip), 0.0, 100.0)
    Fy = grip(m, c, w, load)
    put(0xA8, Fy)
    Fx = S(Fy / g(0xB0) * m.f(ty + 0x18)) if g(0xB0) > 0 else Fy
    if m.f(c.m + 0x74) > 0:
        Fy = S(Fy * 1.25)
        Fx = S(Fx * 2)
        Fy = S(Fy * (1.5 if c.kind == AI else 1.25))
    t = sp * f32(0.4)
    t = t * S(t)
    t = clamp(S(t * S(t)), 0.0, 1.0)
    co = min(abs(S(dot(B[2], u))), 1.0)
    s = -1.0 if dot(B[0], u) < 0 else 1.0
    al = S(acos(co))
    dc = S(co * s)
    e0 = S(sg * slip)
    cx = S(look(m, ty, LONG, slip, al))
    cy = look(m, ty, LAT, slip, al)
    X = S((cy * s) * Fy)
    Z = S((cx * sg) * Fx)
    cy = S(cy)
    q = g(0x80)
    if abs(g(0xC4)) > 60 and m.f(c.setup + 0x18) != 0:
        k = S(abs((g(0xC8) * f32(0.159154937)) * m.f(c.setup + 0x18)))
        k = S(k * 5) if abs(q) > abs(X) else k
        X = S((X - q) * min(k, 1.0) + q)
        put(0x80, X)
    else:
        put(0x80, 0.0)
    mass = m.f(c.ph + 0x10)
    if t < 1:
        z0 = S(look(m, ty, LONG, slip, 0.0))
        X0 = S(((dot(v, B[0]) * inv) * mass) * 0.25)
        Z0 = S((z0 * sg) * S(S(abs(ws - vl) * inv) * mass))
    put(0xA0, S(look(m, ty, LAT, slip, f32(0.244346097)) * Fy))
    put(0xA4, S(look(m, ty, LONG, 14.0, al) * Fx))

    def mix(a, b):
        return S((b - a) * t + a)

    old = [g(0x80 + 4 * k) for k in range(4)]
    if t < 1:
        X, Z = mix(X0, X), mix(Z0, Z)
        P.wv(
            m,
            W + 0x90,
            [mix(a, b) for a, b in zip((X0, 0.0, 0.0, 0.0), old, strict=False)],
        )
        put(0xE4, mix(0.0, cy))
        put(0xE8, mix(z0, cx))
        put(0xDC, mix(0.0, dc))
        put(0xD4, mix(0.0, al))
        put(0xD8, slip)
        put(0xE0, mix(e0, e0))
    else:
        P.wv(m, W + 0x90, old)
        [
            put(o, x)
            for o, x in (
                (0xE4, cy),
                (0xE8, cx),
                (0xDC, dc),
                (0xD4, al),
                (0xD8, slip),
                (0xE0, e0),
            )
        ]
    P.wv(m, W + 0x70, rot(B, [X, 0.0, Z]))
    hi = clamp(S(abs(g(0xC4)) * f32(1 / 300)), 0.0, 1.0)
    lx = min(Fy, S(abs((dot(B[0], v) * load) * inv)))
    lz = min(Fx, S(abs(((ws - vl) * load) * inv)))
    lw = S(abs(((ws - vl) * m.f(ty + 0x34)) * inv))
    lw = min(lz, S((hi * 2 + 1) * lw * R0))
    X = clamp(X, -lx, lx)
    Z = clamp(Z, -lz, lz)
    z2 = clamp(Z, -lw, lw)
    put(0x98, S(z2 + (Z - z2) * hi))
    F = rot(B, [X, 0.0, Z])
    k = clamp(S(abs(m.f(c.st + 0x234)) / m.f(0x5948DC)), 0.0, 1.0)
    h = S(S(m.f(0x5948D8) * m.f(c.ph + 0x40)) * k)
    side = -1.0 if m.f(p) < 0 else 1.0
    q = S(k * S((R0 * 0.5) * side))
    A = [S(v3(m, c.b + 0x10)[i] * h + P0[i]) for i in range(3)]
    A = [S(m.f(c.b + 4 * i) * -q + A[i]) for i in range(3)]
    add_force(m, c.ph, A, F, -1.0)


def wheels_contact(m, c):  # 0x502760, wheels part (body points: collision.md section 5)
    inv = m.f(0x5948D0)
    w_ = v3(m, c.ph + 0x8C)
    pos = v3(m, c.b + 0x580)
    on = []
    for w in range(4):
        p, W = c.p[w], c.W[w]
        P.wv(m, W + 0x70, [0.0] * 4)
        q = v3(m, p + 0x50)
        g = v3(m, p + 0x94)
        d = [
            S((pos[0] + q[0]) - g[0]),
            S(S(pos[1] + q[1]) - g[1]),
            S(S(pos[2] + q[2]) - g[2]),
        ]
        on.append(dot(d, v3(m, p + 0x74)) <= m.f(c.ty[w] + 0x24))
        m.wb(p + 0xFC, on[-1])
    for w in range(4):
        p, W = c.p[w], c.W[w]
        ax_ = c.setup + 4 * (1 + w // 2)
        q = v3(m, p + 0x50)
        n = v3(m, p + 0x74)
        if not on[w]:
            [m.wf(W + o, 0.0) for o in (0xA8, 0xD8, 0xAC, 0x90, 0x94, 0x98, 0x9C)]
            [m.wf(W + o, 1.0) for o in (0xD4, 0xDC, 0xE4, 0xE8)]
            continue
        d = S(dot([S(m.f(p + 0x94 + 4 * i) - S(pos[i] + q[i])) for i in range(3)], n))
        d = S((1 - abs(rotT(mat(m, c.b), n)[0])) * d)
        if d > 0:
            arm = [S(q[i] - m.f(c.ph + 0x6C + 4 * i)) for i in range(3)]
            v = [
                S(x + y)
                for x, y in zip(v3(m, c.b + 0x5D0), cross(arm, w_), strict=False)
            ]
            rel = S(S(d * inv) - dot(v3(m, c.b + 0x10), v))
            for s in range(5):
                k = 4 * s
                m.wf(p + 4 + 16 * s, S(m.f(p + 4 + 16 * s) + d))
                v_ = max(rel, m.f(W + 0x12C + k))
                m.wf(W + 0x12C + k, v_)
                m.wf(W + 0x104 + k, 0.0)
                m.wf(W + 0x118 + k, S(m.f(ax_ + 0x90) * v_))
                m.wf(
                    W + 0xF0 + k,
                    S(-((m.f(W + 0x140 + k) + d) * m.f(ax_ + 0x84)) * m.f(ax_ + 0xA8)),
                )
        tyre(m, c, w)


def bump(m, c, w):  # 0x5077f0 -> metres along the normal (not stored)
    p = c.p[w]
    s = 0x8F9574 + m.b(p + 0x106) * 0x24
    A, k = m.f(s + 0x14), m.f(s + 0x20)
    ec = S(m.f(0x5948C8) + m.f(p + 0xEC))
    m.wf(p + 0xEC, ec)
    if k != 0:
        k = S((clamp(ec, 0.0, 0.5) * 2) * k)
    k = -A if k < -A else A if k > A else k
    h = sin(m.f(s + 0x18) * m.f(c.W[w] + 0xCC)) * A
    m.wf(p + 0xF0, S(h))
    return h - k


def grip_factors(m, c):  # 0x511d30, human cars, EVERY substep, with the tick's dt
    off = m.u(m.u(m.u(GF) + 0xC30) + 0x74) == 1
    ty = c.ty[2]
    W = c.W
    G = S((1 + m.f(W[2] + 0xB4)) * m.f(ty + (0x1C if off else 0x18)))
    cur = m.f(W[2] + 0xB0)
    st, th = m.f(c.m + 0x44), m.f(c.m + 0x30)
    a = f32(0.6)
    t = G - ((a * th + (1 - a)) * abs(st)) * (cur - 0.5 * G)
    rate = 0.75 if t < G else 1.25
    t = S(t)
    lat = S(dot(v3(m, 0x8F2580), v3(m, 0x8F2590)))
    if st == 0:
        t = S((1 + clamp(S(rate / 50), 0.0, 0.25)) * G)
        rate = 1.25
    elif st * lat > 0 and abs(st) > f32(0.05):
        t = G
        rate = f32(0.1)
    cur = S(m.f(0x594A7C) * S((t - cur) * rate) + cur)
    fr = S(((1 - th) * f32(0.08) + 1) * m.f(c.ty[0] + 0x18))
    [m.wf(W[k] + 0xB0, x) for k, x in enumerate((fr, fr, cur, cur))]


def speed_table(m, c, off, mx, v):
    return lerp10(
        [m.f(c.ctl + off + 4 * k) for k in range(10)], S(abs(v) * 10 / m.f(c.ctl + mx))
    )


def steer(m, c, inp, ptr):  # 0x50f320, keyboard, pad, AI
    dt = m.f(0x594A7C)
    cur = m.f(ptr)
    mx = S(
        speed_table(m, c, 0xC0, 0xE8, 0.0 if c.kind == AI else m.f(0x8F256C))
        * D2R
        * m.f(c.ctl + 0x18)
    )
    tg = S(mx * inp)
    rate = S(speed_table(m, c, 0xEC, 0x114, m.f(0x8F256C)) * m.f(c.ctl + 0x1C) * D2R)
    fl = m.b(c.m + 0xFD)
    if fl & 1:
        d = norm(rotT(mat(m, 0x8F2590), v3(m, 0x8F2580)))
        be = S(atan2(d[0], d[2]))
        w = abs(m.f(c.b + 0x534))
        q = abs(be) / m.f(0x594A74)
        lo, hi = m.f(0x594A94), m.f(0x594A98)
        cs = S((abs(inp) * ((hi - lo) * ((q * q + S(w / 2)) * 0.5) + lo)) * be)
        a = S((1 - clamp(w, 0.0, 1.0)) * tg)
        tg = max(a, cs) if inp > 0 else min(a, cs)
        slow = cur * cs <= 0 or abs(cs) >= abs(cur)
    elif fl & 2:
        slow = True
    else:
        slow = tg * cur < 0 or abs(tg) < abs(cur)
    if slow:
        rate = S(rate * m.f(c.ctl + 0x118))
    if c.kind == AI:
        rate = S(rate * 10)
    k = S(rate * dt)
    m.wf(ptr, clamp(S(clamp(S(tg - cur), -k, k) + cur), S(mx * -2), S(mx * 2)))


def ackermann(m, c, ptr):  # 0x50f870
    [m.wf(W + 0xD0, 0.0) for W in c.W]
    a = m.f(ptr)
    if a == 0:
        return
    H = f32(math.pi / 2)
    a = clamp(a, -H, H)
    m.wf(ptr, a)
    d = S((m.f(c.p[0] + 8) - m.f(c.p[2] + 8)) * 0.5) * 2
    w = S(0.5 * (m.f(c.p[1]) - m.f(c.p[0])))
    r = d / tan(a)
    toe = S(m.f(c.setup + 0x10C) * D2R)
    for i, x in ((0, S(atan2(d, r + w) - toe)), (1, S(atan2(d, r - w) + toe))):
        if r < 0:
            x = S(x - PI)
        m.wf(c.W[i] + 0xD0, x)
        P.wv(m, c.W[i] + 0x60, [S(sin(x)), 0.0, S(cos(x)), 0.0])


def camber(m, c):  # 0x50e940
    t_ = m.f(0x594A7C) / m.f(0x5948C8)
    T = S(t_)
    F = v3(m, 0x8F25B0)
    BM = mat(m, 0x8F2590)
    for w in range(4):
        p, W, ty = c.p[w], c.W[w], c.ty[w]
        an = v3(m, W + 0x40)
        inn, out, up, low = (
            m.f(c.setup + 4 * (1 + w // 2) + o) for o in (0xE4, 0xF0, 0xCC, 0xD8)
        )
        side = -1.0 if an[0] < 0 else 1.0
        h = S(0.5 * (up + low))
        R0 = m.f(ty + 0x28)
        o3 = f32(-0.3)
        y, z = m.f(p + 4), m.f(p + 8)
        Ui = [an[0], S((o3 + inn * 0.5) + an[1]), an[2]]
        Li = [an[0], S((o3 - S(inn * 0.5)) + an[1]), an[2]]
        X = S(side * h + an[0])
        a = norm([S(X - an[0]), S(S((out * 0.5 + R0) + y) - Ui[1]), S(z - an[2])])
        b = norm([S(X - an[0]), S(((R0 - out * 0.5) + y) - Li[1]), S(z - an[2])])
        a = [S(x * up) for x in a]
        b = [S(x * low) for x in b]
        hub = norm([S(S(S(a[i] + Ui[i]) - Li[i]) - b[i]) for i in range(3)])
        n = v3(m, p + 0x74)
        k = S(dot(n, F))
        n = norm([S(F[i] * -k + n[i]) for i in range(3)])
        H = rot(BM, hub)
        m.wf(
            W + 0xB8,
            S(acos(clamp(hub[1], -1.0, 1.0)) * -(-1.0 if dot(H, BM[0]) < 0 else 1.0)),
        )
        cc = clamp(S(dot(H, n)), -1.0, 1.0)
        ang = S(acos(cc))
        s = -1.0 if dot(H, cross(n, F)) < 0 else 1.0
        m.wf(W + 0xC0, S(s * cc))
        bc = S(s * ang)
        m.wf(W + 0xBC, bc)
        k = S(lerp10(table(m, ty, 0x50, 10), S(abs(bc * R2D) * f32(0.1))) * s)
        k = S((m.f(W + 0xA8) * f32(0.02)) * k)
        if m.b(p + 0xFC):
            add_force(m, c.ph, v3(m, p + 0x50), v3(m, W), S(t_ * S(k * T)))


def antiroll(m, c):  # 0x50f100
    T = S(m.f(0x594A7C) / m.f(0x5948C8))
    U = v3(m, c.b + 0x10)
    for i, j, k in ((0, 1, 0x70), (2, 3, 0x74), (0, 2, 0x7C), (1, 3, 0x7C)):
        q = (m.f(c.setup + k) * f32(0.001)) * (
            (m.f(c.W[i] + 0xF0) - m.f(c.W[j] + 0xF0)) * 0.5
        )
        add_force(m, c.ph, v3(m, c.W[i] + 0x50), U, S(q * T))
        add_force(m, c.ph, v3(m, c.W[j] + 0x50), U, S(S(-q) * T))


def aero(m, c):  # 0x511290, second half
    T = S(m.f(0x594A7C) / m.f(0x5948C8))
    r = [S(m.f(c.st + 4 * i) - m.f(0x8F2580 + 4 * i)) for i in range(3)]
    length = S(sqrt(dot(r, r)))
    r = [S(x * (1 / length)) for x in r] if length > 0 else r
    M = mat(m, c.b)
    q = S((length * length) * (m.f(0x5948E4) * 0.5))
    u = rotT(M, r)
    a = m.u(c.body + 0x24)
    cd, df = m.f(c.body + 0x3C), m.f(c.body + 0x40)
    while a:
        n = v3(m, a + 8)
        d = S(dot(n, u))
        A = m.f(a + 4)
        if d < 0:
            F = [
                S((((k * q) * d) * A) * x)
                for k, x in zip((cd, df, cd), n, strict=False)
            ]
            mid = [
                S(
                    (m.f(a + 0x58 + 4 * i) - m.f(a + 0x38 + 4 * i)) * 0.5
                    + m.f(a + 0x38 + 4 * i)
                )
                for i in range(3)
            ]
            add_force(m, c.ph, rot(M, mid), rot(M, F), T)
        a = m.u(a + 0x78)


def contact_x(m, c):  # 0x5101d0
    for w in range(4):
        x = m.f(c.W[w] + 0x40)
        m.wf(
            c.p[w],
            S((((-1.0 if x < 0 else 1.0) * 0.5) * m.f(c.ty[w] + 0x30)) * f32(0.8) + x),
        )


def skid(m, c):  # 0x510b50 -> state+0x210[4]
    for w in range(4):
        W = c.W[w]
        r = 0
        if abs(m.f(W + 0xC4)) > 300 or abs(m.f(c.st + 0x234)) > 5:
            load = clamp(S(m.f(W + 0xD8) * f32(0.01)), 0.0, 1.0)
            a = clamp(S(m.f(W + 0xD4) * R2D * f32(1 / 90)), 0.0, 1.0)
            r = 2 if load > 0.25 else 0
            r = 1 if a > 0.5 else r
            r = 3 if a > f32(0.55) else r
        m.wu(c.st + 0x210 + 4 * w, r)


def slide_flags(m, c):  # 0x50cef0, first part -> MODEL+0xfd bits 0, 1
    fl = m.b(c.m + 0xFD) & 0xFC
    st = m.f(c.m + 0x44)
    if m.f(0x8F256C) > 8.938888888888888:
        along = S(dot(norm(v3(m, 0x8F2580)), v3(m, 0x8F2590)))
        if abs(along) > 0.1745329251994444:
            fl |= 2 | (
                along * (-1.0 if st < 0 else 1.0) > 0.1745329251994444
                and st * along > 0
            )
    m.wb(c.m + 0xFD, fl)


def publish(m, c):  # 0x512ad0 (what the other systems read)
    V_, U = v3(m, c.b + 0x5D0), v3(m, c.b + 0x10)
    k = S(dot(V_, U))
    h = [S(U[i] * -k + V_[i]) for i in range(3)]
    v = S(sqrt(dot(h, h)) / 1.0)
    m.wf(c.st + 0x234, v)
    m.wf(c.ent + 0xD4, v)
    m.wf(c.st + 0x23C, 100.0)
    for w in range(4):
        [
            m.wu(c.st + o + 4 * w, m.u(a))
            for o, a in (
                (0x240, c.p[w] + 4),
                (0x250, c.W[w] + 0xD0),
                (0x260, c.W[w] + 0xB8),
                (0x270, c.W[w] + 0xC4),
            )
        ]
    m.wu(c.st + 0x22C, m.u(c.m + 0x8C))
    m.wu(c.ent + 0xDC, m.u(c.m + 0x8C))
    m.wu(c.ent + 0xE8, m.u(c.m + 0xCC))
    m.wu(c.st + 0x20C, m.b(c.m + 0x11) - 256 * (m.b(c.m + 0x11) > 127))


GF = 0x5917B4
ACC = (0x490, 0x440)


# ---------------------------------------------------------------- comparison with the machine code: every value the port stores must have the original's bits
def scramble(c, U, pick):
    """random but physical state: velocity, spin, attitude, wheel rpm, steer, load, stored slip memory, contact"""
    e = c.e
    M = [list(r) for r in mat(e_mem(e), c.b)]
    M = P.ortho([[x + U(-0.15, 0.15) for x in r] for r in M])
    for i in range(3):
        e.wf32(c.b + 16 * i, *M[i])
        e.wf32(0x8F2590 + 16 * i, *M[i])
    sp = pick([U(-3, 3), U(-2, 60), U(10, 80)])
    v = [
        M[2][i] * sp + M[0][i] * U(-0.3, 0.3) * abs(sp) + M[1][i] * U(-1, 1)
        for i in range(3)
    ]
    for a in (c.b + 0x5D0, 0x8F2580):
        e.wf32(a, *v)
    for a in (c.ph + 0x8C, c.b + 0x530):
        e.wf32(a, U(-0.5, 0.5), U(-1.5, 1.5), U(-0.5, 0.5))
    for a in (0x8F256C, c.st + 0x234, c.ent + 0xD4):
        e.wf32(a, abs(sp))
    e.wf32(c.m + 0x30, U(0, 1))
    e.wf32(c.m + 0x44, pick([0, U(-1, 1), U(-1, 1)]))
    e.wf32(c.m + 0x74, pick([0, 0, 0, 2.0]))
    e.wf32(c.m + 0xCC, U(-0.5, 0.5))
    e.w(c.m + 0xFD, bytes([pick([0, 0, 1, 2, 3])]))
    e.wf32(c.st, *pick([(0, 0, 0), (U(-5, 5), 0, U(-5, 5))]))
    mem = e_mem(e)
    for i in range(4):
        W, p = c.W[i], c.p[i]
        rpm = sp * U(0.6, 1.4) / c.g(c.ty[i] + 0x28) / 6.2831853 * 60
        q = rot(M, v3(mem, p))
        e.wf32(p + 0x50, *q)
        n = norm([U(-0.1, 0.1), 1.0, U(-0.1, 0.1)])
        e.wf32(p + 0x74, *n)
        pos = c.v(c.b + 0x580)
        gap = pick([U(-0.08, 0.02), U(-0.08, 0.02), U(0, 0.15)])
        e.wf32(p + 0x94, *[pos[k] + q[k] - n[k] * gap for k in range(3)])
        e.wf32(W + 0xC4, rpm)
        e.wf32(W + 0xC8, rpm / 60 * 6.2831853 * 0.0166)
        e.wf32(W + 0xCC, U(0, 900))
        e.wf32(W + 0x80, U(-8000, 8000), 0, 0, 0)
        e.wf32(W + 0xD0, U(-0.4, 0.4) if i < 2 else 0)
        e.wf32(W + 0xB0, pick([U(30, 60), c.g(c.ty[i] + 0x18)]))
        e.wf32(W + 0xC0, U(0.98, 1) * pick([1, -1]))
        e.wf32(W + 0xD8, U(0, 100))
        e.wf32(W + 0xD4, U(0, 1.57))
        e.wf32(p + 0xEC, U(0, 0.7))
        e.w(p + 0x106, bytes([pick(range(1, 45))]))
        e.w(p + 0xFC, bytes([pick([0, 1, 1, 1])]))
        for j in range(5):
            [
                e.wf32(W + o + 4 * j, U(-z, z))
                for o, z in (
                    (0xF0, 9000),
                    (0x104, 200),
                    (0x118, 4000),
                    (0x12C, 2),
                    (0x140, 0.1),
                )
            ]
            e.wf32(p + 4 + 16 * j, U(-0.1, 0.1))


def e_mem(e):
    return Mem(e)


def run(n=60, only=()):
    e = V.E()
    rnd = random.Random(5)
    stat = {}

    def C(fn, **k):
        return lambda c: e.call(fn, **{"eax": c.m, **k})

    for it in range(n):
        for ci in range(6):
            inp = rnd.choice([0, rnd.uniform(-1, 1)])
            w = rnd.randrange(4)
            L = rnd.uniform(1, 1600)
            s_, a_ = rnd.uniform(0, 100), rnd.uniform(0, 1.57)
            T = dict(
                tables=(
                    lambda m, c, a_=a_, s_=s_, w=w: [
                        S(look(m, c.ty[w], LONG, S(s_), S(a_))),
                        S(look(m, c.ty[w], LAT, S(s_), S(a_))),
                    ],
                    lambda c, a_=a_, s_=s_, w=w: [
                        S(
                            e.call(
                                f_, eax=w, stack=[e.f(S(s_)), e.f(S(a_)), c.ty[w]]
                            ).st0
                        )
                        for f_ in (0x5010C0, 0x501250)
                    ],
                ),
                grip=(
                    lambda m, c, L=L, w=w: [grip(m, c, w, S(L))],
                    lambda c, L=L, w=w: [
                        e.call(0x500ED0, eax=c.ph, edx=c.p[w], stack=[e.f(S(L))]).st0
                    ],
                ),
                tyre=(
                    lambda m, c, w=w: tyre(m, c, w),
                    lambda c, w=w: e.call(0x4FF9D0, eax=c.ph, edx=c.p[w]),
                ),
                contact=(
                    wheels_contact,
                    lambda c: (
                        [e.w(p + 0x105, b"\0") for p in c.p[4:]],
                        e.call(0x502760, eax=c.ph, stack=[e.ru32(0x5948C8)]),
                    ),
                ),
                bump=(
                    lambda m, c, w=w: [S(bump(m, c, w))],
                    lambda c, w=w: [S(e.call(0x5077F0, eax=c.p[w]).st0)],
                ),
                steer=(
                    lambda m, c, inp=inp: steer(m, c, S(inp), c.m + 0xCC),
                    lambda c, inp=inp: e.call(
                        0x50F320, eax=c.m, stack=[e.f(S(inp)), c.m + 0xCC]
                    ),
                ),
                ackermann=(
                    lambda m, c: ackermann(m, c, c.m + 0xCC),
                    lambda c: e.call(0x50F870, eax=c.m, stack=[0, c.m + 0xCC]),
                ),
                camber=(
                    camber,
                    lambda c: e.call(
                        0x50E940, eax=c.m, stack=[e.ru32(c.m + 0x44), c.m + 0x44]
                    ),
                ),
                antiroll=(antiroll, C(0x50F100)),
                aero=(
                    aero,
                    lambda c: e.call(0x511290, eax=0, edx=c.m, ebx=0x8F2580, ecx=1),
                ),
                contact_x=(contact_x, C(0x5101D0)),
                skid=(skid, C(0x510B50)),
                publish=(publish, C(0x512AD0)),
                grip_factors=(grip_factors, C(0x511D30)),
                slide_flags=(slide_flags, C(0x50CEF0)),
            )
            for t, (port, orig) in T.items():
                if only and t not in only or t == "grip_factors" and ci:
                    continue
                e.save()
                c = Car(e, ci)
                scramble(c, rnd.uniform, rnd.choice)
                dt = S(0.0166)
                sub = dt if it & 1 else S(0.0083)
                [
                    e.wf32(a, x)
                    for a, x in (
                        (0x594A7C, dt),
                        (0x8E3550, dt),
                        (0x5948C8, sub),
                        (0x5948D0, S(1 / sub)),
                    )
                ]
                if t in ("slide_flags",):
                    e.wf32(c.m + 0x74, 0.0)
                m = Mem(e)
                a = port(m, c) or []
                reg = K.regions(e, c.ph) + [("model", c.m, 0x160)]
                old = {x[1]: e.r(x[1], x[2]) for x in reg}
                b = orig(c) or []
                q = stat.setdefault(t, [0, 0, 0.0, "", set()])
                b = b if isinstance(b, list) and a else []
                pairs = [
                    (f"ret{i}", x, y)
                    for i, (x, y) in enumerate(zip(a, b, strict=False))
                ] + [
                    (k_name(reg, k), P._F.unpack(P._I.pack(x))[0], e.rf32(k))
                    for k, x in m.o.items()
                ]
                for k, x, y in pairs:
                    q[0] += 1
                    if P._F.pack(x) != P._F.pack(y) and not x == y == 0:
                        q[1] += 1
                        r = abs(x - y) / max(abs(y), 1e-6)
                        if r >= q[2]:
                            q[2] = r
                            q[3] = f"{k}: port {x:.9g} original {y:.9g}"
                for nm, a0, z in reg:
                    new = e.r(a0, z)
                    q[4] |= {
                        f"{nm}+{i:x}"
                        for i in range(0, z, 4)
                        if new[i : i + 4] != old[a0][i : i + 4] and a0 + i not in m.o
                    }
                e.restore()
    for t, (k, bad, r, s, un) in stat.items():
        print(
            f"{t:13s} {k:6d} values {bad:4d} differ  worst {r:.1e} {s}   not in the port: {sorted(un)[:14]}"
        )


def k_name(reg, a):
    return next((f"{n}+{a - b:x}" for n, b, z in reg if b <= a < b + z), hex(a))


def zero_acc(c):
    for o in ACC:
        c.e.wf32(c.b + o, 0.0, 0.0, 0.0, 0.0)


def level(e, ci, sp=0, side=0, yaw=0):
    """car ci upright at the origin on flat ground, S = T = 0.0166 (the shipped tick), no roll or pitch"""
    c = Car(e, ci)
    dt = S(0.0166)
    for a, v in (
        (0x5948C8, dt),
        (0x5948D0, S(1 / dt)),
        (0x8E3550, dt),
        (0x594A7C, dt),
        (0x8F256C, sp),
        (c.st + 0x234, sp),
        (c.ent + 0xD4, sp),
    ):
        e.wf32(a, v)
    for a in (c.b, 0x8F2590):
        e.wf32(a, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)
    for a in (c.b + 0x5D0, 0x8F2580):
        e.wf32(a, side, 0, sp, 0)
    for a in (c.ph + 0x8C, c.b + 0x530):
        e.wf32(a, 0, yaw, 0, 0)
    e.wf32(c.ph + 0x6C, *c.v(c.ph + 0x3C))
    e.wf32(c.ph + 0x1C, 0.0)
    e.wf32(c.m + 0x74, 0.0)
    e.w(c.m + 0xFD, b"\0")
    for i in range(4):
        p, W = c.p[i], c.W[i]
        e.wf32(p + 4, 0.0)
        e.wf32(p + 0x50, *c.v(p))
        e.wf32(p + 0x74, 0, 1, 0, 0)
        e.w(p + 0x106, bytes([18]))
        e.w(p + 0xFC, b"\1")
        e.wf32(W + 0xB0, c.g(c.ty[i] + 0x18))
        e.wf32(W + 0xC0, 1.0)
        e.wf32(W + 0xD0, 0.0)
        e.wf32(W + 0x80, 0, 0, 0, 0)
        e.wf32(W + 0x50, *c.v(W + 0x40))
    return c


def vectors():
    e = V.E()

    def F(x):
        return "%.9g" % float(x)

    def T(*r):
        print("| " + " | ".join(map(str, r)) + " |")

    print(
        "\ngrip 0x500ed0: car, wheel, surface, worldCamberCos, load kg -> patch W.ac F"
    )
    for ci, w, sf, cc, L in (
        (1, 0, 18, 1, 400),
        (1, 0, 18, 1, 651.3),
        (1, 0, 18, 1, 1200),
        (1, 0, 18, 0.99, 651.3),
        (1, 2, 18, 1, 651.3),
        (1, 0, 17, 1, 651.3),
        (1, 0, 27, 1, 651.3),
        (0, 0, 18, 1, 651.3),
        (4, 2, 37, 1, 500),
    ):
        e.save()
        c = level(e, ci)
        W = c.W[w]
        e.w(c.p[w] + 0x106, bytes([sf]))
        e.wf32(W + 0xC0, cc)
        r = e.call(0x500ED0, eax=c.ph, edx=c.p[w], ebx=0, ecx=0, stack=[e.f(L)]).st0
        T(
            ci,
            w,
            sf,
            cc,
            L,
            F(e.call(0x5222E0, eax=c.ty[w], stack=[e.f(cc)]).st0),
            F(c.g(W + 0xAC)),
            F(r),
        )
        e.restore()
    print(
        "\ntyre 0x4ff9d0: car wheel | speed side yaw | rpm W.f0 W.80in steer | slip% angle Fy(a8) cx cy | W.80 W.98 | force x y z | torque x y z"
    )
    for ci, w, sp, sd, yw, rpm, f0, m80, st in (
        (1, 0, 30, 0, 0, 870, 7500, 0, 0),
        (1, 0, 30, 1.5, 0, 870, 7500, -3000, 0),
        (1, 1, 30, 1.5, 0.4, 870, 7500, -3000, 0.08),
        (1, 2, 30, -2, 0.2, 1000, 7500, 3000, 0),
        (1, 3, 30, 0, 0, 0, 7500, 0, 0),
        (1, 0, 1, 0.2, 0, 20, 7500, 0, 0),
        (1, 0, 0, 0, 0, 0, 7500, 0, 0),
        (1, 0, 0, 0, 0, 300, 7500, 0, 0),
        (0, 2, 45, 3, -0.3, 1650, 9000, 2000, 0),
        (4, 3, 20, -4, 0.8, 400, 3500, 1000, 0),
        (1, 0, 30, 0, 0, 870, -500, 100, 0),
    ):
        e.save()
        c = level(e, ci, sp, sd, yw)
        W = c.W[w]
        e.wf32(W + 0xC4, rpm)
        e.wf32(W + 0xC8, rpm / 60 * 6.2831853 * 0.0166)
        e.wf32(W + 0xF0, f0)
        e.wf32(W + 0x80, m80)
        e.wf32(W + 0xD0, st)
        zero_acc(c)
        e.call(0x4FF9D0, eax=c.ph, edx=c.p[w], ebx=0, ecx=0)

        def g(o, W=W, c=c):
            return F(c.g(W + o))

        T(
            ci,
            w,
            sp,
            sd,
            yw,
            rpm,
            f0,
            m80,
            st,
            g(0xD8),
            g(0xD4),
            g(0xA8),
            g(0xE8),
            g(0xE4),
            g(0x80),
            g(0x98),
            " ".join(map(F, c.v(c.b + 0x490))),
            " ".join(map(F, c.v(c.b + 0x440))),
        )
        e.restore()
    print(
        "\nsteer 0x50f320, dt 0.0166: car(ctl) | speed input angle_in flags slide(x,z) yawrate -> angle"
    )
    for ci, sp, inp, cur, fl, vx, wy in (
        (0, 0, 1, 0, 0, 0, 0),
        (0, 20, 1, 0, 0, 0, 0),
        (0, 45, 1, 0.05, 0, 0, 0),
        (0, 45, 0, 0.05, 0, 0, 0),
        (0, 45, -1, 0.05, 0, 0, 0),
        (0, 45, 1, 0.05, 2, 0, 0),
        (0, 30, 1, 0, 3, 8, -0.7),
        (0, 30, -0.5, 0.02, 3, 8, -0.7),
        (1, 30, 0.3, 0, 0, 0, 0),
        (1, 30, 0.05, 0.02, 0, 0, 0),
    ):
        e.save()
        c = level(e, ci, sp)
        e.w(c.m + 0xFD, bytes([fl]))
        e.wf32(0x8F2580, vx, 0, sp, 0)
        e.wf32(c.b + 0x534, wy)
        e.wf32(c.m + 0xCC, cur)
        e.call(0x50F320, eax=c.m, edx=0, ebx=0, ecx=0, stack=[e.f(inp), c.m + 0xCC])
        T(ci, sp, inp, cur, fl, (vx, sp), wy, F(c.g(c.m + 0xCC)))
        e.restore()
    print("\nackermann 0x50f870: car angle -> left right")
    for ci, a in ((0, 0.1), (0, -0.1), (1, 0.5), (1, -0.5), (3, 0.3)):
        e.save()
        c = level(e, ci)
        q = e.alloc(16)
        e.wf32(q, a)
        e.call(0x50F870, eax=c.m, edx=0, ebx=0, ecx=0, stack=[0, q])
        T(ci, a, F(c.g(c.W[0] + 0xD0)), F(c.g(c.W[1] + 0xD0)))
        e.restore()
    print("\naero 0x511290: car speed side -> force, torque")
    for ci, sp, sd in (
        (0, 20, 0),
        (0, 60, 0),
        (1, 30, 0),
        (1, 60, 0),
        (1, 30, 5),
        (1, -20, 0),
        (2, 40, 0),
        (3, 40, 0),
        (4, 40, 0),
        (5, 40, 0),
    ):
        e.save()
        c = level(e, ci, sp, sd)
        zero_acc(c)
        e.call(0x511290, eax=0, edx=c.m, ebx=0x8F2580, ecx=1)
        T(
            ci,
            sp,
            sd,
            " ".join(map(F, c.v(c.b + 0x490))),
            " ".join(map(F, c.v(c.b + 0x440))),
        )
        e.restore()
    print(
        "\ngrip factors 0x511d30, player car 0, dt 0.0166: throttle steer side rear_in -> front rear"
    )
    for th, st, sd, cur in (
        (1, 0, 0, 53),
        (0, 0, 0, 53),
        (1, 1, 0, 53.375),
        (0, 1, 0, 53.375),
        (0.5, -0.6, 0, 40),
        (1, 0.5, 2, 45),
        (1, 0.5, -2, 45),
        (1, 0.03, 2, 45),
    ):
        e.save()
        c = level(e, 0, 30, sd)
        e.wf32(c.m + 0x30, th)
        e.wf32(c.m + 0x44, st)
        [e.wf32(c.W[k] + 0xB0, cur) for k in (2, 3)]
        e.call(0x511D30, eax=c.m, edx=0, ebx=0, ecx=0)
        T(th, st, sd, cur, F(c.g(c.W[0] + 0xB0)), F(c.g(c.W[2] + 0xB0)))
        e.restore()
    print(
        "\ncamber 0x50e940, W.a8 = 15000: car wheel y -> W.b8 W.bc W.c0, then total force x of the four wheels"
    )
    for ci in (1, 3):
        for y in (-0.05, 0, 0.05):
            e.save()
            c = level(e, ci)
            [
                (e.wf32(p + 4, y), e.wf32(W + 0xA8, 15000.0), e.wf32(W, 1, 0, 0, 0))
                for p, W in zip(c.p, c.W, strict=False)
            ]
            zero_acc(c)
            e.call(0x50E940, eax=c.m, edx=0, ebx=0, ecx=0, stack=[0, c.m + 0x44])
            [
                T(ci, w, y, *(F(c.g(c.W[w] + o)) for o in (0xB8, 0xBC, 0xC0)))
                for w in (0, 1, 2)
            ]
            e.restore()
    print("\nanti-roll 0x50f100, spring forces (9000, 6000, 8000, 7000): car -> torque")
    for ci in (1, 3):
        e.save()
        c = level(e, ci)
        [
            e.wf32(W + 0xF0, v)
            for W, v in zip(c.W, (9000, 6000, 8000, 7000), strict=False)
        ]
        zero_acc(c)
        e.call(0x50F100, eax=c.m, edx=0, ebx=0, ecx=0)
        T(ci, " ".join(map(F, c.v(c.b + 0x490))), " ".join(map(F, c.v(c.b + 0x440))))
        e.restore()


if __name__ == "__main__":
    vectors() if "--vectors" in sys.argv else run(
        int(os.environ.get("N", 40)), sys.argv[1:]
    )
