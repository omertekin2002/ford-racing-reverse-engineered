#!/usr/bin/env python3
"""Test data for the ground queries of fr3-sim (tests/sim-collision_ground.rs).
venv python sim-collision_ground.py OUT.json TRACK=SNAPSHOT...    adds to OUT.json: the surface of every texture, queries with a kept cache, colours.
Numbers are f32 bit patterns."""

import json
import random
import struct
import sys
import os

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_walls as W
from emu import Emu



def bits(*v):
    return [struct.unpack("<I", struct.pack("<f", x))[0] for x in v]


def track(snapshot):
    e = Emu(snapshot, fpcw=0x1E7F)
    g = W.grid(e)
    out = {}
    ground = [(ix, iz) for iz in range(g["nz"]) for ix in range(g["nx"]) if (c := W.cell(e, g, ix, iz)) and e.ru32(c + 4) and e.ru32(c + 0x34)]
    a = e.call(0x4387E0, eax=e.call(0x45E5B0).eax).eax
    out["surfaces"] = list(e.ru32(0x8F2070, e.ru32(a + 0xF0)))
    out["default"] = e.ru32(0x8F2070 + 4 * 255)
    out_at, C = e.alloc(64), e.alloc(64)
    rnd = random.Random(7)
    out["queries"] = []
    for i in range(800):
        if i % 20 == 0:
            e.w(C, bytes(64))
            for _ in range(50):  # start on the mesh
                c = rnd.choice(ground)
                x, z = [g[o] + (c[j] + rnd.random()) * g["size"] for j, o in enumerate(("x0", "z0"))]
                e.wu32(C, e.ru32(0x58FD44), 0)
                if e.call(0x4676B0, stack=[e.f(x), 0, e.f(z), 0, out_at + 32, out_at + 16, out_at, C]).eax:
                    break
            e.w(C, bytes(64))
        else:
            x += rnd.uniform(-3, 3)
            z += rnd.uniform(-3, 3)
        e.wu32(C, e.ru32(0x58FD44))
        r = e.call(0x4676B0, stack=[e.f(x), 0, e.f(z), 0, out_at + 32, out_at + 16, out_at, C]).eax
        material = e.call(0x466ED0, eax=C).eax & 0xFFFFFFFF
        colour = e.call(0x466F20, eax=C).eax & 0xFFFFFFFF
        q = [e.f(x), e.f(z)] if r else [0, 0]
        assert [*e.ru32(C + 0x1C, 2)] == q or not r
        out["queries"].append([e.f(x), e.f(z), int(bool(r)), e.ru32(out_at + 16), *e.ru32(out_at, 3), material, colour])
    return out


if __name__ == "__main__":
    data = json.load(open(sys.argv[1])) if os.path.exists(sys.argv[1]) else {}
    for a in sys.argv[2:]:
        name, snapshot = a.split("=")
        data[name] = track(snapshot)
        t = data[name]
        print(name, sum(q[2] for q in t["queries"]), "hits", len({q[8] for q in t["queries"]}), "colours")
    json.dump(data, open(sys.argv[1], "w"), separators=(",", ":"))
