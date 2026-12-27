#!/usr/bin/env python3
"""Photographs and pool statistics of the effects in the running original.  effects_live.py N OUTDIR [smoke] [boost] [snow] [dirt]"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

N, OUT = int(sys.argv[1]), sys.argv[2]
os.makedirs(OUT, exist_ok=True)
JOB = sys.argv[3:] or ["smoke", "boost", "snow", "dirt"]


def wheels(g, c):  # smoke amount and active emitters per wheel of a car
    fx = g._u(c[2] + 0x280)
    o = []  # c = navigate car tuple (model, phys, car data, state)
    for i in range(4):
        q = fx + 0x3C * i
        o.append(
            (
                round(g._f(q + 8), 3),
                [
                    n
                    for n, k in zip(
                        (
                            "GRASS",
                            "SAND",
                            "SAND_LOW",
                            "MUD",
                            "MUD_LOW",
                            "STREAM",
                            "RUBBER",
                            "SNOW",
                            "SNOW_LOW",
                        ),
                        range(0x18, 0x3C, 4),
                        strict=False,
                    )
                    if g._u(g._u(q + k))
                ],
                g._u(q),
            )
        )
    return o


def go(g, track, **k):
    g.race(track, laps=2, ai=1, **k)
    g.wait_go()
    g.scripted(True, draw=True)
    g.freeze()
    return g.cars()[0]


with Game(N) as g:
    g.unlock_all()
    first = True

    def shot(n):
        g.shot(f"{OUT}/{n}.png")

    if "smoke" in JOB or "boost" in JOB:
        c = go(g, "JAPBF", car="COBRA")
        print("car", c)

        def rep(t):
            print(
                t,
                "pool free",
                g._u(0x89C4A0),
                "skid strips",
                g._u(0x8B09A4),
                g.state(c) if t == "start" else "",
            )
            try:
                print("   ", wheels(g, c))
            except Exception as x:
                print("   ?", repr(x))

        rep("start")
        if "smoke" in JOB:
            g.controls(c, 1.0)
            for k in range(5):
                g.step(12)
                rep(f"launch{k}")
                shot(f"launch{k}")
            g.step(200)
            g.controls(c, 0, 0, 1.0, 0.8)
            for k in range(5):
                g.step(10)
                rep(f"hand{k}")
                shot(f"hand{k}")
            g.controls(c, 0, 1.0)
            for k in range(2):
                g.step(15)
                rep(f"brake{k}")
                shot(f"brake{k}")
        if "boost" in JOB:
            g.controls(c, 1.0)
            g.step(150)
            cd = c[2]
            shot("boost_off")
            for _k in range(20):
                g.wf(cd + 0x220, 1.0)
                g.step(1)
            shot("boost_on")
            print("flame", g._f(cd + 0x220))
            rep("boost")
            for _k in range(2):
                g.wf(cd + 0x220, 0.5)
                g.step(1)
            shot("boost_half")
    if "snow" in JOB:
        g.scripted(False)
        c = go(g, "ALASBF", car="COBRA")
        print("density", g._f(0x894E30), "flakes", g._u(g._u(0x89B240) + 0x18))
        shot("snow0")
        g.controls(c, 1.0)
        g.step(200)
        shot("snow1")
        print(wheels(g, c))
