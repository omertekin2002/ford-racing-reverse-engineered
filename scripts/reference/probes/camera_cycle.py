#!/usr/bin/env python3
"""Emulates the director's key handlers on a race snapshot: change view (driving, replay), look behind, end of race, TV choice.  venv python camera_cycle.py SNAPSHOT"""

import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from camera_port import H

h = H(sys.argv[1])
e = h.e
D = h.D
dd = h.c.d(D)


def act():
    o = h.c.camera()
    a = h.c.d(o)
    return f"{e.r(a + 0x134, 32).split(bytes(1))[0].decode()}(group {e.ru32(a + 0xAC)}, fov {e.rf32(a + 0x10C):.1f}, tv {e.ru32(dd + 0xF0)}, setting {e.ru32(0x8D9A4C + 0x1DC * e.call(0x4A0EA0).eax)})"


e.save()
print("driving, change view:", act(), end="")
for _ in range(6):
    e.call(0x4E3140, eax=D)
    print(" ->", act(), end="")
print()
e.call(0x4E3080, eax=D)
print("look behind:", act(), end="")
e.call(0x4E3140, eax=D)
print(" | change view while looking behind ->", act(), end="")
e.call(0x4E3080, eax=D)
print(" | release ->", act())
for _ in range(9):
    if "BONNET" in act():
        break
    e.call(0x4E3140, eax=D)
e.call(0x4E3080, eax=D)
print("look behind from bonnet:", act(), end="")
e.call(0x4E3080, eax=D)
print(" | release ->", act())
e.restore()
e.save()
e.hook(0x524680, lambda e: 3)
e.call(0x4E5280, eax=D, edx=1, ebx=0)
e.wf32(0x8E3550, 1 / 60)


def upd():
    return e.call(0x4E57A0, eax=D, stack=[e.f(1 / 60)])


upd()
print("replay:", act(), end="")
for _ in range(8):
    e.call(0x4E3140, eax=D)
    upd()
    print(" ->", act(), end="")
print()
e.hooks.pop(0x524680)
e.restore()
e.save()
e.call(0x4EB7A0, eax=h.c.session())
print("race end:", act(), end="")
e.call(0x4EBC00, eax=h.c.session(), edx=1, ebx=0)
e.wf32(0x8E3550, 1 / 60)
upd()
print(" -> next tick", act(), "car at lap fraction", e.rf32(h.cd + 0x68))
p = None
print("driving round the lap in TV mode (lap fraction: camera, 60 ticks per 0.01):")
for i in range(0, 401, 4):
    e.wf32(h.cd + 0x68, i * 0.0025)
    for _ in range(130 if i % 40 == 0 else 60):
        upd()
    a = act()
    if a != p:
        print(f"  {i * 0.0025:.3f} {a}")
        p = a
