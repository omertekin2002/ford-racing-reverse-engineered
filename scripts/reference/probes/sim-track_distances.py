#!/usr/bin/env python3
"""Metres from one car forward to another and metres between them: rust/crates/fr3-sim/tests/data/sim-track_distances.json, read by tests/sim-track.rs.
  ~/.local/share/fr3-tools/venv/bin/python sim-track_distances.py [OUT.json [SEED]]
0x4e8b10 and 0x4e8a70 on two cars of snap_race0 with progress of their own, among it a whole number of laps between them, and a hair more or less: then the metres are a lap only
as a f32. Written: bits of the lap's length and rows of bits: progress of both, metres forward, metres between."""

import json
import os
import random
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [HERE + "/.."]
from trace import Sim  # noqa: E402

ROOT = HERE + "/../../.."
OUT = ROOT + "/rust/crates/fr3-sim/tests/data/sim-track_distances.json"


def main():
    s = Sim(ROOT + "/artifacts/reference/snap_race0")
    e, u = s.e, s.e.ru32
    a = u(u(u(0x8DB740 + 12) + 4))
    b = u(u(a + 4) + 4)
    rng = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 11)
    pairs = [(rng.uniform(-1, 4), rng.uniform(-1, 4)) for _ in range(60)]
    for laps in (-2.0, -1.0, 0.0, 1.0, 2.0, 3.0):
        for k in (0, 2**-24, 2**-26, 2**-30, 2**-40, 2**-60):
            pairs += [(k, laps), (-k, laps), (laps, k), (laps, -k)]
    rows = []
    for x, y in pairs:
        e.wf32(u(a + 4) + 0x64, x)
        e.wf32(u(b + 4) + 0x64, y)
        row = [u(u(a + 4) + 0x64), u(u(b + 4) + 0x64)]
        for f in (0x4E8B10, 0x4E8A70):
            row.append(struct.unpack("<I", struct.pack("<f", s.call(f, eax=a, edx=b).st0))[0])
        rows.append(row)
    with open(sys.argv[1] if len(sys.argv) > 1 else OUT, "w") as f:
        json.dump(dict(length=u(u(0x8F9E30) + 0x48), rows=rows), f, separators=(",", ":"))
    print(len(rows))


if __name__ == "__main__":
    main()
