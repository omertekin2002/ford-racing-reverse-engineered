#!/usr/bin/env python3
"""Car body points on the ground (roll-over, bottoming): collision_port.body_points against 502760 with the wheels in the air."""

import collision_port as P
from collision_check import BS, cmp, e, read, refresh, rnd, worst
from collision_dump import F

worst.clear()
e.wf32(0x5948C8, 1 / 60)
e.wf32(0x5948D0, 60.0)
dt = P.S(1 / 60)
tot = 0


def acc(b):
    return P.v3(e.rf32(e.ru32(b + 0x2C) + 0x620, 3))


for t in range(120):
    e.save()
    b = BS[t % 6]
    s = e.ru32(b + 0x2C)
    refresh(b)
    C = e.ru32(b + 0x9C)
    e.wf32(s + 0x5D0, *[rnd.uniform(-10, 10) for _ in range(3)])
    x = read(b)
    x.accel = acc(b)
    pts = []
    for i in range(14):
        c = C + 0x10C * i
        o = P.v3(e.rf32(c + 0x50, 3))
        n = P.v3((0.1, 0.99, 0.1))
        h = -3.0 if i < 4 else rnd.uniform(-0.3, 0.1)
        g = P.sub(P.add(x.pos, o), P.scale(n, P.f(-h)))
        e.wf32(c + 0x94, *map(float, g))
        e.wf32(c + 0x74, *map(float, n))
        e.w(c + 0x105, b"\1")
        if i > 3:
            mu = P.f(e.rf32(c + 0x6C))
            pts.append((o, g, n, mu))
    h = P.body_points(x, pts, dt)
    tot += len(h)
    e.call(0x502760, eax=b, stack=[e.f(float(dt))])
    g = read(b)
    for k, ref in (
        ("pos", 1),
        ("vel", 10),
        ("ang_mom", 1e3),
        ("force", 1e3),
        ("torque", 1e3),
    ):
        cmp(k, getattr(x, k), getattr(g, k), ref)
    cmp("accel", x.accel, acc(b), 10)
    touch = [i - 4 for i in range(4, 14) if e.r(C + 0x10C * i + 0xFC, 1)[0]]
    assert set(touch) <= set(h)
    if t < 2:
        print(
            "POINTS car",
            t,
            "touching",
            [i + 4 for i in h],
            "pos",
            F(tuple(map(float, g.pos))),
            "vel",
            F(tuple(map(float, g.vel))),
            "flag touch",
            [i + 4 for i in touch],
        )
    e.restore()
print("contacts", tot)
[print(f"{k:20} worst relative error {v:.2e}") for k, v in worst.items()]

print(
    "roll test",
    [
        round(
            e.call(
                0x534393,
            ).st0,
            3,
        )
    ],
)
