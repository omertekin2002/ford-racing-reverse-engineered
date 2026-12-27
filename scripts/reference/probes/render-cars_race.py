#!/usr/bin/env python3
"""Draw calls of the ORIGINAL for the cars of a race that has gone on for some ticks, with the state of the race: tests that the simulation of the port hands
its renderer what the original's own hands over.

  venv/bin/python render-cars_race.py SNAPSHOT OUT TICKS [SCRIPT]
SNAPSHOT: a race between two ticks (navigate.py). TICKS: comma list; SCRIPT: controls of the player as in trace.py. For each of the ticks OUT-<tick>.txt as
render-cars_draws.py writes it, and one OUT.bin (world_dump.py) with a state for each: that after the picture, which has moved the lights of the cars (0x514ac0)."""

import importlib.util
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from trace import Sim, script
from world_dump import Dump

H = os.path.dirname(os.path.abspath(__file__))
s = importlib.util.spec_from_file_location("render_cars_draws", H + "/render-cars_draws.py")
cars = importlib.util.module_from_spec(s)
s.loader.exec_module(cars)
BLOCK = 0x10000


def carry_over(sim, e, regions):
    """The memory of the emulator that has run the ticks into that which draws."""
    for start, size, _ in regions:
        if start >= 0x20000000:
            continue
        for a in range(start, start + size, BLOCK):
            n = min(BLOCK, start + size - a)
            new = sim.rd(a, n)
            if new != e.r(a, n):
                e.w(a, new)


def main():
    snap, out, ticks, *more = sys.argv[1:]
    controls = script(more[0] if more else "")
    regions = json.load(open(snap + "/index.json"))
    sim, dump = Sim(snap), Dump(snap)
    human = next(c for c in sim.cars() if sim._u(c[2] + 0x11C) == 5)
    done = 0
    for tick in map(int, ticks.split(",")):
        while done < tick:
            sim.controls(human, **controls(done))
            sim.tick()
            done += 1
        t = cars.trace.Tracer(snap, None)
        e = t.e
        carry_over(sim, e, regions)
        e.wu32(0x81F608, 0)
        cars.name_textures(t)
        e.hook(0x4DCA60, lambda e: 0)
        lines, drawn = cars.frame(t, dict(t.state))
        dump.state(str(tick), e.r)
        open(f"{out}-{tick}.txt", "w").write("\n".join(lines + drawn) + "\n")
        print(f"{out}-{tick}", len(drawn), "draws and lamps", flush=True)
    dump.save(f"{out}.bin")


if __name__ == "__main__":
    main()
