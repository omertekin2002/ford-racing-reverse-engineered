#!/usr/bin/env python3
"""Leaves: what 0x46d200 (thrown up by a wheel), 0x46d040 (their motion) and 0x46cc10 (falling boxes) do, checked against a float32 port."""

import sys
import os
import random

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from effects_port import F, Lcg32, S, SNAP, close, length
from effects_ring import cross, norm
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))


def throw(pos, vel, idx, rng):  # 0x46d200: ring entries idx .. idx+9
    s = length([F(q) for q in vel])
    if s <= 15:
        return []
    k = min(s + F(-14), F(8)) * F(0.699999988)
    n = norm(vel)
    w = (k * F(0.0666666701)) * F(1.70000005)
    up = [F(0), F(1), F(0)]
    side = cross(n, up)
    b = [q * k for q in n]
    o = []
    for i in range(10):
        if F(rng.i()) * F(3.05185094e-05) < F(0.1):
            w = ((F(rng.i()) * F(3.05185094e-05)) * F(0.5) + F(1.20000005)) * w
        u = [F(rng.i()) * F(3.05185094e-05) for _ in range(4)]
        t = [F(rng.i()) * F(3.05185094e-05) for _ in range(4)]
        v = [
            (((u[c] * F(2.79999995) + F(1.89999998)) * w) * up[c]) + b[c]
            for c in range(3)
        ]
        v = [(((t[c] * F(20) + F(-10)) * w) * side[c]) + v[c] for c in range(3)]
        o.append(dict(i=idx + i, pos=[F(q) for q in pos], vel=v, age=F(0)))
    return o


def leaf_step(p, dt):  # 0x46d040
    dt = F(dt)
    g = dt * F(-1.20000005)
    v = p["vel"]
    p["pos"] = [
        S(p["pos"][0] + (v[0] + F(0)) * dt),
        S(p["pos"][1] + (v[1] + g) * dt),
        S(p["pos"][2] + v[2] * dt),
    ]
    k = -dt * F(0.810000002)
    v[1] = S(v[1] + g)
    p["vel"] = [S(q * k + q) for q in v]
    p["age"] = S(p["age"] + dt)
    return p["age"] <= 4


R = random.Random(2)
e = Emu(SNAP, fpcw=0x1E7F)
e.save()
ok = n = 0
for _it in range(60):
    e.restore()
    sd = R.getrandbits(32)
    e.wu32(0x58F3D4, sd)
    rng = Lcg32(sd)
    a, b = e.alloc(16), e.alloc(16)
    pos = [R.uniform(-9, 9) for _ in range(3)]
    vel = [R.uniform(-20, 20), R.uniform(0, 5), R.uniform(-20, 20)]
    e.wf32(a, *pos, 1.0)
    e.wf32(b, *vel, 0.0)
    idx = R.randrange(100)
    e.wu32(0x89B2E8, idx)
    e.wu32(0x89B2E0, 0)
    e.call(0x46D200, eax=a, edx=b)
    L = throw(pos, vel, idx, rng)
    n += 1
    good = e.ru32(0x89B2E0) == len(L)
    for _t in range(20):
        e.call(0x46D040, stack=[e.f(1 / 60)])
        [leaf_step(p, 1 / 60) for p in L]
    ar = e.ru32(0x89B2C0)
    for p in L:
        w = e.rf32(ar + 64 * p["i"], 16)
        good &= all(
            close(p["pos"][c], w[c], 1e-5) and close(p["vel"][c], w[8 + c], 2e-5)
            for c in range(3)
        )
    ok += good
print("thrown leaves", ok, "/", n)
