#!/usr/bin/env python3
"""Reverse (id 11) and spin turn (id 14) with the ORIGINAL physics: turns a rival of the race0 snapshot round / puts its nose at a wall, then runs whole
substeps (physics, model_step, cars, drivers; positions and catch-up once per 4) and prints every behaviour change.
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ai-driver_recover.py YAW_DEGREES LATERAL_M SPEED SECONDS"""

import sys
import os
import math
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

yaw, lat, v0, secs = map(float, sys.argv[1:5])
e = Emu(
    os.path.join(
        os.path.dirname(os.path.abspath(__file__)),
        "../../../artifacts/reference/snap_race0",
    ),
    fpcw=0x1E7F,
)
e.w(0x534E31, b"\x83\xc4\x0c\x90\x90")
h = e.ru32(0x8DB740 + 12)
a = e.call(e.ru32(0x8DCA44 + e.ru32(h) * 0x68), eax=h, edx=0x19).eax
cars = []
while a:
    cars.append(a)
    a = e.call(e.ru32(0x8DD9B4 + e.ru32(a) * 0x68), eax=a, edx=0x19).eax
d = e.ru32(cars[1] + 4)
M = e.ru32(d + 0xC0)
T = e.ru32(0x8F9E30)
n = struct.unpack("<h", e.r(d + 0x12, 2))[0]
s = e.rf32(e.ru32(T + 4) + 16 * n, 3)
t = e.rf32(e.ru32(T + 8) + 16 * n, 3)
c, k = math.cos(math.radians(yaw)), math.sin(math.radians(yaw))
f = [t[i] * c + s[i] * k for i in range(3)]
w = e.alloc(16)
e.wf32(w, *f, 0)
e.call(
    0x50B1F0, eax=M, stack=[e.f(e.rf32(d + 0x64)), e.f(lat), w, 0]
)  # model_place: lap fraction, metres from the centre line, direction
w = e.alloc(16)
e.wf32(w, *[x * v0 for x in f], 0)
v0 and e.call(0x50C270, eax=M, edx=w)
last = None
dt = e.rf32(0x5948C8)
print("width", e.rf32(e.ru32(T + 0x28) + 4 * n))
for i in range(int(secs / dt)):
    j = i % 4
    e.call(0x4FD070, eax=j)
    e.call(0x4FD5E0, eax=j)
    e.call(0x50C910, eax=j)
    e.call(0x4D20F0, eax=3)
    e.call(0x4D20F0, eax=5)
    if j == 3:
        e.call(0x4DD2C0)
        e.call(0x4E10E0)
    b = e.ru32(d + 0x1F8)
    nd = struct.unpack("<h", e.r(d + 0x12, 2))[0]
    fw = e.rf32(d + 0x34, 3)
    tg = e.rf32(e.ru32(T + 8) + 16 * nd, 3)
    hd = sum(x * y for x, y in zip(fw, tg, strict=False))
    if b != last or i % 60 == 0:
        print(
            f"t {i * dt:6.2f} id {b:2d} heading {hd:6.3f} v {e.rf32(d + 0xD4):5.2f} lat {e.rf32(d + 0x100) + e.rf32(d + 0x104):6.2f} thr {e.rf32(d + 0xFC):.2f} brk {e.rf32(d + 0xE0):.2f} steer {e.rf32(d + 0xF8):5.2f} handbrake {e.rf32(M + 0x38):.1f} contact {e.ru32(e.ru32(d + 0x78) + 0x20):#x}"
        )
        last = b
