#!/usr/bin/env python3
"""Dump the live physics bodies of a snapshot: body lists, boxes, masses, contact points, collision spheres.
venv python collision_dump.py [snapshot]"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

SLOT = 0x8ECF88


def slot(e, b):
    s = struct.unpack("b", e.r(b, 1))[0]
    return SLOT + max(s, 0) * 0x31C


def bodies(e):
    for i in range(10):
        n = e.ru32(e.ru32(0x8ECF40 + 4 * i) + 0x10)
        while n:
            yield i, n + 0x20
            n = e.ru32(n + 0x10)


def F(t):
    return " ".join(f"{x:.7g}" for x in (t if isinstance(t, tuple) else (t,)))


if __name__ == "__main__":
    e = Emu(sys.argv[1] if len(sys.argv) > 1 else R + "/artifacts/reference/snap_race0")
    for i, b in bodies(e):
        h = e.r(b, 8)
        s = slot(e, b)
        st = e.ru32(b + 0x2C)
        ent = e.ru32(b + 0xC)
        print(
            f"\nbody {b:#x} list {i} slot {struct.unpack('b', h[:1])[0]} type {h[1]} active {h[2]} collide {h[3]} mat {h[4]} points {h[5]} ent {ent:#x} kind {e.ru32(ent) if ent else None}"
        )
        print(
            " mass",
            F(e.rf32(b + 0x10, 2)),
            "priority",
            F(e.rf32(b + 0x18, 1)),
            "cg",
            F(e.rf32(b + 0x3C, 3)),
            "dragI",
            F(e.rf32(b + 0x5C, 4)),
            "b8",
            F(e.rf32(b + 0xB8, 1)),
        )
        print(
            " scale",
            F(e.rf32(b + 0x7C, 4)),
            "box min",
            F(e.rf32(b + 0xA0, 3)),
            "max",
            F(e.rf32(b + 0xAC, 3)),
        )
        print(
            " pos",
            F(e.rf32(e.ru32(b + 0x34), 3)),
            "vel",
            F(e.rf32(e.ru32(b + 0x30), 3)),
            "m",
            F(e.rf32(e.ru32(b + 0x38), 12)),
        )
        n = e.ru32(s + 0x2C4)
        while n:
            print("  sphere", F(e.rf32(n, 5)))
            n = e.ru32(n + 0x14)
        if "-v" in sys.argv or h[0] == 0:
            for k in range(h[5]):
                c = e.ru32(b + 0x9C) + k * 0x10C
                print(
                    f"  pt{k}",
                    F(e.rf32(c, 3)),
                    "mu",
                    F(e.rf32(c + 0x6C, 1)),
                    "rest",
                    F(e.rf32(c + 0x70, 1)),
                    "n",
                    F(e.rf32(c + 0x74, 3)),
                    "gnd",
                    F(e.rf32(c + 0x94, 3)),
                    "touch",
                    e.r(c + 0xFC, 1)[0],
                    "use",
                    e.r(c + 0x105, 1)[0],
                    "mat",
                    e.r(c + 0x106, 1)[0],
                    "kind",
                    e.ru32(c + 0x60),
                )
