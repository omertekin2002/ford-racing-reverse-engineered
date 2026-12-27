#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-track_update.rs: the whole car update 0x4dfe50 of every car, with everything that it calls, on states of running races.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-track_update.py SNAPSHOT OUT.bin [EPISODES] [SEED] [TICKS]
SNAPSHOT: a race before or at GO (navigate.py, or sim-core_races.py live). TICKS (default 420) are run first, with the throttle held. Then, in every episode, some ticks
later, cars get random values of what the update looks at: place on the line (often at the line itself), state of the race and of the car, control type, speed, boost,
flame, callback, shown or hidden. State "N before"; 0x4dfe50 for all cars in the order of their update list; state "N after"."""

import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from trace import Sim
from world_dump import Dump

LINE = 0x8F9E30
MODE_TICKS = {2: 0x4F40F0, 7: 0x4F3C40}  # RACING_BOOST, RACELINE


class Race:
    def __init__(s, snapshot, seed):
        s.sim = Sim(snapshot)
        s.e = s.sim.e
        s.rnd = random.Random(seed)
        u = s.e.ru32
        shape = s.sim.call(
            0x438810, eax=u(0x894DB4)
        ).eax  # as sim-effects_vectors.py: the lights that a car points to
        lights = (u(shape + 0x38), (s.e.r(shape + 0x17, 1)[0] & 0x3F) * 0x5C)
        s.dump = Dump(snapshot, extra=[lights])
        s.gf = u(0x5917B4)
        s.mode = u(s.gf + 0x30)
        track = u(LINE)
        s.n = u(track + 0x94)
        s.points, s.sides, s.us = u(track), u(track + 4), u(track + 0x24)

    def cars(s):
        u = s.e.ru32
        out = []
        a = u(u(u(0x8DB740 + 12) + 4))
        while a:
            out.append((a, u(a + 4)))
            a = u(u(a + 4) + 4)
        return out

    def wf(s, a, *x):
        s.e.w(a, struct.pack(f"<{len(x)}f", *x))

    def run(s, ticks):
        for _ in range(ticks):
            for c in [c for c in s.sim.cars() if s.sim._u(c[2] + 0x11C) == 5][:1]:
                s.sim.controls(c, throttle=1.0)
            s.sim.tick()

    def shuffle(s, car):
        """Random inputs for a car. -> what must be put back before the game goes on"""
        r = s.rnd
        v = car[1]
        keep = []

        def put(a, x):
            keep.append((a, s.e.ru32(a)))
            s.e.wu32(a, x & 0xFFFFFFFF)

        if r.random() < 0.7:
            k = r.choice([0, 1, s.n - 1, s.n - 2, r.randrange(s.n)])
            u0 = s.e.rf32(s.us + 4 * k)
            u = u0 + r.choice([0.0, r.random(), r.random()]) / s.n
            u = struct.unpack("<f", struct.pack("<f", min(u, 0.99999994)))[0]
            total = u + r.choice([-1, 0, 0, 1, 2])
            s.e.w(v + 0x12, struct.pack("<h", k))
            s.wf(v + 0x64, total, u, total, u)
            j = (k + r.choice([-1, 0, 0, 1, 1, 2, 9])) % s.n
            p, q = s.e.rf32(s.points + 16 * j, 3), s.e.rf32(s.sides + 16 * j, 3)
            d = r.choice([0.0, r.uniform(-8, 8), r.uniform(-60, 60)])
            s.wf(
                v + 0x44,
                *(x + d * y + r.uniform(-1, 1) for x, y in zip(p, q, strict=True)),
            )
            s.wf(v + 0x110, r.choice([total, total - 0.05, total - 1, 0.0, 1.0]))
        if r.random() < 0.3 and s.mode != 8:  # RELAY counts on the states of its pairs
            put(v + 0x1F4, r.choice([-2, -1, -1, 0, 0, 1]))
        if r.random() < 0.3:
            put(v + 0x11C, r.choice([1, 2, 4, 5, 6]))
        if r.random() < 0.4:
            s.wf(v + 0xD4, r.choice([0.0, 14.999, 15.0, r.uniform(0, 80)]))
        if r.random() < 0.6:
            s.wf(v + 0x1E4, r.choice([0.0, 0.004, r.random() * 3]))
            s.wf(v + 0x220, r.choice([0.0, 0.001, 0.99, 1.0, r.random()]))
        if s.mode in MODE_TICKS and r.random() < 0.6:
            put(v + 0xCC, MODE_TICKS[s.mode])
        if r.random() < 0.15:
            shown = s.e.ru32(v + 0xC4) + 0x70
            put(shown, s.e.ru32(shown) ^ 1)
        return keep


def main():
    snapshot, out = sys.argv[1:3]
    episodes, seed, ticks = (
        int(sys.argv[i]) if len(sys.argv) > i else x
        for i, x in ((3, 12), (4, 1), (5, 420))
    )
    s = Race(snapshot, seed)
    s.run(ticks)
    for n in range(episodes):
        s.run(s.rnd.randrange(1, 25))
        keep = []
        if n % 4:  # every fourth episode is what the game itself does
            if s.rnd.random() < 0.25:
                keep.append((s.gf + 0xC10, s.e.ru32(s.gf + 0xC10)))
                s.e.wu32(s.gf + 0xC10, s.rnd.choice([1, 6]))
            for car in s.cars():
                keep += s.shuffle(car)
        s.dump.state(f"{n} before", s.sim.rd)
        for car, _ in s.cars():
            s.sim.call(0x4DFE50, eax=car)
        s.dump.state(f"{n} after", s.sim.rd)
        for a, x in keep:
            s.e.wu32(a, x)
    s.dump.save(out)


if __name__ == "__main__":
    main()
