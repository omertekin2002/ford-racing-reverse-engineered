#!/usr/bin/env python3
"""Test data for the ground mesh and walls of fr3-sim (tests/sim-collision_ground.rs).
venv python sim-collision_ground.py OUT.json TRACK=SNAPSHOT...    grid, a digest of every cell, the surface of every texture, queries with a kept cache, colours.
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


def fnv(data, h=0xCBF29CE484222325):
    for b in data:
        h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return h


def track(snapshot):
    e = Emu(snapshot, fpcw=0x1E7F)
    g = W.grid(e)
    out = dict(nx=g["nx"], nz=g["nz"], grid=bits(g["size"], g["x0"], g["z0"]), cells=[])
    ground = []
    for iz in range(g["nz"]):
        for ix in range(g["nx"]):
            c = W.cell(e, g, ix, iz)
            if not c or not e.ru32(c + 4):
                continue
            p, n = W.walls(e, c)
            t = e.ru32(c + 0x34)
            d = b""
            parts = triangles = 0
            if t:
                ground.append((ix, iz))
                parts, arr = e.ru32(t + 4), e.ru32(t + 0x10)
                nodes, tris = e.ru32(t + 0x18), e.ru32(t + 0x14)
                first = {}
                for i in range(parts):
                    part, vp, _, sp = e.ru32(arr + 16 * i, 4)
                    nv, ns = struct.unpack("<2H", e.r(part + 4, 4))
                    d += e.r(part + 2, 2) + e.r(vp, 12 * nv)
                    for _ in range(ns):
                        k = struct.unpack("<H", e.r(sp, 2))[0]
                        first[sp + 2] = 0
                        d += e.r(sp + 2, 2 * k)
                        sp += 2 + 2 * k
                # the tree in the order of a walk: number of triangles, then the vertices of each
                todo = [t + 0x2C]
                while todo:
                    a = todo.pop()
                    k, f, *ch = struct.unpack("<2H4H", e.r(a, 12))
                    d += struct.pack("<H", k)
                    triangles += k
                    for i in range(k):
                        part, at, strip = struct.unpack("<BB2xI", e.r(tris + 8 * (f + i), 8))
                        d += bytes([part]) + e.r(strip + 2 * at, 6)
                    todo += [nodes + 12 * x for x in ch if x != 0xFFFF][::-1]
            out["cells"].append([ix, iz, n, fnv(e.r(p, 28 * n)) if n else 0, parts, triangles, fnv(d)])
    a = e.call(0x4387E0, eax=e.call(0x45E5B0).eax).eax
    out["surfaces"] = list(e.ru32(0x8F2070, e.ru32(a + 0xF0)))
    out["default"] = e.ru32(0x8F2070 + 4 * 255)
    # wall material of each kind that occurs
    kind = {}
    for iz in range(g["nz"]):
        for ix in range(g["nx"]):
            p, n = W.walls(e, W.cell(e, g, ix, iz))
            for i in range(n):
                k = e.ru32(p + 28 * i)
                if k >> 16 not in kind:
                    kind[k >> 16] = e.call(0x465300, eax=p + 28 * i).eax & 0xFFFFFFFF
    out["walls"] = sorted(kind.items())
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
    data = {}
    for a in sys.argv[2:]:
        name, snapshot = a.split("=")
        data[name] = track(snapshot)
        t = data[name]
        print(name, len(t["cells"]), "cells", sum(c[5] for c in t["cells"]), "triangles in trees", t["walls"], sum(q[2] for q in t["queries"]), "hits", len({q[8] for q in t["queries"]}), "colours")
    json.dump(data, open(sys.argv[1], "w"), separators=(",", ":"))
