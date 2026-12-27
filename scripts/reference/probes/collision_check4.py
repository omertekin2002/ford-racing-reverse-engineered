#!/usr/bin/env python3
"""Whole wall pass (504ff0) and whole car pair (503830) on random placements next to real walls / other cars."""

import collision_port as P
import math
from collision_check import BS, cmp, e, read, refresh, rnd, worst
from collision_check2 import dt, g_, walls
from collision_dump import F, slot

worst.clear()
nw = nh = 0
for _a in (0x507C40, 0x46BD50, 0x508010):
    pass


def quiet(pop):
    def h(e):
        return 0

    return h


e.hook(0x507C40, lambda e: 0, 32)
e.hook(0x508010, lambda e: 0, 0x24)
e.hook(0x46BD50, lambda e: 0, 4)


def full(b):
    x = read(b)
    s = slot(e, b)
    x.box_min = P.v3(e.rf32(b + 0xA0, 3))
    x.box_max = P.v3(e.rf32(b + 0xAC, 3))
    x.radius = P.f(e.call(0x43F2B0, eax=e.ru32(s + 0x220)).st0)
    x.spheres = []
    x.world_spheres = None
    e.wu32(s + 0x2C8, 0)
    sc = [P.f(q) for q in e.rf32(e.ru32(s + 0x1F0) + 0x7C, 4)]
    n = e.ru32(s + 0x2C4)
    while n:
        v = e.rf32(n, 5)
        x.spheres.append(
            [P.f(P.f(v[i]) * sc[i]) for i in range(3)] + [P.f(P.f(v[4]) * sc[3])]
        )
        n = e.ru32(n + 0x14)
    return x


allw = [
    s
    for iz in range(g_["nz"])
    for ix in range(g_["nx"])
    for s in walls(g_["x0"] + (ix + 0.5) * 64, g_["z0"] + (iz + 0.5) * 64)
]


def chk(tag, x, b):
    g = read(b)
    for k, ref in (
        ("pos", 1),
        ("vel", 10),
        ("ang_mom", 1e3),
        ("force", 1e4),
        ("torque", 1e4),
    ):
        cmp(tag + k, getattr(x, k), getattr(g, k), ref)


for t in range(200):
    e.save()
    b = BS[t % 6]
    s = e.ru32(b + 0x2C)
    refresh(b)
    w = rnd.choice(allw)
    al = rnd.uniform(0, w[4])
    o = rnd.uniform(0, 2.2)
    e.wf32(
        e.ru32(b + 0x34),
        w[0] + w[2] * al - w[3] * o,
        e.rf32(e.ru32(b + 0x34), 3)[1],
        w[1] + w[3] * al + w[2] * o,
    )
    e.wf32(s + 0x5D0, *[rnd.uniform(-20, 20) for _ in range(3)])
    x = full(b)
    v0 = x.vel
    p0 = x.pos
    e.call(0x504FF0, eax=b, stack=[e.f(float(dt))])
    P.car_walls(x, walls(x.pos[0], x.pos[2]), dt)
    chk("wallpass.", x, b)
    nw += x.wall_hit
    if t < 4:
        print(
            "WALLPASS car",
            t % 6,
            "pos",
            F(tuple(map(float, p0))),
            "vel",
            F(tuple(map(float, v0))),
            "-> pos",
            F(tuple(map(float, x.pos))),
            "vel",
            F(tuple(map(float, x.vel))),
            "force",
            F(tuple(map(float, x.force))),
        )
    e.restore()


def node(b):
    return b - 0x20


for _t in range(200):
    e.save()
    i, k = sorted(rnd.sample(range(6), 2))
    a, b = BS[i], BS[k]
    refresh(a)
    refresh(b)
    pa = e.rf32(e.ru32(a + 0x34), 3)
    th = rnd.uniform(0, 6.28)
    r = rnd.uniform(1.5, 4.6)
    e.wf32(
        e.ru32(b + 0x34),
        pa[0] + r * math.cos(th),
        pa[1] + rnd.uniform(-0.3, 0.3),
        pa[2] + r * math.sin(th),
    )
    for q in (a, b):
        e.wf32(e.ru32(q + 0x2C) + 0x5D0, *[rnd.uniform(-20, 20) for _ in range(3)])
    for q in BS:
        e.w(q + 3, b"\1" if q in (a, b) else b"\0")
    xa, xb = full(a), full(b)
    pb0 = xb.pos
    e.call(0x503830, eax=a, edx=0, ebx=node(a), stack=[e.f(float(dt))])
    h = P.pair(xa, xb, dt)
    chk("pair.", xa, a)
    chk("pair.", xb, b)
    nh += h
    if h and nh < 12:
        print(
            "PAIR",
            i,
            k,
            "posA",
            F(tuple(map(float, pa))),
            "posB",
            F(tuple(map(float, pb0))),
            "velA",
            F(tuple(map(float, xa.vel))),
            "velB",
            F(tuple(map(float, xb.vel))),
            "-> hits",
            h,
            "posA",
            F(tuple(map(float, xa.pos))),
            "posB",
            F(tuple(map(float, xb.pos))),
            "forceA",
            F(tuple(map(float, xa.force))),
            "torqueA",
            F(tuple(map(float, xa.torque))),
        )
    e.restore()
print("wall passes with contact", nw, "pair contacts", nh)
[print(f"{k:20} worst relative error {v:.2e}") for k, v in worst.items()]
