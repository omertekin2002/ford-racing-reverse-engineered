#!/usr/bin/env python3
"""Test vectors for docs/original/addons-plugin.md: runs FR3AddOns' own code from the race snapshot.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/addons-plugin_vectors.py [SNAPSHOT]
Plugin image address A (Ghidra base 0x10000000) is live at A+D; D is found from the snapshot's hook at 0x4ab480."""

import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
)

e = Emu(sys.argv[1] if len(sys.argv) > 1 else R + "/artifacts/reference/snap_race0")
D = (0x4AB480 + 5 + e.ru32(0x4AB481)) % 2**32 - 0x100014D0


def P(a):
    return a + D


W, H, TWO_D, HUD, BG = 0x5B34A4, 0x5B34A8, 0x58F3C0, P(0x1004609C), P(0x100460A0)


def size(w, h):
    e.wu32(W, w)
    e.wu32(H, h)


def quad(x0, y0, x1, y1):
    v = [e.alloc(0x40) for _ in range(4)]
    for i, (p, (x, y, u, t)) in enumerate(
        zip(
            v,
            [(x0, y0, 0, 0), (x1, y0, 1, 0), (x1, y1, 1, 1), (x0, y1, 0, 1)],
            strict=False,
        )
    ):
        e.w(p, bytes(0x40))
        e.wf32(p + 0x10, x, y, u, t)
        e.wu32(p + 0x28, v[i + 1] if i < 3 else 0)
    return v


def fit(kind, rect, hud=0, race2d=0):
    e.wu32(TWO_D, 1)
    e.wu32(P(0x100A7B50), race2d)
    v = quad(*rect)
    e.call(P(0x1000CFF0), stack=[v[0], kind, 0 if kind else e.alloc(0x40)])
    a = [e.rf32(p + 0x10, 4) for p in (v[0], v[2])]
    e.call(P(0x1000D760))
    return a[0], a[1]


print(
    "== 2D (shipped: Menus=pillarbox HUD=centered Backgrounds=stretch); kind 0 sprite 1 polygon 2 rectangle 3 movie 4 fill"
)
for w, h in ((1920, 1080), (1280, 720), (1024, 768), (2560, 1080)):
    size(w, h)
    s = w / 640
    t = h / 480
    for name, kind, r, hud in [
        ("menu quad 100,50,300,80", 1, (100, 50, 300, 80), 0),
        ("menu bar 260,50,640,80 (to the edge)", 1, (260, 50, 640, 80), 0),
        ("menu quad sliding in -100..200", 1, (-100, 50, 200, 80), 0),
        ("menu full screen", 1, (0, 0, 640, 480), 0),
        ("menu full width bar", 1, (0, 50, 640, 90), 0),
        ("HUD quad 20,20,150,60", 1, (20, 20, 150, 60), 1),
        ("HUD full width bar", 1, (0, 50, 640, 90), 1),
        ("movie", 3, (0, 0, 640, 480), 0),
        ("fill full screen", 4, (0, 0, 640, 480), 0),
    ]:
        a, b = fit(kind, (r[0] * s, r[1] * t, r[2] * s, r[3] * t), race2d=hud)
        print(
            f"{w}x{h}\t{name}\tx0={a[0]:.4f} x1={b[0]:.4f} u0={a[2]:.5f} u1={b[2]:.5f} y={a[1]:.1f}..{b[1]:.1f}"
        )
print(
    "== view angles (radians): in hfov,vfov (4:3 value) -> out; race flag also sets the LOD factor"
)
for w, h, vf in (
    (640, 480, 0.96713787317276),
    (1280, 720, 0.96713787317276),
    (1920, 1080, 0.96713787317276),
    (2560, 1080, 0.96713787317276),
    (640, 240, 0.5135621428489685),
    (1280, 360, 0.5135621428489685),
):  # last two: split-screen halves
    size(w, h)
    v = e.alloc(0x300)
    e.w(v, bytes(0x300))
    e.wf32(v + 0x10, 0, 0, w, h)
    hf = 1.2217304706573486
    e.wf32(v + 0x248, hf, vf, 1.0)
    e.wu32(P(0x100A7B14), 1)
    e.call(P(0x1000BEA0), stack=[v])
    print(w, h, e.rf32(v + 0x248, 3), "lod", e.rf32(P(0x10046084), 2))
print(
    "== rule class of a class id (1000be80)",
    [e.call(P(0x1000BE80), stack=[i]).eax for i in range(9)],
)
print(
    "== real time between steps in 0.1 ms (P:b890): trunc(step * 10000)",
    [
        int(e.rf32(0x592C20 + 16 * i) * 10000)
        if not isinstance(e.rf32(0x592C20 + 16 * i), (list, tuple))
        else int(e.rf32(0x592C20 + 16 * i)[0] * 10000)
        for i in range(1, 35)
    ],
)
print(
    "== frame step: monitor refresh Hz, measured work time s -> index, step s, substep s, substeps"
)
for hz in (59, 60, 75, 120, 144, 240):
    e.wu32(0x5B3488, hz)
    for dt in (0.0001, 0.0083, 0.0125, 1 / 60, 1 / 30, 0.1):
        i = e.call(0x4F8F90, stack=[e.f(dt)]).eax
        a = e.rf32(0x592C20 + 16 * i, 2)
        print(
            f"{hz}\t{dt:.4f}\t{i}\t{a[0]:.6f}\t{a[1]:.6f}\t{e.ru32(0x592C18 + 16 * i)}"
        )
