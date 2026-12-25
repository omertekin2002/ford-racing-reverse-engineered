#!/usr/bin/env python3
"""Contacts in the RUNNING original, for tests/sim-collision_live.rs: races in which cars are put on their roofs, into each other, into walls, into props and over the
border of the ground, then whole ticks of the game on the real processor.
venv python sim-collision_live.py INSTANCE OUT_DIR [NAME ...]     OUT_DIR/NAME.bin: states "SCENE 0" (arranged) and "SCENE n" after n ticks
A SCENE is that of sim-collision_data.py. Nobody touches the controls: the human's car rolls, the others race on."""

import os
import random
import shutil
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_walls as W
from navigate import Game
from world_dump import Dump

import importlib.util

spec = importlib.util.spec_from_file_location("data", os.path.dirname(os.path.abspath(__file__)) + "/sim-collision_data.py")
data = importlib.util.module_from_spec(spec)
spec.loader.exec_module(data)

STEPS = [int(x) for x in os.environ.get("STEPS", "1,20,60,120,240,420").split(",")]
RACES = dict(
    spring=(dict(track="SPRING", car="SUPERCHIEF", mode="RACING", difficulty=3), "roof crash wall cones edge"),
    pacific=(dict(track="PACCF", car="EXPLORER_ADR", mode="RACING", ai="FOCUS_WRC RS200 MIGHT350 F1_1948 STORMER".split()), "cones roof wall"),
    # the one that is kept, STEPS=60,420
    kept=(dict(track="PACCF", car="EXPLORER_ADR", mode="RACING", ai="FOCUS_WRC RS200 MIGHT350 F1_1948 STORMER".split()), "cones roof wall"),
    japan=(dict(track="JAPAF", car="BMW_M3_GTR", mode="ELIMINATION", ai="CHAMP_CAR MODEL_T F350 GT90 PUMA".split()), "crash cones roof edge"),
)


class Live:
    """The names of emu.Emu for the running game."""

    def __init__(e, g):
        e.g = g
        e.r, e.w = g.rd, g.wr
        e.place = 0x8FDF40

    def ru32(e, a, n=1):
        v = struct.unpack(f"<{n}I", e.r(a, 4 * n))
        return v[0] if n == 1 else list(v)

    def rf32(e, a, n=1):
        v = struct.unpack(f"<{n}f", e.r(a, 4 * n))
        return v[0] if n == 1 else list(v)

    def wu32(e, a, *v):
        e.w(a, struct.pack(f"<{len(v)}I", *v))

    def wf32(e, a, *v):
        e.w(a, struct.pack(f"<{len(v)}f", *v))

    @staticmethod
    def f(x):
        return struct.unpack("<I", struct.pack("<f", x))[0]

    def alloc(e, n):
        a, e.place = e.place, e.place + n
        assert e.place <= 0x8FE000
        return a

    def call(e, fn, eax=0, edx=0, ebx=0, ecx=0, stack=()):
        class R:
            pass

        R.eax = e.g.call(fn, eax, edx, ebx, ecx, stack)[0]
        return R


class Scene(data.Scene):
    def __init__(s, g, seed):
        s.e = e = Live(g)
        s.rnd = random.Random(seed)
        s.cars = sorted((b for _, b in data.bodies(e) if e.r(b + 1, 1)[0] == 5), key=lambda b: e.r(b, 1)[0])
        s.update = []
        a = e.ru32(e.ru32(e.ru32(0x8DB740 + 36) + 4))
        while a:
            s.update.append(a)
            a = e.ru32(e.ru32(a + 4) + 4)
        s.grid = W.grid(e)
        s.segments = []
        for iz in range(s.grid["nz"]):
            for ix in range(s.grid["nx"]):
                p, n = W.walls(e, W.cell(e, s.grid, ix, iz))
                s.segments += [(*struct.unpack("<I6f", e.r(p + 28 * i, 28)), p + 28 * i) for i in range(n)]

    def roof(s):
        """cars that lie on the roof or the side: they blink and are put back"""
        q = s.e.rf32(s.e.ru32(s.cars[0] + 0x34), 3)
        for i, b in enumerate(s.cars):
            x, z = q[0] + 6 * (i % 3), q[2] + 7 * (i // 3)
            y = s.ground(x, z) or q[1]
            s.place(b, (x, y + 1.5, z), (0.4 * i, 0, (3.14, 0.0, 1.6, -1.7, 3.1, 0.5)[i]), (0, 0, 0), (0, 0, 0))


def main():
    n, out = int(sys.argv[1]), sys.argv[2]
    with Game(n) as g:
        g.unlock_all()
        for name in sys.argv[3:] or RACES:
            race, scenes = RACES[name]
            g.race(laps=2, **race)
            g.w32(0x8FDC34, 13)
            g.scripted()
            g.wait_go()
            g.step(150)
            g.snapshot(f"{out}/live_{name}")
            try:
                d = Dump(f"{out}/live_{name}", fresh=True)
            finally:
                shutil.rmtree(f"{out}/live_{name}")
            s = Scene(g, len(name))
            for scene in scenes.split():
                getattr(s, scene)()
                done = 0
                d.state(f"{race['track']} {scene} 0", g.rd)
                for k in STEPS:
                    g.step(k - done)
                    done = k
                    d.state(f"{race['track']} {scene} {k}", g.rd)
                print(name, scene, flush=True)
            d.save(f"{out}/{name}.bin")


if __name__ == "__main__":
    main()
