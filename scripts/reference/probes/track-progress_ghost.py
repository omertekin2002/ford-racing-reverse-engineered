#!/usr/bin/env python3
"""TIMEATTACK ghost car (0x4e1930 create, 0x4dcf40 at the line, 0x4e26d0 per tick) driven offline on snap_race0.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/track-progress_ghost.py"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0")
f = e.f
S = e.call(0x4EB320).eax
c = e.call(e.ru32(0x8DCA2C + 0x68 * e.ru32(S)), eax=S, edx=0x13).eax
while e.ru32(e.ru32(c + 4) + 0x11C) != 5:
    c = e.call(e.ru32(0x8DD99C + 0x68 * e.ru32(c)), eax=c, edx=0x13).eax
v = e.ru32(c + 4)
e.hook(0x515290, lambda e: alpha.append(e.rf32(e.reg("esp") + 4)), pop=4)
alpha = []
# entity built by hand (0x4e1930 needs the live model manager): type 8, owner link +0xa0, material +0xac; car list head +0x88
G = e.alloc(0x8EE8)
g = e.alloc(16)
e.wu32(g, 8, G)
e.wu32(v + 0x88, g)
e.wu32(G + 0xA0, c)
mat = e.alloc(0x100)
e.wu32(G + 0xAC, mat)
e.wf32(G + 0x144, -1.0)
e.call(0x42C430, eax=G + 0x14)
e.hook(0x4E1C00, lambda e: None, pop=4)  # 0x4e1c00 = wheels
DT = 0.02
e.wf32(0x8E3550, DT)


def tick(total, x):
    e.wf32(v + 0x64, total, total % 1)
    e.wf32(v + 0x44, x, 0, 0)
    alpha.clear()
    e.call(0x4E26D0, eax=g)
    return dict(
        n=e.ru32(G + 0x128),
        t=e.rf32(G + 0x138),
        best=e.rf32(G + 0x134),
        play=e.ru32(G + 0x120),
        idx=e.ru32(G + 0x130),
        pt=e.rf32(G + 0x13C),
        x=e.rf32(G + 0x44),
        vis=e.ru32(e.ru32(G + 0xAC) + 0x70) & 1,
        alpha=list(alpha),
    )


def cross(total):
    e.wf32(v + 0x64, total)
    e.call(0x4DCF40, eax=c)


def show(k, d):
    print(
        k,
        " ".join(
            f"{a}={b:.6g}" if isinstance(b, float) else f"{a}={b}" for a, b in d.items()
        ),
    )


print("before the line", tick(-0.01, 0))
cross(0.0001)
print("crossed: stored?", e.ru32(G + 0x124), "last", e.rf32(G + 0x144))
# lap 1: 5 s, x = 10 t^2 ; lap 2: 4 s at x = 30 t - 200 (near/far) ; lap 3
for i in range(250):
    t = (i + 1) * DT
    d = tick(0.0001 + t / 5.01, 10 * t * t)
    if i in (0, 24, 25, 26, 249):
        show(f"lap1 {t:.2f}", d)
cross(1.0001)
print(
    "lap 1 stored",
    e.ru32(G + 0x124),
    "best %.6g" % e.rf32(G + 0x134),
    "samples-1",
    e.ru32(G + 0x12C),
    "times",
    e.rf32(G + 0x86DC, 11),
)
print("x", [round(e.rf32(G + 0x485C + 16 * i), 4) for i in range(11)])
for i in range(260):
    t = (i + 1) * DT
    d = tick(1.0001 + t / 5.21, 10 * t * t + 30)
    if i % 10 == 4 or d["play"] == 0:
        show(f"lap2 {t:.2f}", d)
    if d["play"] == 0 and i > 235:
        break
cross(2.0001)
print("slower lap: best", e.rf32(G + 0x134), "samples-1", e.ru32(G + 0x12C))
