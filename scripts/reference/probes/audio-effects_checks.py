#!/usr/bin/env python3
"""Live checks of the sound state machine, with the sound device of audio-effects_live.py (run its `setup` once).
  audio-effects_checks.py N SNAPDIR [TRACK CAR]        SNAPDIR '-': only part 3
1 race, 60 ticks at full throttle: snapshot for audio-effects_model.py, channel list. 2 the race is ended: volume mode, channel states on the results screens, with the EXIT question open and after NO.
3 split screen race: engine and tyre channels of both listeners (balance applied twice for the second)."""

import sys
import os
import collections
import importlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import UISTATE

L = importlib.import_module("audio-effects_live")


def census(g, t):
    c = collections.Counter((x[3], x[1]) for x in L.channels(g))
    print(
        t,
        "race state",
        g.race_state,
        "module",
        hex(g.module),
        "volume mode",
        g._u(0x8F91C0),
        "(volume type, state): count",
        dict(sorted(c.items())),
        flush=True,
    )


def voices(g):
    return (
        g.get(0x8D1478, "u32", g._u(0x8D1418))
        if g._u(0x8D1418) > 1
        else [g._u(0x8D1478)]
    )


n, snap, *a = sys.argv[1:]
track, car = (a + ["JAPAF", "COBRA"])[:2] if a else ("JAPAF", "COBRA")
with L.Pulse() as p, L.SoundGame(int(n), p) as g:
    g.unlock_all()
    if snap != "-":
        g.race(track, car=car, ai=5)
        g.drawing(False)
        g.keyboard(False)
        g.wait_go(400)
        c = g.cars()[0]
        for _ in range(60):
            g.controls(c, 1.0)
            g.step(1)
        print("snapshot", g.snapshot(snap), "bytes", flush=True)
        census(g, "racing")
        for x in L.channels(g):
            print("  ", *x)
        try:
            g.keyboard()
            g.run()
            g.call(0x49F120)
            g.wait(lambda: g.stage == 0x18 and g.ui == 4, 60, "results")
            g.passes(60)
            census(g, "after END RACE")
            g.w32(0x5917D8, 0x38)
            g.w32(UISTATE, 2)
            g.wait(lambda: g.module == 0x38 and g.ui == 4, 30, "race end")
            g.passes(90)
            census(g, "RACE_END page")

            def box():
                return g.call(0x4B8770)[0] != 0

            g.key("Return")
            g.wait(box, 10, "question")
            g.passes(30)
            census(g, "EXIT question open")
            g.key("Return")
            g.wait(lambda: not box(), 10, "closed")
            g.passes(30)
            census(g, "after NO")
        except TimeoutError as x:
            print("results part:", x, g.where())
    g.leave_race()
    g.race(track, car=car, p2=car, ai=0, flow=3)
    g.drawing(False)
    g.keyboard(False)
    g.wait_go(400)
    cs = g.cars()
    for _ in range(40):
        [g.controls(q, 1.0) for q in cs]
        g.step(1)
    census(g, "split screen")
    for i, v in enumerate(voices(g)):
        for t in range(1, 10):
            q = [g._u(v + 0xE8 + 8 * t + 4 * k) for k in (0, 1)]
            if all(q):
                x = [g._f(z + 0x7C) for z in q]
                print(
                    f"  car {i} engine type {t}: volume for listener 1, 2 =",
                    *x,
                    "ratio",
                    x[1] / x[0] if x[0] else None,
                )
        for t in range(1, 15):
            q = [g._u(v + 0x138 + 8 * t + 4 * k) for k in (0, 1)]
            if all(q):
                x = [g._f(z + 0x7C) for z in q]
                (any(x) and print(f"  car {i} tyre type {t}:", *x))
    g.drawing()
    g.keyboard()
