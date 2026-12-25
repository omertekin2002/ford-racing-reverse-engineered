#!/usr/bin/env python3
"""Checks that need no port of the forces: list walk quirks, guard, once-per-tick model forces, type 4 points, energy, text numbers.
~/.local/share/fr3-tools/venv/bin/python physics-core_lists.py"""

import os
import random
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
s = importlib.util.spec_from_file_location("C", H + "/physics-core_check.py")
C = importlib.util.module_from_spec(s)
s.loader.exec_module(C)
P = C.P
S, A, M, B = P.S, P.A, P.M, P.B
e = C.Emu(C.SNAP, fpcw=0x1E7F)
e.hook(0x40A860, lambda e: 0)
R = random.Random(1)
BASE = e.heap


def lists():
    r = {}
    for i in range(10):
        n = e.ru32(e.ru32(0x8ECF40 + 4 * i) + 0x10)
        nodes = []
        while n:
            nodes.append(e.r(n + 0x20, 1)[0])
            n = e.ru32(n + 0x10)
        if nodes:
            r[i] = nodes
    return r


def step(k=0):
    e.call(0x4FD070, eax=k)
    e.call(0x4FD5E0, eax=k, edx=1)
    e.call(0x50C910, eax=k)


bs = C.bodies(e)


def st(b):
    return e.ru32(b + 0x2C)


for _t in bs:
    assert e.r(e.ru32(0x594AF0), 1) is not None
ns = []
n = e.ru32(e.ru32(0x594AF0) + 0x10)
while n:
    ns.append(n + 0x20)
    n = e.ru32(n + 0x10)
print(
    "entity data +0xc0 is the car model:",
    all(e.ru32(e.ru32(e.ru32(b + 0xC) + 4) + 0xC0) in ns for b in bs),
)
e.save()
print("lists", lists())
[e.wf32(P.CARS + 0x31C * i + 0x228, 0.15) for i in range(6)]
for t in range(6):
    step()
    print("  all lap fractions 0.15, after substep", t + 1, lists())
e.restore()
a, b = bs[:2]
e.wu32(st(a) + 0x5D0, 0x7FC00000)
e.wf32(st(b) + 0x580, 123456.0)
e.call(0x4FCB90)
print(
    "guard: NaN in car",
    e.r(a, 1)[0],
    "->",
    lists(),
    "V",
    e.rf32(st(a) + 0x5D0, 3),
    "| next car out of range, X stays",
    e.rf32(st(b) + 0x580),
)
e.restore()
for k in (0, 1):
    [e.wf32(st(b) + o, 0, 0, 0, 0) for b in bs for o in (0x440, 0x490)]
    e.call(0x50C910, eax=k)
    print(
        f"accumulators written by the model step k={k}:",
        [
            (
                e.r(b, 1)[0],
                [
                    round(x, 1)
                    for x in e.rf32(st(b) + 0x490, 3) + e.rf32(st(b) + 0x440, 3)
                ],
            )
            for b in bs[:3]
        ],
    )
    e.restore()
# ---- type 4 points and energy on synthetic bodies
e.hook(0x501B50, lambda e: 0, pop=4)
bad = n = late = be = 0
f4 = [e.rf32(0x57BCF8 + 4 * i) for i in range(4)]
for t in range(400):
    e.save()
    node = e.alloc(0xE0)
    b = node + 0x20
    p = e.alloc(0x1B0)
    pts = e.alloc(8 * 0x10C)
    ent = e.alloc(16)
    data = e.alloc(0x400)

    def u(k, n):
        return [R.uniform(-k, k) for _ in range(n)]

    e.w(b, bytes([20, 4, 1, 1, 0, 8]))
    e.wu32(b + 0xC, ent)
    e.wu32(ent, 10, data)
    e.wu32(b + 0x2C, p, p + 0x190, p + 0x180, p)
    e.wu32(b + 0x9C, pts)
    e.wf32(
        b + 0xA0,
        *[-R.uniform(0.1, 1) for _ in range(3)],
        *[R.uniform(0.1, 1) for _ in range(3)],
    )
    e.wf32(b + 0x10, R.uniform(1, 60))
    X = P.ortho([u(1, 3) for _ in range(3)])
    for i in range(3):
        e.wf32(p + 16 * i, *X[i], 0.0)
        e.wf32(p + 0xC0 + 16 * i, *u(0.5, 3), 0.0)
    e.wf32(p + 0x180, *u(50, 3), 0.0)
    e.wf32(p + 0x190, *(u(20, 3) if t % 10 else [0.0] * 3), 0.0)
    e.wf32(p + 0x170, *u(9, 3), 0.0)
    for i in range(8):
        c = pts + 0x10C * i
        e.wf32(c, *u(1, 3), 0.0)
        e.w(c + 0x105, bytes([R.random() < 0.8]))
        e.wf32(c + 0x98, R.uniform(-60, -40) if t % 2 else R.uniform(-5, 60))
    [e.wu32(e.ru32(0x8ECF40 + 4 * i) + 0x10, 0) for i in range(10)]
    e.wu32(e.ru32(0x8ECF40) + 0x10, node)
    V = e.rf32(p + 0x190, 3)
    bx = e.rf32(b + 0xA0, 6)
    d = P.norm(V)
    old = [e.rf32(pts + 0x10C * i, 3) for i in range(8)]
    e.call(0x4FD070, eax=1)
    mn, mx = bx[:3], bx[3:]

    def ring(s, c, d=d, mn=mn, mx=mx):
        return (
            S(M(M(d[0], s), mx[0])),
            S(M(mn[1], c)),
            S(M(M(d[2], s), mx[2])),
        )

    w = [
        (0, mn[1], 0),
        ring(*f4[:2]),
        ring(*f4[2:]),
        (0, 0, mn[2]),
        (0, 0, mx[2]),
        (mn[0], 0, 0),
        (mx[0], 0, 0),
        (0, mx[1], 0),
    ]
    for i in range(8):
        for g, h in zip(
            e.rf32(pts + 0x10C * i, 3),
            P.rotT(X, [float(x) for x in w[i]]),
            strict=False,
        ):
            n += 1
            bad += g != h
        late += list(e.rf32(pts + 0x10C * i + 0x50, 3)) == P.rot(X, old[i])

    def ln(v):
        return P.Q(P.dot(v, v))

    mass = e.rf32(b + 0x10)
    py = e.rf32(p + 0x184)
    low = 3.4028234663852886e38
    for i in range(8):
        c = pts + 0x10C * i
        if e.r(c + 0x105, 1)[0]:
            low = min(low, S(B(S(A(e.rf32(c + 0x54), py)), e.rf32(c + 0x98))))
    pe = S(M(M(mass, low), e.rf32(0x57BDB4)))
    ex = A(
        A(
            S(
                M(
                    ln(
                        P.rot(
                            [e.rf32(p + 0xC0 + 16 * i, 4) for i in range(3)],
                            e.rf32(p + 0x170, 3),
                        )
                    ),
                    0.5,
                )
            ),
            S(M(ln(V), S(M(mass, 0.5)))),
        ),
        max(pe, 0.0),
    )
    be += S(ex) != S(e.call(0x5013E0, eax=b).st0)
    e.restore()
    e.heap = BASE
print(
    f"type 4: {n} point coordinates, {bad} differ; world_position still made from the previous points: {late}/3200; energy: {be} of 400 differ"
)
# ---- 0x42d430 through its character reader
t = {}
f = e.alloc(16)
e.wu32(f, 0, 1)


def rd(e):
    q = e.reg("eax")
    c = t["s"][t["p"] : t["p"] + 1]
    t["p"] += 1
    e.w(q, (c or b"\xff") + b"\0")
    return q if c else 0


e.hook(0x4019B0, rd)
e.hook(0x401940, lambda e: t.__setitem__("p", t["p"] - 1) or 0)


def num(s):
    t.update(s=s.encode() + b" ", p=0)
    return S(e.call(0x42D430, eax=f).st0)


bad = 0
for _ in range(20000):
    s = (
        "-" * (R.random() < 0.3)
        + str(R.randint(0, 10 ** R.randint(0, 6)))
        + (
            "." + "".join(R.choice("0123456789") for _ in range(R.randint(0, 9)))
            if R.random() < 0.8
            else ""
        )
    )
    bad += num(s) != P.number(s)
print(
    "text numbers: 20000,",
    bad,
    "differ;",
    {s: num(s) for s in (".5", "-.5", "5.", "1e3", "+3.5")},
)
# ---- prop bodies: the pool holds type 2 only; a body is re-initialised without clearing its motion; a body at rest is preferred to an unused one
e.hooks.clear()
e.hook(0x40A860, lambda e: 0)
e.save()
pool = e.ru32(0x8F2490, 20)
print(
    "prop pool types",
    {e.r(q + 1, 1)[0] for q in pool},
    "energies",
    {e.rf32(q + 0x18) for q in pool},
    "game time",
    e.rf32(0x5917C4),
)


def g():
    return pool.index(e.call(0x50AFE0, eax=0).eax)


print("all unused -> entry", g())
e.restore()
e.wf32(pool[7] + 0x18, 1.5)
print("entry 7 at rest (energy 1.5) ->", g())
e.restore()
b = pool[0]
p = st(b)
c = P.CARS + 0x31C * e.r(b, 1)[0]
[e.wu32(c + o, e.ru32(P.CARS + o)) for o in (0x294, 0x2A0, 0x2AC, 0x2C0, 0x2C4)]
e.wf32(p + 0x190, 3.0, 4.0, 5.0)
e.wf32(p + 0x160, 6.0, 7.0, 8.0)
e.call(0x4FB3D0, eax=b, edx=0, ebx=0xFFFFFFFF, ecx=2, stack=[0])
print(
    "after rb_init of a used type 2 body: V",
    e.rf32(p + 0x190, 3),
    "L",
    e.rf32(p + 0x160, 3),
)
