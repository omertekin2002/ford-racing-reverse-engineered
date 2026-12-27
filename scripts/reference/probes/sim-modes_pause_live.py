#!/usr/bin/env python3
"""The wheels of a running race before, behind and after the pause menu (0x4dc84d).
  sim-modes_pause_live.py N DIR [TRACK [CAR]]
Prints the flag 0x5921d8, the stage and, for each wheel, its rpm and whether it shows WHEEL_MOVING and WHEEL_STATIC; DIR/drive.png and pause.png are the pictures."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from navigate import Game  # noqa: E402


def wheels(g):
    u, out = g._u, []
    for _, _, car, _ in g.cars():
        points = u(u(u(car + 0xC0)) + 0x9C)
        for w in range(4):
            nodes = [u(u(car + at + 0x1C * w)) for at in (0x294, 0x298)]
            out.append((round(g._f(u(points + 0x10C * w + 0x100) + 0xC4)), *[u(n + 8) & 1 for n in nodes]))
    return out


def main():
    n, out, track, car = (sys.argv[1:] + ["ENGAF", "COBRA"][len(sys.argv) - 3 :])[:4]
    with Game(int(n)) as g:
        g.unlock_all()
        g.race(track, car=car, mode="RACING", laps=2, ai=5, difficulty=2)
        g.wait_go()
        g.freeze()
        g.scripted(True)
        g.controls(g.cars()[0], 1.0, 0, 0, 0.0)
        g.step(240)
        g.scripted(False)
        g.keyboard(False)
        g.every_step_draws()
        g.step(3)
        g.presented(out + "/drive.png")
        print("drive ", g._u(0x5921D8), g.stage, wheels(g), flush=True)
        g.call(0x49EF30, eax=0)
        g.step(4)
        g.presented(out + "/pause.png")
        print("pause ", g._u(0x5921D8), g.stage, wheels(g), flush=True)
        g.call(0x49F000)
        g.step(2)
        print("resume", g._u(0x5921D8), g.stage, wheels(g), flush=True)


if __name__ == "__main__":
    main()
