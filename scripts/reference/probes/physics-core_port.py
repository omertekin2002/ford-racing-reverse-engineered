#!/usr/bin/env python3
"""Reference port of the rigid-body core of physics.c (integrator, damping, inertia, mass properties, substep prologue).
Works on a flat memory object `m` with m.f(addr) -> float, m.u(addr) -> u32, m.b(addr) -> u8, m.wf(addr, float), so every offset is
the original's. Arithmetic: x87 control word 0x1e7f = 53-bit significand, round toward ZERO, every f32 store truncated.
EXACT=True reproduces the per-operation chop; EXACT=False uses ordinary f64 (nearest) operations and only truncates at stores."""

import math
import struct

EXACT = True
_F = struct.Struct("<f")
_I = struct.Struct("<I")


def S(x):  # FSTP m32: truncate toward zero
    y = _F.unpack(_F.pack(x))[0]
    if abs(y) > abs(x):
        y = _F.unpack(_I.pack(_I.unpack(_F.pack(y))[0] - 1))[0]
    return y


def _z(
    r, e
):  # r = rounded result, e = exact - r: step one f64 ulp toward zero when r overshoots
    return (
        math.nextafter(r, 0.0)
        if EXACT and e != 0 and (e < 0) == (r > 0) and r != 0
        else r
    )


def A(a, b):
    s = a + b
    t = s - a
    return _z(s, (a - (s - t)) + (b - t))  # FADD (TwoSum)


def B(a, b):
    return A(a, -b)  # FSUB


def M(a, b):
    r = a * b
    return _z(r, math.fma(a, b, -r))  # FMUL (f32 x f32 is exact)


def D(a, b):
    r = a / b
    e = -math.fma(r, b, -a)
    return _z(r, e if b > 0 else -e)  # FDIV


def Q(a):
    r = math.sqrt(a)
    return _z(r, -math.fma(r, r, -a))  # FSQRT


def f32(x):
    return _F.unpack(_F.pack(x))[0]


C6, C05, C033, C1K = f32(1 / 6), 0.5, f32(0.333), f32(1.001)


# ---- vector / matrix library. Matrices: 4x4 floats, row 0 right, row 1 up, row 2 forward; column 3 and row 3 are not touched by rotations
def rv(m, a, n=3):
    return [m.f(a + 4 * i) for i in range(n)]


def wv(m, a, v):
    [m.wf(a + 4 * i, x) for i, x in enumerate(v)]


def rm(m, a):
    return [rv(m, a + 16 * i, 4) for i in range(4)]


def rot(R, v):  # 42c510: body -> world, v * R
    o = [S(M(v[0], R[0][k])) for k in range(3)]
    o = [S(A(M(v[1], R[1][k]), o[k])) for k in range(3)]
    return [S(A(M(v[2], R[2][k]), o[k])) for k in range(3)]


def rotT(R, v):  # 42c6d0: world -> body, R * v
    o = [S(M(v[0], R[k][0])) for k in range(3)]
    o = [S(A(M(v[1], R[k][1]), o[k])) for k in range(3)]
    return [S(A(M(v[2], R[k][2]), o[k])) for k in range(3)]


def dot(a, b):
    return A(
        A(M(a[1], b[1]), M(a[0], b[0])), M(a[2], b[2])
    )  # 42b8f0: result stays on the FPU stack (not f32!)


def cross(a, b):
    return [
        S(B(M(a[1], b[2]), M(b[1], a[2]))),
        S(B(M(a[2], b[0]), M(b[2], a[0]))),
        S(B(M(a[0], b[1]), M(b[0], a[1]))),
    ]  # 42b950


def norm(a):  # 42b6d0
    length = S(Q(dot(a, a)))
    if not length > 0:
        return [0.0, 0.0, 0.0]
    k = D(1.0, length)
    return [S(M(x, k)) for x in a]


def mul3(X, Y):
    return [rot(Y, X[i]) for i in range(3)]  # 42a6f0: X * Y


def mul3T(X, Y):
    return mul3(X, [[Y[j][i] for j in range(3)] for i in range(3)])  # 42a720: X * Y^T


def ortho(R):  # 42a770: forward kept, up = f x r, right = u x f
    z = norm(R[2])
    y = norm(cross(z, R[0]))
    x = norm(cross(y, z))
    return [x, y, z]


def inv3(a):  # 42c920
    def c(p, q, r, s):
        return S(B(M(p, q), M(r, s)))

    c00 = c(a[1][1], a[2][2], a[1][2], a[2][1])
    c01 = c(a[0][1], a[2][2], a[0][2], a[2][1])
    c02 = c(a[0][1], a[1][2], a[0][2], a[1][1])
    c10 = c(a[1][0], a[2][2], a[1][2], a[2][0])
    c11 = c(a[0][0], a[2][2], a[0][2], a[2][0])
    c12 = c(a[0][0], a[1][2], a[0][2], a[1][0])
    c20 = c(a[1][0], a[2][1], a[1][1], a[2][0])
    c21 = c(a[0][0], a[2][1], a[0][1], a[2][0])
    c22 = c(a[0][0], a[1][1], a[0][1], a[1][0])
    k = D(1.0, A(B(M(a[0][0], c00), M(a[1][0], c01)), M(a[2][0], c02)))
    return [
        [S(M(c00, k)), S(M(-c01, k)), S(M(c02, k))],
        [S(M(-c10, k)), S(M(c11, k)), S(M(-c12, k))],
        [S(M(c20, k)), S(M(-c21, k)), S(M(c22, k))],
    ]


# ---- layout. car body: 5 stages; other bodies: 1
class L:
    def __init__(s, car):
        s.n = 5 if car else 1
        n = s.n
        s.att, s.datt, s.I, s.Ii, s.Iw = 0, 64 * n, 128 * n, 128 * n + 64, 128 * n + 128
        v = 192 * n + 128
        s.tq, s.fc, s.L, s.w, s.x, s.v, s.a = (v + 16 * n * k for k in range(7))
        s.size = v + 112 * n


CAR, PROP = L(True), L(False)


def lay(m, b):
    return CAR if m.b(b + 1) == 5 else PROP


CARS = 0x8ECF88


def slot(m, b):
    i = m.b(b)
    return CARS + 0x31C * (i if i < 128 else 0)


def g(m, a):
    return m.f(a)


# ---- 4fe350
def add_force(m, b, point, d, k):
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    r = [S(B(point[i], m.f(b + 0x6C + 4 * i))) for i in range(3)]
    for i in range(3):
        m.wf(
            p + layout.fc + 4 * i,
            S(A(S(M(d[0], k)) if i == 0 else M(d[i], k), m.f(p + layout.fc + 4 * i))),
        )
    t = cross(d, r)
    for i in range(3):
        m.wf(p + layout.tq + 4 * i, S(A(M(t[i], k), m.f(p + layout.tq + 4 * i))))


# ---- 4ff910
def world_inertia(m, b, s):
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    R = rm(m, p + layout.att + 64 * s)
    W = mul3T(
        R, mul3(rm(m, p + layout.Ii), R)
    )  # algebraically R*(Ii*R)^T = Ii: body axes
    for i in range(3):
        wv(m, p + layout.Iw + 64 * s + 16 * i, W[i])
    wv(
        m,
        p + layout.w + 16 * s,
        rot(rm(m, p + layout.Iw), rv(m, p + layout.L + 16 * s)),
    )  # always the tensor of stage 0 (4th argument is 0 at every call)


# ---- 4fe210
def gravity_springs(m, b):
    add_force(
        m, b, rv(m, b + 0x6C), [0.0, -1.0, 0.0], S(M(g(m, 0x5948E0), m.f(b + 0x10)))
    )
    if m.b(b + 1) != 5:
        return
    p = m.u(b + 0x2C)
    R = rm(m, p)
    up = rv(m, m.u(b + 0x38) + 0x10)
    for i in range(4):
        c = m.u(b + 0x9C) + 0x10C * i
        w = m.u(c + 0x100)
        k = S(A(m.f(w + 0x118), m.f(w + 0xF0)))
        if m.b(c + 0xFC) == 0 and not 0 > k:
            continue
        q = rot(R, [m.f(w + 0x40), m.f(c + 4), m.f(c + 8)])
        add_force(m, b, q, up, S(M(dot(up, rv(m, c + 0x74)), k)))


# ---- 4fe520
def damping(m, b, s):
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    mass = m.f(b + 0x10)
    k = -M(m.f(b + 0xB8), mass)
    for i in range(3):
        m.wf(
            p + layout.fc + 16 * s + 4 * i,
            S(
                A(
                    M(k, m.f(p + layout.v + 16 * s + 4 * i)),
                    m.f(p + layout.fc + 16 * s + 4 * i),
                )
            ),
        )
    for i in range(3):
        t = S(M(M(m.f(b + 0x5C + 4 * i), mass), m.f(b + 0x8C + 4 * i)))
        a = p + layout.tq + 16 * s + 4 * i
        m.wf(a, S(B(m.f(a), t)))


# ---- 500990: spring and damper of stage s
def spring_stage(m, b, s, h):
    c0 = slot(m, b)
    st = m.u(c0 + 0x294)
    rh = S(D(1.0, h))
    for i in range(4):
        ty = m.u(c0 + 0x2B0 + 4 * i)
        ax = st + 4 * (2 if i >= 2 else 1)
        c = m.u(b + 0x9C) + 0x10C * i
        w = m.u(c + 0x100)
        old = m.f(w + 0x140 + 4 * s)
        x = S(B(S(B(m.f(w + 0x44), m.f(c + 16 * s + 4))), m.f(ax + 0x9C)))
        m.wf(w + 0x140 + 4 * s, x)
        dx = S(B(old, x))
        m.wf(w + 0xEC, dx)
        F = S(M(-M(m.f(ax + 0x84), x), m.f(ax + 0xA8)))
        if m.b(c + 0xFC) == 0:
            F = S(A(M(M(m.f(ty + 0x34), g(m, 0x5948E0)), m.f(m.u(b + 0x38) + 0x14)), F))
        m.wf(w + 0xF0 + 4 * s, F)
        m.wf(w + 0x118 + 4 * s, S(M(M(dx, rh), m.f(ax + 0x90))))


# ---- 4fed90: wheel stage (base s0 = 0, evaluated at s, written to n)
def wheel_stage(m, b, s, n, h):
    c0 = slot(m, b)
    st = m.u(c0 + 0x294)
    h3 = S(M(h, C033))
    for i in range(4):
        ty = m.u(c0 + 0x2B0 + 4 * i)
        ax = st + 4 * (2 if i >= 2 else 1)
        c = m.u(b + 0x9C) + 0x10C * i
        w = m.u(c + 0x100)
        K, De, Li, im = m.f(ax + 0x84), m.f(ax + 0x90), m.f(ax + 0xA8), m.f(ty + 0x38)
        x = m.f(w + 0x140 + 4 * s)
        q_ = A(M(M(B(-m.f(w + 0xF0), m.f(w + 0x118)), im), h3), m.f(w + 0x12C))
        q = S(q_)
        z = S(M(q_, h3))
        F1_ = M(-M(A(x, z), K), Li)
        d1_ = M(De, q)
        F1 = S(F1_)
        d1 = S(d1_)
        q2_ = A(M(M(B(-F1_, d1), im), h3), q)
        z2 = S(A(M(h3, q2_), z))
        q2 = S(q2_)
        F = S(A(M(-M(A(x, z2), K), Li), F1))
        d = S(A(M(De, q2), d1))
        F = S(M(F, C05))
        d = S(M(C05, d))
        m.wf(w + 0xF0 + 4 * s, F)
        m.wf(w + 0x118 + 4 * s, d)
        acc = S(M(B(-F, d), im))
        m.wf(w + 0x104 + 4 * s, acc)
        m.wf(c + 16 * n + 12, 0.0)
        m.wf(c + 16 * n + 4, S(A(M(m.f(w + 0x12C + 4 * s), h), m.f(c + 4))))
        m.wf(w + 0x12C + 4 * n, S(A(M(h, acc), m.f(w + 0x12C))))


def skew(w):
    x, y, z = w
    return [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]]  # 42cbb0


# ---- 4fe7a0 (cars) / 4feae0 (others: s = n = 0, semi-implicit Euler)
def body_stage(m, b, s, n, h):
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    im = m.f(b + 0x14)
    car = layout is CAR
    for i in range(3):
        a_ = M(m.f(p + layout.fc + 16 * s + 4 * i), im)
        a = S(a_)
        m.wf(p + layout.a + 16 * s + 4 * i, a)
        v_ = A(M(a, h), m.f(p + layout.v + 4 * i))
        v = S(v_)
        m.wf(p + layout.v + 16 * n + 4 * i, v)
        m.wf(
            p + layout.x + 16 * n + 4 * i,
            S(
                A(
                    M(m.f(p + layout.v + 16 * s + 4 * i) if car else v_, h),
                    m.f(p + layout.x + 4 * i),
                )
            ),
        )
    R = rm(m, p + layout.att + 64 * s)
    d = mul3(skew(rv(m, p + layout.w + 16 * s)), R)
    R0 = rm(m, p + layout.att)
    for i in range(3):
        wv(m, p + layout.datt + 64 * n + 16 * i, d[i])
    N = [[S(A(M(d[i][k], h), R0[i][k])) for k in range(3)] + [0.0] for i in range(3)]
    for i in range(3):
        wv(m, p + layout.att + 64 * n + 16 * i, N[i])
    t = rotT(R if car else N, rv(m, p + layout.tq + 16 * s))
    L0 = rv(m, p + layout.L)
    wv(m, p + layout.L + 16 * n, [S(A(M(t[i], h), L0[i])) for i in range(3)] + [0.0])


def comb(m, dst, k1, k2, k3, k4, h6):  # 4f9be0: x, y, z have three different groupings
    a, b, c, d, o = (rv(m, q) for q in (k1, k2, k3, k4, dst))

    def T(i):
        return A(M(A(b[i], c[i]), 2.0), a[i])

    wv(
        m,
        dst,
        [
            S(A(M(A(T(0), d[0]), h6), o[0])),
            S(A(M(A(S(T(1)), d[1]), h6), o[1])),
            S(A(M(h6, A(T(2), d[2])), o[2])),
            0.0,
        ],
    )


def comb1(m, dst, a, h6):
    k = [m.f(a + 4 * i) for i in range(4)]
    m.wf(dst, S(A(M(A(A(M(A(k[1], k[2]), 2.0), k[0]), k[3]), h6), m.f(dst))))  # 4f9bc0


def recentre(
    m, b, old
):  # keep the centre of gravity where the integration put it although the matrix changed
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    r = rot(rm(m, p), rv(m, b + 0x3C))
    x = [S(A(m.f(p + layout.x + 4 * i), old[i])) for i in range(3)]
    wv(m, p + layout.x, [S(B(x[i], r[i])) for i in range(3)])


# ---- 4ff090. state = race state [gameflow+0xc10]; go = [0x8d9780]
def step_car(m, b, dt, state=4, go=1):
    p = m.u(b + 0x2C)
    old = rv(m, b + 0x6C)
    h2 = S(M(dt, C05))
    h6 = S(M(dt, C6))
    gravity_springs(m, b)
    spring_stage(m, b, 0, h2)
    for s in range(1, 5):
        for q in (0x490, 0x440):
            wv(m, p + q + 16 * s, rv(m, p + q, 4))
    damping(m, b, 0)
    wheel_stage(m, b, 0, 1, h2)
    body_stage(m, b, 0, 1, h2)
    world_inertia(m, b, 1)
    for s, h, hn in ((1, h2, h2), (2, dt, dt), (3, dt, dt)):
        spring_stage(m, b, s, hn)
        damping(m, b, s)
        wheel_stage(m, b, s, s + 1, h)
        body_stage(m, b, s, s + 1, h)
        world_inertia(m, b, s + 1)
    m.wb(b + 7, 0)
    comb(m, p + 0x5D0, p + 0x620, p + 0x630, p + 0x640, p + 0x650, h6)
    wv(m, b + 0x4C, [0.0] * 4)
    comb(
        m, b + 0x4C, p + 0x5D0, p + 0x5E0, p + 0x5F0, p + 0x600, h6
    )  # v0 is already the NEW velocity
    if state == 2 and not go:
        m.wf(b + 0x4C, 0.0)
        m.wf(b + 0x54, 0.0)
    if state == 6:
        for i in range(4):
            m.wf(m.u(m.u(b + 0x9C) + 0x10C * i + 0x100) + 0xC4, 0.0)
    else:
        for i in range(3):
            m.wf(p + 0x580 + 4 * i, S(A(m.f(b + 0x4C + 4 * i), m.f(p + 0x580 + 4 * i))))
    m.wf(p + 0x58C, 0.0)
    for i in range(3):
        comb(m, p + 16 * i, *(p + 0x140 + 64 * s + 16 * i for s in range(1, 5)), h6)
    R = rm(m, p)
    wv(m, SCR, rot(R, rv(m, p + 0x4E0)))
    comb(m, SCR, p + 0x440, p + 0x450, p + 0x460, p + 0x470, h6)
    wv(m, p + 0x4E0, rotT(R, rv(m, SCR)) + [0.0])
    turn = ortho(R)
    for i in range(3):
        wv(m, p + 16 * i, turn[i] + [0.0])
    world_inertia(m, b, 0)
    limits(m, b, h6)
    recentre(m, b, old)


SCR = 0x7FF00000


def limits(
    m, b, h6
):  # wheel travel; returns True when the bottom-out rumble 0x5082e0 fires
    c0 = slot(m, b)
    st = m.u(c0 + 0x294)
    up = m.u(b + 0x38) + 0x10
    best = 0.0
    thump = False
    for i in range(4):
        c = m.u(b + 0x9C) + 0x10C * i
        w = m.u(c + 0x100)
        m.wf(SCR, m.f(c + 4))
        comb1(m, SCR, w + 0x12C, h6)
        y = m.f(SCR)
        comb1(m, w + 0x12C, w + 0x104, h6)
        r2 = M(m.f(m.u(c0 + 0x2B0 + 4 * i) + 0x28), 2.0)
        ax = st + 4 * (2 if i >= 2 else 1)
        hi = S(A(m.f(ax + 0xB4), r2))
        lo = S(A(r2, m.f(ax + 0xC0)))
        if y > hi:
            e_ = B(y, hi)
            e = S(e_)
            thump |= e_ > m.f(0x5948FC)
            if e > 0:
                e = S(M(e, m.f(up + 4)))
                e = e if m.f(up + 4) >= f32(0.8) else 0.0
                best = max(best, e)
        m.wf(c + 4, lo if y < lo else hi if y > hi else y)
        m.wf(c + 0xC, 0.0)
    q = m.u(b + 0x34)
    for i in range(4):
        m.wf(q + 4 * i, S(A(M(m.f(up + 4 * i), best), m.f(q + 4 * i))))
    return thump


# ---- 4ff7d0
def step_prop(m, b, dt):
    p = m.u(b + 0x2C)
    old = rv(m, b + 0x6C)
    gravity_springs(m, b)
    damping(m, b, 0)
    body_stage(m, b, 0, 0, dt)
    m.wb(b + 7, 0)
    wv(m, b + 0x4C, rv(m, p + PROP.v, 4))
    rot = ortho(rm(m, p))
    for i in range(3):
        wv(m, p + 16 * i, rot[i] + [0.0])
    world_inertia(m, b, 0)
    recentre(m, b, old)


# ---- 4fdbf0, first part: angular damping for the NEXT substep. ent = entity data
def angular_damping(m, b):
    if not m.b(slot(m, b) + 0x30E) or m.b(b + 1) != 5:
        return
    ent = m.u(m.u(b + 0xC) + 4)
    t = S(D(m.f(ent + 0xD4), m.f(0x5948E8)))
    t = 0.0 if not t > 0 else min(t, 1.0)
    w = m.u(b + 0x2C) + 0x530
    u = [S(M(abs(m.f(w + 4 * i)), 1.0)) for i in range(4)]
    e = [S(M(x, t)) for x in u]
    for i in range(4):
        lo, hi = m.f(0x8ECF78 + 4 * i), m.f(0x8ECF68 + 4 * i)
        m.wf(b + 0x5C + 4 * i, S(A(S(A(M(B(hi, lo), t), lo)), e[i])))
    if (
        m.b(m.u(ent + 0xC0) + 0xFD) & 1 and m.f(b + 0x90) != 0
    ):  # drift assist flag of the driver type
        k = m.f(0x5948F0)
        y = m.f(b + 0x60)
        m.wf(b + 0x60, S(A(y, min(max(y, -k), k))))


# ---- 500b60: mass, centre of gravity, inertia from the MASS list (nodes: kind, x, y, z, 0, mass, next)
def mass_properties(m, b, node):
    c0 = slot(m, b)
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    T = [[0.0] * 3 for _ in range(3)]
    cg = [0.0] * 3
    mass = 0.0
    k = m.f(0x5948D4)
    sc = rv(m, b + 0x7C, 4)
    while node:
        x, y, z = (S(M(m.f(node + 4 + 4 * i), sc[i])) for i in range(3))
        q = S(M(m.f(node + 0x14), sc[3]))
        if m.u(c0 + 0x2AC):
            q = S(M(q, m.f(m.u(c0 + 0x2AC) + 0x18)))
        if m.u(node) == 1:
            st = m.u(c0 + 0x294)
            x, y, z = rv(m, st + 0x118)
            q = m.f(st + 0x128)
        if m.u(c0 + 0x2A0):
            q = S(M(q, m.f(m.u(c0 + 0x2A0) + 0x48)))
        yy, zz = S(M(y, y)), S(M(z, z))
        mk, nk = S(M(k, q)), S(M(-k, q))
        xx = M(x, x)
        xy, xz, yz = S(M(M(x, y), nk)), S(M(M(x, z), nk)), S(M(M(y, z), nk))
        for i, j, v in (
            (0, 1, xy),
            (0, 2, xz),
            (1, 0, xy),
            (1, 2, yz),
            (2, 0, xz),
            (2, 1, yz),
        ):
            T[i][j] = S(A(T[i][j], v))
        T[0][0] = S(A(M(A(M(y, y), zz), mk), T[0][0]))
        T[1][1] = S(A(M(A(xx, zz), mk), T[1][1]))
        T[2][2] = S(A(M(A(xx, yy), mk), T[2][2]))
        cg = [S(A(M(q, v), cg[i])) for i, v in enumerate((x, y, z))]
        mass = S(A(mass, q))
        node = m.u(node + 0x18)
    im = D(1.0, mass)
    m.wf(b + 0x10, mass)
    m.wf(b + 0x14, S(im))
    cg = [S(M(im if i == 0 else S(im), v)) for i, v in enumerate(cg)]
    wv(m, b + 0x3C, cg + [0.0])
    for i in range(3):
        wv(m, p + layout.I + 16 * i, T[i] + [0.0])
    V = inv3(T)
    for i in range(3):
        wv(m, p + layout.Ii + 16 * i, V[i])
    wv(m, b + 0x6C, rot(rm(m, p), cg))
    [world_inertia(m, b, s) for s in range(layout.n)]


# ---- 4fd070, per body, without the ground queries
def prologue(m, b, k):
    layout = lay(m, b)
    p = m.u(b + 0x2C)
    R = rm(m, p)
    c0 = slot(m, b)
    m.wu(c0 + 0x2C8, 0)
    wv(m, b + 0x6C, rot(R, rv(m, b + 0x3C)))
    wv(m, b + 0x8C, rot(R, rv(m, p + layout.w)))
    m.wf(b + 0x1C, S(math.atan2(R[2][0], R[2][2])))
    for i in range(m.b(b + 5)):
        c = m.u(b + 0x9C) + 0x10C * i
        wv(m, c + 0x50, rot(R, rv(m, c)))
        w = m.u(c + 0x100)
        if w:
            wv(m, w + 0x50, rot(R, rv(m, w + 0x40)))
    if k == 0:
        [m.wu(c0 + 0x2CC + 4 * i, 0) for i in range(9)]


# ---- 42d430: number in a text database (.DAT). Here the per-operation chop matters: nearest f64 gives other bits
def number(t):
    neg = t.startswith("-")
    a, _, b = t.lstrip("-").partition(".")
    v = 0.0
    k = 1
    for c in a:
        v = A(float(ord(c) - 48), M(v, 10.0))
    for c in b:
        k *= 10
        v = A(v, D(float(ord(c) - 48), float(k)))
    return S(-v if neg else v)
