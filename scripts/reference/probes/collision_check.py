#!/usr/bin/env python3
"""Compare collision_port.py with the original functions on the cars of a snapshot; prints the worst error and test vectors."""

import sys
import os
import random
import math

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from collision_dump import F, bodies, slot
from emu import Emu
import collision_port as P

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

e = Emu(
    sys.argv[1]
    if len(sys.argv) > 1 and sys.argv[1][0] != "-"
    else R + "/artifacts/reference/snap_race0",
    fpcw=0x1E7F,
)
BS = [b for _, b in bodies(e)]
BUF = e.alloc(1024)


def buf(i, *v):
    a = BUF + 64 * i
    e.wf32(a, *map(float, v))
    return a


def m3(a):
    v = e.rf32(a, 12)
    return [P.v3(v[4 * i : 4 * i + 3]) for i in range(3)]


def read(b):
    x = P.Body()
    s = e.ru32(b + 0x2C)
    x.type = e.r(b + 1, 1)[0]
    c = x.type == 5
    x.mass, x.inv_mass = map(P.f, e.rf32(b + 0x10, 2))
    x.pos = P.v3(e.rf32(e.ru32(b + 0x34), 3))
    x.m = m3(e.ru32(b + 0x38))
    x.vel = P.v3(e.rf32(e.ru32(b + 0x30), 3))
    x.w = P.v3(e.rf32(b + 0x8C, 3))
    x.ang_vel = P.v3(angvel(b))
    x.ang_mom = P.v3(e.rf32(s + (0x4E0 if c else 0x160), 3))
    x.inv_i = m3(s + (0x300 if c else 0x100))
    x.cg_world = P.v3(e.rf32(b + 0x6C, 3))
    x.cg_local = P.v3(e.rf32(b + 0x3C, 3))
    x.force = P.v3(e.rf32(s + (0x490 if c else 0x150), 3))
    x.torque = P.v3(e.rf32(s + (0x440 if c else 0x140), 3))
    x.ctrl = e.ru32(e.ru32(e.ru32(b + 0xC) + 4) + 0x11C)
    x.wheel_touch = [e.r(e.ru32(b + 0x9C) + 0x10C * i + 0xFC, 1)[0] for i in range(4)]
    x.wall_hit = e.ru32(slot(e, b) + 0x2D0)
    x.wall_rest = P.f(e.rf32(e.ru32(b + 0x9C) + 0x4A0))
    return x


def angvel(b):
    s = e.ru32(b + 0x2C)
    return e.rf32(s + 0x530, 3)


worst = {}


def cmp(name, got, want, ref):
    err = max(abs(float(g) - float(w)) for g, w in zip(got, want, strict=False)) / max(
        ref, max(map(abs, map(float, want)))
    )
    worst[name] = max(worst.get(name, 0), err)


rnd = random.Random(1)
VEC = "-v" in sys.argv
dt = P.S(1 / 60)


def state(b):
    return read(b)


def refresh(b):  # 4fd070's per-body part: cg, ang vel
    s = e.ru32(b + 0x2C)
    e.w(b + 0x8C, e.r(s + 0x530, 12))


hits = 0
sg = None
for t in range(400):
    e.save()
    b = BS[t % len(BS)]
    refresh(b)
    s = e.ru32(b + 0x2C)
    vel = [rnd.uniform(-40, 40), rnd.uniform(-3, 3), rnd.uniform(-40, 40)]
    e.wf32(s + 0x5D0, *vel)
    th = rnd.uniform(0, 6.28)
    c = P.v3([p + rnd.uniform(-2, 2) for p in e.rf32(s + 0x580, 3)])
    r = P.f(rnd.uniform(0.3, 1))
    off = rnd.uniform(-0.2, 1.1) * float(r)
    al = rnd.uniform(-0.3, 10.3)
    ln = 10.0
    dx, dz = math.cos(th), math.sin(th)
    n = (-dz, dx)
    x0 = float(c[0]) - n[0] * off - dx * al
    z0 = float(c[2]) - n[1] * off - dz * al
    seg = [P.f(q) for q in (x0, z0, dx, dz, ln)]
    if sg is None:
        sg = e.alloc(256)
    p1x = P.S(seg[2] * seg[4] + seg[0])
    p1z = P.S(seg[3] * seg[4] + seg[1])
    e.wf32(
        sg + 0x10,
        seg[2],
        0,
        seg[3],
        0,
        -seg[3],
        0,
        seg[2],
        0,
        seg[0],
        0,
        seg[1],
        0,
        p1x,
        0,
        p1z,
        0,
    )
    cc = buf(0, *c, r)
    pt = buf(1, 0, 0, 0, 0)
    nn = buf(2, 0, 0, 0, 0)
    hit = e.call(0x505440, eax=sg, edx=cc, stack=[e.f(float(r)), pt, nn]).eax
    w = P.wall_test(seg, c, r)
    assert bool(hit) == bool(w), (t, hit, w)
    if hit:
        hits += 1
        cmp("wall_test", e.rf32(pt, 3) + e.rf32(nn, 3), list(w[0]) + w[1], 1)
        x = read(b)
        y0 = read(b)
        e.wf32(pt + 4, float(x.pos[1]))
        point = P.v3(e.rf32(pt, 3))
        n = P.v3(e.rf32(nn, 3))
        e.call(
            0x505340,
            eax=b,
            edx=pt,
            ebx=nn,
            ecx=cc,
            stack=[e.f(float(r)), sg, e.f(float(dt))],
        )
        P.wall_hit(x, n, point, c, r, dt)
        g = read(b)
        for k, ref in (
            ("pos", 1),
            ("vel", 10),
            ("ang_mom", 1e3),
            ("force", 1e3),
            ("torque", 1e3),
        ):
            cmp("wall_hit." + k, getattr(x, k), getattr(g, k), ref)
        cmp("wall_hit.ang_vel", x.ang_vel, angvel(b), 1)
        if VEC and hits <= 4:
            print(
                "WALL",
                "car",
                t % len(BS),
                "vel",
                F(tuple(map(float, vel))),
                "seg",
                F(tuple(map(float, seg))),
                "sphere",
                F(tuple(map(float, c + [r]))),
                "-> n",
                F(tuple(map(float, n))),
                "dpos",
                F(
                    tuple(
                        float(P.f(p - q)) for p, q in zip(g.pos, y0.pos, strict=False)
                    )
                ),
                "vel",
                F(tuple(map(float, g.vel))),
                "angvel",
                F(angvel(b)),
                "force",
                F(tuple(map(float, g.force))),
                "torque",
                F(tuple(map(float, g.torque))),
            )
    e.restore()
for t in range(300):
    e.save()
    ia, ib = rnd.sample(range(len(BS)), 2)
    a, b = BS[ia], BS[ib]
    [refresh(q) for q in (a, b)]
    for q in (a, b):
        e.wf32(
            e.ru32(q + 0x2C) + 0x5D0,
            rnd.uniform(-40, 40),
            rnd.uniform(-3, 3),
            rnd.uniform(-40, 40),
        )
    A = None if t % 5 == 4 else a
    pa = e.ru32(a + 0x34)
    th = rnd.uniform(0, 6.28)
    n = P.v3((math.cos(th) * 0.99, 0.14, math.sin(th) * 0.99))
    nn = buf(3, *n, 0)
    rel = P.v3([rnd.uniform(-2, 2), rnd.uniform(0, 1), rnd.uniform(-2, 2)])
    rl = buf(4, *rel, 0)
    # bring B next to A
    pp = e.rf32(pa, 3)
    q = e.ru32(b + 0x34)
    o = e.rf32(q, 3)
    np_ = [pp[0] + 2 * float(n[0]), pp[1], pp[2] + 3 * float(n[2])]
    e.wf32(q, *np_)
    cg = e.rf32(b + 0x6C, 3)
    dep = P.f(rnd.uniform(0, 0.3))
    xa = read(a) if A else None
    xb = read(b)
    pos = P.v3(pp)
    e.call(0x504370, eax=A or 0, edx=b, ebx=pa, ecx=nn, stack=[e.f(float(dep)), rl, nn])
    P.separate(xa, xb, pos, n, dep, rel)
    ga, gb = read(a), read(b)
    cmp("separate", xb.pos + (xa.pos if A else []), gb.pos + (ga.pos if A else []), 1)
    pos = P.v3(e.rf32(pa, 3))
    e.call(0x504830, eax=A or 0, edx=b, ebx=pa, ecx=rl, stack=[nn, e.f(float(dt))])
    P.collide(xa, xb, pos, n, rel, dt)
    ga, gb = read(a), read(b)
    for k in ("force", "torque"):
        cmp(
            "collide." + k,
            getattr(xb, k) + (getattr(xa, k) if A else []),
            getattr(gb, k) + (getattr(ga, k) if A else []),
            1e4,
        )
    if "-d" in sys.argv and t < 12:
        for nm, p_, g_ in (("A", xa, ga), ("B", xb, gb)):
            if p_:
                print(
                    t,
                    nm,
                    p_.ctrl,
                    F(tuple(map(float, p_.torque))),
                    "|",
                    F(tuple(map(float, g_.torque))),
                )
    if VEC and t < 6:
        print(
            "HIT",
            "A",
            ia if A else None,
            "B",
            ib,
            "n",
            F(tuple(map(float, n))),
            "rel",
            F(tuple(map(float, rel))),
            "depth",
            float(dep),
            "posB",
            F(tuple(np_)),
            "velA",
            F(tuple(map(float, ga.vel))),
            "velB",
            F(tuple(map(float, gb.vel))),
            "-> posA",
            F(tuple(map(float, ga.pos))),
            "posB",
            F(tuple(map(float, gb.pos))),
            "forceA",
            F(tuple(map(float, ga.force))),
            "forceB",
            F(tuple(map(float, gb.force))),
            "torqueB",
            F(tuple(map(float, gb.torque))),
        )
    e.restore()
print("wall hits", hits)
[print(f"{k:20} worst relative error {v:.2e}") for k, v in worst.items()]
