#!/usr/bin/env python3
"""Live: standing on the start line, photograph the same view with the director's depth-of-field flag (+0x44) and heat-haze flag (+0x48) off, on, off.  render-world_dof.py N OUTDIR [TRACK]"""

import sys
import os
import time

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
from navigate import Game

n, out, t = int(sys.argv[1]), sys.argv[2], (sys.argv[3:] or ["DESA"])[0]
os.makedirs(out, exist_ok=True)
with Game(n) as g:
    g.race(t, car="COBRA", laps=2, ai=1)
    g.wait_go()
    g.handover()
    g.freeze()
    g.drawing(True)
    u = g._u
    D = u(u(u(u(0x592278) + 4)) + 4)
    try:
        import numpy as np
        from PIL import Image
    except ImportError:
        np = None

    def shot(name, dof, haze):
        g.w32(D + 0x44, dof)
        g.w32(D + 0x48, haze)
        g.step(3)
        time.sleep(1.5)
        g.shot(f"{out}/{name}.png")
        print(
            name,
            "dof",
            u(D + 0x44),
            "haze",
            u(D + 0x48),
            "enabled bits",
            u(0x58FB40),
            "allowed",
            u(0x58FB44),
            "time",
            g._f(0x5917C4),
            flush=True,
        )

    for a in (
        ("off1", 0, 0),
        ("dof1", 1, 0),
        ("haze1", 0, 1),
        ("off2", 0, 0),
        ("dof2", 1, 0),
    ):
        shot(*a)
