#!/usr/bin/env python3
"""What the original does to wheels and steering wheels when a race stops: rust/crates/fr3-sim/tests/data/sim-modes_pause.json, read by tests/sim-modes_pause.rs.
  ~/.local/share/fr3-tools/venv/bin/python sim-modes_pause.py [OUT.json]
The race of the snapshot snap_race0. Every wheel of every car gets a number of turns; then 0x49ef30 (pause), 0x49f080 (it goes on), 0x4f8d90 and 0x4f8da0 (F7) run, and after each of them
0x4df0d0 poses the cars again, as the original does in every picture, also behind the menu. Written for each step: turns of the wheels, whether each shows WHEEL_MOVING, WHEEL_STATIC,
and the calls of 0x479210 (player, bits of the force), with one and with two players. Behind
that `skid`: speed, throttle, brake -> 0x5134d0, which says whether a skidding wheel may shake the pad."""

import json
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE + "/..", HERE]
from trace import Sim  # noqa: E402

ROOT = HERE + "/../../.."
OUT = ROOT + "/rust/crates/fr3-sim/tests/data/sim-modes_pause.json"
QUIET = (0x49C190, 0x49FC70, 0x475930, 0x475950, 0x4722C0, 0x4722E0, 0x472A90, 0x42F180, 0x498510, 0x40B010, 0x40B290)


def main():
    s = Sim(ROOT + "/artifacts/reference/snap_race0")
    e, u = s.e, s.e.ru32
    for a in QUIET:
        e.hook(a, lambda e: None)
    humans = [1]
    forces = []
    e.hook(0x49C5C0, lambda e: humans[0])
    e.hook(0x479210, lambda e: forces.append([e.reg("eax"), u(e.reg("esp") + 4)]) or 0, pop=4)
    cars = []
    a = u(u(u(0x8DB740 + 12) + 4))
    while a:
        cars.append((a, u(a + 4)))
        a = u(u(a + 4) + 4)
    cars.sort(key=lambda c: e.r(u(c[1] + 0x78), 1)[0])
    rng = random.Random(7)
    edges = [0.0, 200.0, -200.0, struct.unpack("<f", b"\x01\0\x48\x43")[0], struct.unpack("<f", b"\x01\0\x48\xc3")[0]]

    def shown():
        out = []
        for _, data in cars:
            for w in range(4):
                nodes = [u(u(data + at + 0x1C * w)) for at in (0x294, 0x298)]
                out.append([u(n + 8) & 1 if n else -1 for n in nodes])
        return out

    steps = []
    for players in (1, 2):
        humans[0] = players
        for name, function in (("drive", None), ("pause", 0x49EF30), ("resume", 0x49F080), ("freeze", 0x4F8D90), ("thaw", 0x4F8DA0)):
            rpm = [rng.choice([*edges, rng.uniform(-400, 400), rng.uniform(-2500, 2500)]) for _ in range(4 * len(cars))]
            forces.clear()
            if function:
                s.call(function, eax=0)
            for i, x in enumerate(rpm):
                body = u(u(cars[i // 4][1] + 0xC0))
                e.wf32(u(u(body + 0x9C) + 0x10C * (i % 4) + 0x100) + 0xC4, x)
            rpm = [u(u(u(u(u(c[1] + 0xC0)) + 0x9C) + 0x10C * w + 0x100) + 0xC4) for c in cars for w in range(4)]
            for car, _ in cars:
                s.call(0x4DF0D0, eax=car)
            steps.append(dict(step=name, humans=players, rpm=rpm, shown=shown(), forces=list(forces)))
    model = u(cars[0][1] + 0xC0)
    skid = []
    for speed in (0.0, 4.9999995, 5.0, 5.0000005, -4.9999995, -5.0, 60.0, float("nan")):
        for throttle, brake in ((0.0, 0.0), (0.24999999, 0.24999999), (0.25, 0.0), (0.0, 0.25), (1.0, 1.0)):
            e.wf32(cars[0][1] + 0xD4, speed)
            e.wf32(model + 0x30, throttle, brake)
            skid.append([u(cars[0][1] + 0xD4), *u(model + 0x30, 2), s.call(0x5134D0, eax=model).eax])
    with open(sys.argv[1] if len(sys.argv) > 1 else OUT, "w") as f:
        json.dump(dict(steps=steps, skid=skid), f, separators=(",", ":"))
    print([x[3] for x in skid])
    for x in steps:
        print(x["step"], x["humans"], [a for a, _ in x["shown"]], x["forces"])


if __name__ == "__main__":
    main()
