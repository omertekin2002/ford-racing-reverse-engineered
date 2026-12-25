#!/usr/bin/env python3
"""Drives one car with the ORIGINAL physics code, offline, on an infinite flat plane (y = 0, normal +y, one surface type): the whole
substep 0x4fd070 -> 0x4fd5e0 -> 0x50c910 in the emulator, ground query 0x4676b0 replaced by the plane, no other bodies or walls.
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/car-tyres-suspension_sim.py CAR(0..5) SCENARIO [TICK dt, default 0.0166] [SURFACE id]
scenarios: settle launch corner slalom brake drop handbrake prewarm (0x4f9eb0: 150 rounds, T = 1/30, S = 1/50, neutral, from 0.5 m)      prints a TSV; import sim() for more"""

import sys
import os
import math

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib

M = importlib.import_module("car-tyres-suspension_model")


def sim(
    ci,
    controls,
    n,
    dt=0.0166,
    surf=18,
    y0=0.0,
    speed=0.0,
    out=None,
    every=10,
    ground=lambda x, z: 0.0,
    sub=1,
    S=None,
    state=3,
    gear=1,
):
    """controls(i, t) -> (throttle, brake, handbrake, steer) before tick i; out(c, i) collects; sub = physics substeps per tick"""
    e = M.V.E()
    c = M.Car(e, ci)
    T = M.S(dt)
    S = S or M.S(dt / sub)
    e.wu32(
        e.ru32(0x5917B4) + 0xC10, state
    )  # shipped: 0.0166 and one substep (60 Hz display), 0.0083 (120 Hz and more)
    for a, v in ((0x5948C8, S), (0x5948D0, M.S(1 / S)), (0x8E3550, T), (0x594A7C, T)):
        e.wf32(a, v)
    for a, pop in (
        (0x498280, 0),
        (0x512D80, 0),
        (0x5133E0, 0),
        (0x503830, 4),
        (0x504FF0, 4),
        (0x5082E0, 0),
        (0x52D970, 0),
    ):
        e.hook(a, lambda e: None, pop=pop)

    def gq(e):
        sp = e.reg("esp")
        x, y, z = (e.rf32(sp + 4 + 4 * k) for k in range(3))
        py, pn = e.ru32(sp + 24), e.ru32(sp + 28)
        e.wf32(py, ground(x, z))
        e.wf32(pn, 0.0, 1.0, 0.0, 0.0)
        return 1

    e.hook(0x4676B0, gq, pop=0x20)
    e.hook(0x466ED0, lambda e: 0xFFFFFFFF)

    def none(e):
        e.wu32(e.ru32(e.reg("esp") + 12), 0)
        return 0

    e.hook(0x45E560, none, pop=0xC)
    lst = e.ru32(0x594AF0)  # keep only this car in the model list and the body lists
    e.wu32(lst + 0x10, c.m - 0x20)
    e.wu32(c.m - 0x20 + 0x10, 0)
    for k in range(10):
        head = e.ru32(0x8ECF40 + 4 * k)
        q = e.ru32(head + 0x10)
        while q and q != c.ph - 0x20:
            q = e.ru32(q + 0x10)
        e.wu32(head + 0x10, q)
        if q:
            e.wu32(q + 0x10, 0)
    for s in range(5):  # matrix, position and velocities of the five integrator stages
        e.wf32(c.b + 0x40 * s, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0)
        e.wf32(c.b + 0x580 + 16 * s, 0, y0, 0, 0)
        e.wf32(c.b + 0x5D0 + 16 * s, 0, 0, speed, 0)
        for o in (0x440, 0x490, 0x4E0, 0x530, 0x620):
            e.wf32(c.b + o + 16 * s, 0, 0, 0, 0)
    e.w(c.b + 0x140, bytes(0x140))
    e.wf32(c.ph + 0x4C, 0, 0, 0, 0)
    e.wf32(c.ph + 0x5C, 0.85, 1.5, 1.25, 0)
    e.call(0x4FF910, eax=c.ph, edx=0, ebx=0, ecx=c.b)
    e.call(0x50B8D0, eax=c.m)
    for i, p in enumerate(c.p):
        e.wf32(p + 0xE8, -1.0)
        e.wf32(p + 0xEC, 0.0)
        e.wf32(p + 0xF0, 0.0)
        e.w(p + 0x106, bytes([surf]))
        e.w(p + 0x105, b"\1")
        e.w(p + 0xFC, b"\0")
        if i < 4:
            W = c.W[i]
            L = c.g(W + 0x44)
            for s in range(5):
                e.wf32(p + 4 + 16 * s, 0.0)
                [e.wf32(W + o + 4 * s, 0.0) for o in (0xF0, 0x104, 0x118, 0x12C)]
                e.wf32(W + 0x140 + 4 * s, M.S(L - M.ax(c, i, 0x9C)))
            for o in (0x80, 0x90, 0x98, 0xC4, 0xC8, 0xCC, 0xD0, 0xB0, 0xB4):
                e.wf32(W + o, 0.0)
            if c.kind == 1:
                e.wf32(W + 0xB0, float(c.g(c.ty[i] + 0x18)))
    e.wf32(c.st + 0x234, abs(speed))
    e.wf32(c.m + 0xCC, 0.0)
    e.w(c.m + 0x11, bytes([gear]))
    if speed:
        q = e.alloc(16)
        e.wf32(q, 0, 0, speed, 0)
        e.call(0x50C270, eax=c.m, edx=q)
    rows = []
    for i in range(n):
        thr, brk, hb, st = controls(i, i * T)
        e.wu32(
            c.m + 4,
            (e.ru32(c.m + 4) & ~0x38)
            | (8 if thr else 0)
            | (16 if brk else 0)
            | (0x20 if hb else 0),
        )
        e.wf32(c.m + 0x14, thr, brk)
        e.wf32(c.m + 0x44, st)
        if not thr:
            e.wf32(c.m + 0x20, 0.0)
        if not brk:
            e.wf32(c.m + 0x24, 0.0)
        if c.kind == 1:
            e.wf32(c.m + 0x28, thr, brk)
        for k in range(sub):
            [
                e.call(fn, eax=k, edx=0, ebx=0, ecx=0)
                for fn in (0x4FD070, 0x4FD5E0, 0x50C910)
            ]
        if i % every == every - 1 or i == 0:
            rows.append((out or row)(c, i, (i + 1) * T))
    return rows


HEAD = "t x y z vx vy vz wx wy wz yaw pitch roll speed gear rpm steer | rpmFL rpmFR rpmRL rpmRR | yFL yFR yRL yRR | springFL FR RL RR | slipFL FR RL RR".replace(
    "|", ""
)


def row(c, i, t):
    e, g = c.e, c.g
    B = c.M(c.b)

    def f3(a):
        return [float(x) for x in c.v(a)]

    return [
        t,
        *f3(c.b + 0x580),
        *f3(c.b + 0x5D0),
        *f3(c.b + 0x530),
        math.atan2(B[2][0], B[2][2]),
        math.asin(B[2][1]),
        math.asin(B[0][1]),
        g(c.st + 0x234),
        e.r(c.m + 0x11, 1)[0],
        g(c.m + 0x8C),
        g(c.m + 0xCC),
        *[g(W + 0xC4) for W in c.W],
        *[g(p + 4) for p in c.p[:4]],
        *[g(W + 0xF0) for W in c.W],
        *[g(W + 0xD8) for W in c.W],
    ]


SC = dict(
    prewarm=(
        lambda i, t: (0, 0, 0, 0),
        dict(n=150, y0=0.5, dt=1 / 30, S=M.S(1 / 50), state=2, gear=0, every=150),
    ),
    settle=(lambda i, t: (0, 0, 0, 0), dict(n=120, y0=0.05)),
    drop=(lambda i, t: (0, 0, 0, 0), dict(n=120, y0=1.0)),
    launch=(lambda i, t: (1.0, 0, 0, 0), dict(n=600, every=30)),
    corner=(
        lambda i, t: (1.0, 0, 0, 0.3 if t > 1 else 0),
        dict(n=300, speed=25.0, every=15),
    ),
    slalom=(
        lambda i, t: (1.0, 0, 0, math.copysign(1, math.sin(t * 3))),
        dict(n=300, speed=30.0, every=15),
    ),
    brake=(lambda i, t: (0, 1.0, 0, 0), dict(n=300, speed=40.0, every=15)),
    handbrake=(lambda i, t: (0, 0, 1.0, 1.0), dict(n=240, speed=25.0, every=12)),
)
if __name__ == "__main__":
    a = sys.argv[1:]
    ctl, kw = SC[a[1]]
    kw = dict(kw)
    dt = float(a[2]) if len(a) > 2 else 0.0166
    if len(a) > 3:
        kw["surf"] = int(a[3])
    print("\t".join(HEAD.split()))
    for r in sim(int(a[0]), ctl, **{"dt": dt, **kw}):
        print("\t".join("%.5g" % float(x) for x in r))
