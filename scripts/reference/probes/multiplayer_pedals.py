#!/usr/bin/env python3
"""Pedals of a car of another computer: rust/crates/fr3-sim/tests/data/multiplayer_pedals.json, read by tests/multiplayer.rs.
  ~/.local/share/fr3-tools/venv/bin/python multiplayer_pedals.py [OUT.json]
0x4e0950 (steering), 0x4e0aa0 (throttle) and 0x4e0b50 (brake) turn the last report (car +0x160: brake, steering, throttle) and the one before (+0x16c) into what the model gets (+0x34, +0x44,
+0x30). Rows of bits: the last report, the one before, then steering, throttle, brake."""

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE + "/.."]
from trace import Sim  # noqa: E402

ROOT = HERE + "/../../.."
OUT = ROOT + "/rust/crates/fr3-sim/tests/data/multiplayer_pedals.json"


def main():
    s = Sim(ROOT + "/artifacts/reference/snap_race0")
    e, u = s.e, s.e.ru32
    car = u(u(u(0x8DB740 + 12) + 4))
    data = u(car + 4)
    model = u(data + 0xC0)
    rows = []
    values = (-1.5, -1.0, -0.3, -0.0, 0.0, 0.3, 1.0, 1.5)
    e.wf32(data + 0x158, 0.0, 0.0)
    for now in values:
        for before in values:
            e.wf32(data + 0x160, now, now, now, before, before, before)
            for f in (0x4E0950, 0x4E0AA0, 0x4E0B50):
                s.call(f, eax=car)
            rows.append([u(data + 0x160), u(data + 0x16C), u(model + 0x44), *u(model + 0x30, 2)])
            print(now, before, *(e.rf32(model + o) for o in (0x44, 0x30, 0x34)))
    with open(sys.argv[1] if len(sys.argv) > 1 else OUT, "w") as f:
        json.dump(rows, f, separators=(",", ":"))


if __name__ == "__main__":
    main()
