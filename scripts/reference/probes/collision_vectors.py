#!/usr/bin/env python3
"""Write docs/original/collision-vectors.json: complete inputs and ORIGINAL outputs (emulated, fpcw 0x1e7f) of the wall pass 504ff0,
the car pair 503830, the obstacle/car impulse with a fixed body, and the body-point pass 502760."""

import json
import collision_port as P
import math
from collision_check import BS, R, e, read, refresh, rnd
from collision_check2 import dt, ground, walls
from collision_check4 import allw, full, node
from collision_dump import slot

rnd.seed(7)


def L(v):
    return [float(x) for x in v]


def st(x):
    return dict(
        type=x.type,
        ctrl=x.ctrl,
        mass=float(x.mass),
        inv_mass=float(x.inv_mass),
        radius=float(x.radius),
        pos=L(x.pos),
        rows=[L(r) for r in x.m],
        vel=L(x.vel),
        w_latched=L(x.w),
        ang_mom=L(x.ang_mom),
        inv_inertia_world=[L(r) for r in x.inv_i],
        cg_world=L(x.cg_world),
        cg_local=L(x.cg_local),
        box_min=L(x.box_min),
        box_max=L(x.box_max),
        spheres=[L(s) for s in x.spheres],
        force=L(x.force),
        torque=L(x.torque),
        wheel_touch=x.wheel_touch,
        wall_hit=int(x.wall_hit),
    )


def out(b):
    g = read(b)
    return dict(
        pos=L(g.pos),
        vel=L(g.vel),
        ang_mom=L(g.ang_mom),
        ang_vel=L(g.ang_vel),
        force=L(g.force),
        torque=L(g.torque),
    )


R_ = dict(dt=float(dt), wall=[], pair=[], points=[])
while len(R_["wall"]) < 24:
    e.save()
    b = BS[rnd.randrange(6)]
    s = e.ru32(b + 0x2C)
    refresh(b)
    w = rnd.choice(allw)
    al = rnd.uniform(0, w[4])
    o = rnd.uniform(0, 2.2)
    y = e.rf32(e.ru32(b + 0x34), 3)[1]
    e.wf32(
        e.ru32(b + 0x34), w[0] + w[2] * al - w[3] * o, y, w[1] + w[3] * al + w[2] * o
    )
    e.wf32(s + 0x5D0, *[rnd.uniform(-20, 20) for _ in range(3)])
    x = full(b)
    i = st(x)
    e.call(0x504FF0, eax=b, stack=[e.f(float(dt))])
    hit = e.ru32(slot(e, b) + 0x2D0)
    if hit or rnd.random() < 0.05:
        R_["wall"].append(
            dict(
                body=i,
                segments=[list(q) for q in walls(x.pos[0], x.pos[2])],
                out=dict(out(b), wall_hit=hit),
            )
        )
    e.restore()
while len(R_["pair"]) < 24:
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
    ia, ib = st(xa), st(xb)
    e.call(0x503830, eax=a, edx=0, ebx=node(a), stack=[e.f(float(dt))])
    ga = out(a)
    if ga["pos"] != ia["pos"] or rnd.random() < 0.05:
        R_["pair"].append(dict(a=ia, b=ib, out_a=ga, out_b=out(b)))
    e.restore()
e.wf32(0x5948D0, P.S(1 / dt))
while len(R_["points"]) < 8:
    e.save()
    b = BS[rnd.randrange(6)]
    s = e.ru32(b + 0x2C)
    refresh(b)
    C = e.ru32(b + 0x9C)
    e.wf32(s + 0x5D0, *[rnd.uniform(-10, 10) for _ in range(3)])
    x = full(b)
    i = st(x)
    P_ = []
    for j in range(14):
        c = C + 0x10C * j
        off = P.v3(e.rf32(c + 0x50, 3))
        n = P.v3((0.1, 0.99, 0.1))
        h = -3.0 if j < 4 else rnd.uniform(-0.3, 0.1)
        g = P.sub(P.add(x.pos, off), P.scale(n, P.f(-h)))
        e.wf32(c + 0x94, *map(float, g))
        e.wf32(c + 0x74, *map(float, n))
        e.w(c + 0x105, b"\1")
        if j > 3:
            P_.append(
                dict(offset=L(off), ground=L(g), normal=L(n), mu=e.rf32(c + 0x6C))
            )
    i["accel"] = L(P.v3(e.rf32(s + 0x620, 3)))
    e.call(0x502760, eax=b, stack=[e.f(float(dt))])
    R_["points"].append(dict(body=i, points=P_, out=out(b)))
    e.restore()
R_["ground"] = [
    dict(x=x, z=z, y=float(ground((x, 0, z))[0]), normal=L(ground((x, 0, z))[1]))
    for x, z in (
        (-896.4, 262.6),
        (-921.95, 361.3),
        (-904.17, 209.35),
        (-1026.5, 487.0),
        (-804.74, -19.4),
    )
]
R_["ground_track"] = "track of snap_race0 (JAPBR/JAPBF mesh)"
json.dump(
    R_, open(R + "/docs/original/collision-vectors.json", "w"), separators=(",", ":")
)
print({k: len(v) for k, v in R_.items() if isinstance(v, list)})
