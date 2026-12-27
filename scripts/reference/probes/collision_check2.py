#!/usr/bin/env python3
"""Ground/wall query of the contact points: collision_port.contact_query against 501e30, with random displaced cars."""

import collision_port as P
import struct
from collision_check import BS, cmp, e, read, refresh, rnd, worst
from collision_dump import F
from collision_walls import grid, cell, walls as wl

g_ = grid(e)
OUT = e.alloc(64)
CACHE = None
CELLS = {}


def ground(p):
    e.wf32(OUT, 0, 0, 0, 0, 0, 0, 0, 0)
    ok = e.call(
        0x4676B0,
        stack=[
            e.f(float(p[0])),
            e.f(float(p[1])),
            e.f(float(p[2])),
            0,
            OUT + 32,
            OUT + 16,
            OUT,
            0,
        ],
    ).eax
    return (P.f(e.rf32(OUT + 16)), P.v3(e.rf32(OUT, 3))) if ok else None


def walls(x, z):
    ix, iz = (
        int((float(x) - g_["x0"]) / g_["size"]),
        int((float(z) - g_["z0"]) / g_["size"]),
    )
    if (ix, iz) not in CELLS:
        p, k = wl(e, cell(e, g_, ix, iz))
        CELLS[ix, iz] = [
            struct.unpack("<7f", e.r(p + 28 * i, 28))[1:6] for i in range(k)
        ]
    return CELLS[ix, iz]


def rp(c):
    p = P.Probe()

    def v(o):
        return P.v3(e.rf32(c + o, 3))

    p.pa, p.na, p.pb, p.nb, p.dir = v(0xA4), v(0xB4), v(0xC4), v(0xD4), v(0x84)
    p.len, p.at, p.ilen = (P.f(e.rf32(c + o)) for o in (0xE4, 0xE8, 0xF4))
    p.kind = e.ru32(c + 0x60)
    p.use = e.r(c + 0x105, 1)[0]
    return p


worst.clear()
e.wf32(0x5948C8, 1 / 60)
dt = P.f(e.rf32(0x5948C8))
n_re = 0
for t in range(120):
    e.save()
    b = BS[t % 6]
    s = e.ru32(b + 0x2C)
    pw = e.ru32(b + 0x34)
    p0 = e.rf32(pw, 3)
    sh = rnd.choice((0.1, 1, 6))
    e.wf32(
        pw,
        p0[0] + rnd.uniform(-sh, sh),
        p0[1] + rnd.uniform(-0.2, 0.2),
        p0[2] + rnd.uniform(-sh, sh),
    )
    e.wf32(s + 0x5D0, rnd.uniform(-30, 30), 0, rnd.uniform(-30, 30))
    refresh(b)
    spd = rnd.choice((10.0, 40.0))
    ent = e.ru32(e.ru32(b + 0xC) + 4)
    e.wf32(ent + 0xD4, spd)
    x = read(b)
    C = e.ru32(b + 0x9C)
    PR = [rp(C + 0x10C * i) for i in range(14)]
    N0 = [P.v3(e.rf32(C + 0x10C * i + 0x74, 3)) for i in range(4)]
    exp = []
    nn = list(N0)
    for i, p in enumerate(PR):
        off = P.v3(e.rf32(C + 0x10C * i + 0x50, 3))
        go = i in (6, 7) and spd <= 25
        if i in (6, 7) and spd > 25:
            p.use = 0
        if i >= 10:
            go = not P.dot(x.m[1], nn[i - 10]) > P.f(0.92)
            p.use = p.use if go else 0
        if go and not p.use:
            P.probe_restart(x, p, off, ground)
        if p.use:
            r = P.contact_query(
                x, p, P.add(off, x.pos), P.sub(off, x.cg_world), ground, walls, dt
            )
            exp.append(r)
        else:
            exp.append(None)
        if i < 4:
            nn[i] = exp[-1][1]
    e.call(0x501E30, eax=b, stack=[e.f(float(dt))])
    for i, r in enumerate(exp):
        c = C + 0x10C * i
        assert bool(r) == bool(e.r(c + 0x105, 1)[0]), (t, i)
        if r:
            bump = e.rf32(c + 0xF0) if i < 4 else 0
            q = rp(c)
            n = e.rf32(c + 0x74, 3)
            gd = e.rf32(c + 0x94, 3)
            cmp("normal", r[1], n, 1)
            cmp("probe.pb", PR[i].pb, q.pb, 1)
            if i >= 4:
                cmp("ground", r[0], gd, 1)
    e.restore()
for k, v in worst.items():
    print(f"{k:20} worst relative error {v:.2e}")
print(
    "ground is a function of x,z only:",
    [
        ground((-896.4, y, 262.6)) and float(ground((-896.4, y, 262.6))[0])
        for y in (-500.0, -14.0, 500.0)
    ],
)
for q in (
    (-896.4, 262.6),
    (-921.95, 361.3),
    (-904.17, 209.35),
    (-1026.5, 487.0),
    (-804.74, -19.4),
    (0, 0),
    (-1700, 1300),
):
    r = ground((q[0], 0, q[1]))
    print(
        "GROUND",
        q,
        r and (float(r[0]), F(tuple(map(float, r[1])))),
        "walls in cell",
        len(walls(*q)),
    )
