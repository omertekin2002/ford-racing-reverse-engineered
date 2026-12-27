#!/usr/bin/env python3
"""Live checks: FPU mode, particle share in split screen, textures bound to the particle slots, falling-leaf boxes, the pause gate of the boost blur.
effects_live2.py N OUTDIR [split] [leaves] [slots] [blur]"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

N, OUT = int(sys.argv[1]), sys.argv[2]
os.makedirs(OUT, exist_ok=True)
JOB = sys.argv[3:] or ["blur", "split", "leaves", "slots"]


def step(g, n):
    [g.step(1) for _ in range(n)]


with Game(N) as g:
    g.unlock_all()
    if "blur" in JOB:
        g.race("JAPBF", laps=2, ai=1)
        g.wait_go()
        g.scripted(True, draw=True)
        c = g.cars()[0]
        print("fpcw %#x" % g.fpcw, "share", g._f(0x58FEF0), "free", g._u(0x89C4A0))
        g.controls(c, 1.0)
        g.step(90)
        ses = g._u(g._u(0x592278) + 4)
        cd = c[2]
        print(
            "T %.7g" % g._f(0x8E3550),
            "camera modes (view +254 -> +ac)",
            [g._u(g._u(g._u(0x8F3600 + 0x254) + 4) + 0xAC)],
        )
        for name, f, p in (
            ("off", 0, 0),
            ("full", 1, 0),
            ("paused", 1, 1),
            ("half", 0.5, 0),
        ):
            for _k in range(4):
                g.wf(cd + 0x220, f)
                g.w32(ses + 0x50, p)
                g.step(1)
            print(
                name,
                "F",
                f,
                "session +50",
                p,
                "copy valid",
                g._u(0x58FCB4),
                "frames drawn index",
                g._u(0x58FCC4),
                "blur vertices of the last pass",
                g._u(0x58FCC8),
                "time",
                g._f(0x594B70),
            )
            g.shot(f"{OUT}/blur_{name}.png")
            g.w32(0x58FCC8, 0)
        g.w32(ses + 0x50, 0)
    if "split" in JOB:
        g.race("JAPBF", p2="COBRA", ai=0, flow=3)
        print("split screen: share", g._f(0x58FEF0))
    if "leaves" in JOB:
        g.race("ENGAF", laps=2, ai=1)
        print("share", g._f(0x58FEF0), "boxes", g._u(0x590680))
        for i in range(g._u(0x590680)):
            b = 0x89B2F0 + 128 * i
            print(
                "  c",
                [round(x, 3) for x in g._f(b + 0x10, 3)],
                "X",
                [round(x, 3) for x in g._f(b + 0x20, 3)],
                "Y",
                [round(x, 3) for x in g._f(b + 0x30, 3)],
                "Z",
                [round(x, 3) for x in g._f(b + 0x40, 3)],
            )
    if "slots" in JOB:
        for t in ("JUNGC", "PACAF", "JAPBF", "ALASBF"):
            g.race(t, laps=2, ai=1)
            tex = {
                g.rd(0x8989A0 + 0x44 * i, 0x40).split(b"\0")[0].decode()[13:]: g._u(
                    0x8989A0 + 0x44 * i + 0x40
                )
                for i in range(g._u(0x58FEE4))
            }
            print(
                t,
                {
                    k: "missing: track SMOKEANDDUST"
                    if k != "DUST" and v == tex["DUST"]
                    else hex(v)
                    for k, v in tex.items()
                },
            )
