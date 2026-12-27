#!/usr/bin/env python3
"""Pictures of the HUD of the RUNNING original in made-up situations, for a comparison of finished pictures: the random states of hud_dump.py and moments of
messages, written into the stopped game and drawn by it on a plain background, without the 3D scene.

  ~/.local/share/fr3-tools/venv/bin/python hud_live.py N OUTDIR [--size 640x480] [--track T] [--car C] [--ai N] [--n 24] [--seed 1] [--keep SNAPSHOT]
OUTDIR/shot.bin has the states "K before", shot.txt the rows, NAME_K.png the pictures. Then
  FR3_HUD_PICTURES=OUTDIR cargo test --release -p fr3-render --test hud_pictures -- --nocapture
draws the same with the port and compares.
"""

import argparse
import os
import shutil
import struct
import sys
from types import SimpleNamespace

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hud_dump import KEEP, SCREENS, Hud, Scenes, save
from navigate import B, Game

BACKGROUND = 0xFF5A8C50
# P:cb41, `cmp [switch], 0` in the plugin
SWITCH = 0x7978CB41


class Memory:
    """The running game with the names of emu.Emu."""

    def __init__(e, g):
        e.g = g
        e.u = SimpleNamespace(mem_write=g.wr)
        e.r, e.w = g.rd, g.wr
        e.wu32, e.wf32 = g.w32, g.wf

    def ru32(e, a, n=1):
        v = struct.unpack(f"<{n}I", e.r(a, 4 * n))
        return v[0] if n == 1 else v

    def rf32(e, a, n=1):
        v = struct.unpack(f"<{n}f", e.r(a, 4 * n))
        return v[0] if n == 1 else v


class Live(Hud):
    def __init__(s, g, name):
        s.g, s.name = g, name
        s.e = Memory(g)
        s.sim = g
        s.loaded = False
        s.find()

    def call(s, fn, eax=0, edx=0, ebx=0, ecx=0, stack=()):
        a = s.g.call(fn, eax, edx, ebx, ecx, stack)
        return SimpleNamespace(eax=a[0])

    def free(s):
        if s.loaded:
            s.call(0x52B750)
        s.loaded = False

    def load(s, _screen, split=False, units=2, track_map=1, flow=None):
        e = s.e
        e.wu32(s.gf + 0xB90, flow if flow is not None else 3 if split else 1)
        e.wu32(s.profile + 0xF4, units)
        e.wu32(s.profile + 0xE8, track_map)
        s.call(0x52AE90)
        s.call(0x52B660)
        s.loaded = True
        s.screen, s.units, s.map = s.size, units, track_map

    def draw(s, step):
        """0x515b00 (the 2D mode around 0x52bcd0) on one colour"""
        g = s.g
        s.e.wf32(0x8E3550, step)
        dev, tmp = g._u(0x5B36F4), B + 0x3C0

        def com(this, slot, *args):
            result = g.call(g._u(g._u(this) + 4 * slot), stack=(this, *args))[0]
            assert not result & 0x80000000, f"Direct3D method {slot}: {result:#x}"

        # the game draws into a texture and copies it to the back buffer at the end of the frame
        com(dev, 38, 0, tmp)  # GetRenderTarget
        com(dev, 18, 0, 0, 0, tmp + 4)  # GetBackBuffer
        target, back = g._u(tmp), g._u(tmp + 4)
        com(dev, 35, target, 0, BACKGROUND)  # ColorFill
        # the plugin squeezes the map only while its own caller of 0x515b00 has set this
        switch = g._u(SWITCH + 2)
        e = s.e
        e.wu32(switch, 1)
        s.call(0x515B00)
        e.wu32(switch, 0)
        com(dev, 34, target, 0, back, 0, 1)  # StretchRect
        for surface in (target, back):
            g.call(g._u(g._u(surface) + 8), stack=(surface,))  # Release
        s.prims, s.calls = [], []
        g.presented(f"PNG24:{s.out}/{s.name}_{s.n}.png")
        s.n += 1


class LiveScenes(Scenes):
    def reset(s):
        s.h.free()
        super().reset()


# kind, what it needs, ticks of a sixtieth until the picture
MESSAGES = [
    ("countdown", 4), ("countdown", 10), ("countdown", 13), ("countdown", 40), ("countdown", 160),
    ("banner", 7), ("banner", 60), ("banner", 112), ("banner2", 5), ("banner2", 60), ("overtake", 12), ("overtake", 90), ("clean", 200),
    ("eliminated 4", 12), ("eliminated 4", 100), ("eliminated 4", 206), ("beaten 3", 14), ("beaten 3", 100), ("beaten 3", 224), ("new 3", 60),
]  # fmt: skip


def messages(h, s, rows):
    e = h.e

    def text(i):
        return h.call(0x4F9630, eax=i).eax

    cars, two = B + 0x340, B + 0x300
    for n, (kind, ticks) in enumerate(MESSAGES):
        s.reset()
        half = n % 3 if kind.split()[0] in ("banner", "eliminated") else 0
        h.load(None, half > 0)
        mode = (1, 6, 8)[n % 3] if kind in ("banner", "banner2") else 1
        e.wu32(h.gf + 0x30, mode)
        e.wu32(h.camera + 0xAC, 7)
        h.call(0x52D810, eax=max(half - 1, 0))
        what, _, k = kind.partition(" ")
        e.wu32(cars, *h.entities)
        e.w(two, "+00:03.21\0".encode("utf-16le"))
        k = int(k or 0)
        {
            "countdown": lambda: h.call(0x531670),
            "banner": lambda: h.call(0x531E70, eax=text(0x31B)),
            "banner2": lambda: h.call(0x532090, eax=text(0x314), edx=two),
            "overtake": lambda: h.call(0x531B70, eax=text(0x31C), edx=0x531D30),
            "clean": lambda: h.call(0x531B70, eax=text(0x31D), edx=0x531DD0),
            "eliminated": lambda k=k: h.call(0x530CF0, eax=cars, edx=k),
            "beaten": lambda k=k: h.call(0x5311B0, eax=cars, edx=k),
            "new": lambda k=k: h.call(0x5314B0, eax=cars, edx=k),
        }[what]()
        e.wf32(0x8E3550, 1 / 60)
        s.dump.state(f"m{n} before", e.r)
        for _ in range(ticks):
            h.call(0x52D1D0)
        picture = f"{h.name}_{h.n}"
        h.draw(1 / 60)
        rows.append(
            h.row(
                f"m{n}",
                1 / 60,
                picture=picture,
                kind=kind,
                ticks=ticks,
                half=half,
                mode=mode,
            )
        )


def main():
    p = argparse.ArgumentParser()
    p.add_argument("number", type=int)
    p.add_argument("out")
    p.add_argument("--size", default="640x480")
    p.add_argument("--track", default="JAPBF")
    p.add_argument("--car", default="COBRA")
    p.add_argument("--ai", type=int, default=5)
    p.add_argument("--n", type=int, default=24)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--keep")
    p.add_argument("--wild", action="store_true")
    a = p.parse_args()
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    snap = os.path.abspath(a.keep) if a.keep else out + "/snap"
    with Game(a.number, size=a.size) as g:
        g.unlock_all()
        g.race(a.track, car=a.car, ai=a.ai)
        g.wait_go()
        g.step(30)
        g.every_step_draws()
        g.snapshot(snap)
        size = tuple(map(int, a.size.split("x")))
        h = Live(g, "shot")
        h.out, h.n, h.size, h.sim_dir = out, 0, size, snap
        SCREENS[:] = [size]
        # no 3D scene, and what the game itself has loaded goes first
        g.wr(0x515B70, b"\xc3")
        h.loaded = True
        h.free()
        s = LiveScenes(h, a.seed, a.wild)
        s.keep = [(at, g.rd(at, n)) for at, n in s.dump.ranges + KEEP]
        s.places = g._u(0x592278) and B + 0x3E0
        s.keep.append((s.places, struct.pack(f"<{len(h.entities)}I", *h.entities)))
        s.reset()
        s.dump.state("start", g.rd)
        rows = []
        for n in range(a.n):
            picture = f"{h.name}_{h.n}"
            rows.append(s.one(n) | dict(picture=picture))
        messages(h, s, rows)
        save(out + "/shot", rows, s.dump)
    if not a.keep:
        shutil.rmtree(snap)


if __name__ == "__main__":
    main()
