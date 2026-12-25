#!/usr/bin/env python3
"""Draft strength (0x511290, MODEL+0xe8) between two cars on snap_race0, with the ORIGINAL car-list sort (0x4dd2c0): distance / lateral table and the start-line case.
Usage: ~/.local/share/fr3-tools/venv/bin/python modes-special_draft.py"""

import importlib.util
import os
import struct

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("sp", H + "/modes-special_emu.py")
m = importlib.util.module_from_spec(sp)
sp.loader.exec_module(m)
r = m.R(6)
a = r.ais()[0]
P = r.player
z = r.e.alloc(64)


def strength(pp, tp, dx=0.0, state=0):
    """progress of player and target; every other car far behind"""
    for i, c in enumerate(x for x in r.cars if x not in (P, a)):
        r.wf(r.d(c) + 0x64, 0.1 + 0.01 * i, 0.1 + 0.01 * i)
    for c, p, l in ((P, pp, 0.0), (a, tp, dx)):
        r.wf(r.d(c) + 0x64, p, p % 1)
        r.wf(r.d(c) + 0x100, l, 0.0)
        r.w(r.d(c) + 0x1F4, state if c == a else 0)
    r.e.call(0x4DD2C0)
    r.flush()
    M = r.u(r.d(P) + 0xC0)
    r.e.call(0x511290, eax=0, edx=M, ebx=z, ecx=0)
    return (
        round(r.f(M + 0xE8), 5),
        [x for x in r.flush() if x[0] == "EVENT"],
        "places",
        r.b(r.d(P) + 0x1D8),
        r.b(r.d(a) + 0x1D8),
    )


r.init()
for g, dx in (
    (5, 0),
    (22.5, 0),
    (30, 0),
    (39.375, 0),
    (44.9, 0),
    (45.1, 0),
    (10, 1),
    (10, 1.5),
    (10, 1.99),
    (30, 1),
):
    print("gap", g, "dx", dx, strength(1.5, 1.5 + g / r.L, dx))
print("target state -2 (relay partner)", strength(1.5, 1.5 + 10 / r.L, 0, -2))
print("target one lap down but 10 m ahead on the road", strength(1.5, 0.5 + 10 / r.L))
print("target one lap up, 10 m ahead on the road", strength(1.5, 2.5 + 10 / r.L))
print("line between them: player u .998, target u .002", strength(1.998, 2.002))
print("both past the line", strength(2.0005, 2.004))
