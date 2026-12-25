#!/usr/bin/env python3
"""Race each track in the original, photograph it, snapshot it, run the frame tracer and the scene dump, delete the snapshot.
render-world_live.py N OUTDIR TRACK[:seconds of full throttle][:car] ... [--keep TRACK]"""

import sys
import os
import subprocess
import shutil
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

H = os.path.dirname(os.path.abspath(__file__))

PY = os.path.expanduser("~/.local/share/fr3-tools/venv/bin/python")


def one(n, out, spec, keep):
    p = spec.split(":")
    t = p[0]
    sec = float(p[1]) if len(p) > 1 and p[1] else 6
    car = p[2] if len(p) > 2 else "COBRA"
    d = f"{out}/snap_{t}"
    with Game(n) as g:
        g.unlock_all()
        g.race(t, car=car, laps=2, ai=5)
        g.wait_go()
        g.handover()
        g.run()
        g.xdo("keydown", "Up")
        time.sleep(sec)
        g.xdo("keyup", "Up")
        g.shot(f"{out}/{t}.png")
        g.freeze()
        g.shot(f"{out}/{t}_frozen.png")
        g.snapshot(d)
    for s, o in (
        ("render-world_trace.py", [f"{out}/{t}.log", f"{out}/{t}.sum"]),
        ("render-world_scene.py", []),
    ):
        r = subprocess.run([PY, f"{H}/{s}", d, *o], capture_output=True, text=True)
        open(f"{out}/{t}.{'scene' if 'scene' in s else 'msg'}", "w").write(
            r.stdout + r.stderr[-1500:]
        )
        print(
            t,
            s,
            r.stdout[-300:] if "trace" in s else r.stdout[:600],
            r.stderr[-300:],
            flush=True,
        )
    if t not in keep:
        shutil.rmtree(d)


if __name__ == "__main__":
    a = sys.argv[1:]
    keep = a[a.index("--keep") + 1].split(",") if "--keep" in a else []
    a = a[: a.index("--keep")] if "--keep" in a else a
    os.makedirs(a[1], exist_ok=True)
    for s in a[2:]:
        try:
            one(int(a[0]), a[1], s, keep)
        except Exception as x:
            print("FAILED", s, repr(x), flush=True)
