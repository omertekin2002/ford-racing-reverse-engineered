#!/usr/bin/env python3
"""Live original: drive the player's car into a resting track prop, follow the prop, then leave it and watch the 5 s upkeep (4d9de0).  collision_live_props.py N [TRACK]"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

with Game(int(sys.argv[1])) as g:
    g.race(sys.argv[2] if len(sys.argv) > 2 else "FLORB", car="COBRA", laps=2, ai=1)
    g.wait_go()
    g.scripted()
    c = next(x for x in g.cars() if g._u(x[2] + 0x11C) == 5)
    n = g._u(0x8DB7A0 + 4 * 3)
    e = g.call(g._u(g._u(n) * 0x68 + 0x8DCA20), eax=n, edx=0x10)[0]
    d = g._u(e + 4)
    V = lambda a: g._f(a, 3)
    q = V(d + 0x44)
    lap = g._f(d + 0x68)
    body = c[1]
    st = g._u(body + 0x2C)
    g.place(c, lap - 0.002, 0.0, 25.0)
    [g.step(1) for _ in range(3)]

    def drop(
        dist, speed
    ):  # put the car `dist` m from the prop (along world x), moving at it
        p = V(st + 0x580)
        fx = [1.0, 0.0, 0.0]
        R = [[0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]]
        for i in range(3):
            g.wf(st + 16 * i, *R[i])
        g.wf(st + 0x580, q[0] - dist, q[1], q[2])
        g.wf(st + 0x5D0, speed, 0.0, 0.0)
        g.wf(st + 0x4E0, 0.0, 0.0, 0.0)

    drop(6.0, 20.0)
    t = 0.0
    last = None
    print("prop at", q, "lap", lap, "timer", g._f(d + 0xAC), "tick", g._f(0x8E3550))
    for k in range(900):
        g.controls(c)
        g.step(1)
        t += g._f(0x8E3550)
        b = g._u(d + 0x78)
        fl = g._u(d + 0xA8)
        vis = g._u(g._u(d + 0x120) + 0x70) & 1
        s = (bool(b), fl, vis)
        pos = V(d + 0x44)
        cp = V(st + 0x580)
        far = sum((a - b_) ** 2 for a, b_ in zip(cp, pos)) ** 0.5
        if s != last or k < 40 and k % 4 == 0 or k % 60 == 0:
            print(
                f"t {t:6.3f} awake {bool(b)} flags {fl:#x} drawn {vis} timer {g._f(d + 0xAC):.3f} pos",
                *(f"{x:.3f}" for x in pos),
                "priority",
                f"{g._f(b + 0x18):.4g}" if b else "-",
                f"vel {V(g._u(b + 0x30))}" if b else "",
                f"car {far:.1f} m, speed {g._f(c[2] + 0xD4):.2f}",
                flush=True,
            )
        last = s
        if k == 520:
            g.place(c, lap + 0.1, 0.0, 0.0)
            print("car taken away")
