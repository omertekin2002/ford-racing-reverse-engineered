#!/usr/bin/env python3
"""Live original: put the player's car on its roof and log the automatic reset.  collision_live_reset.py N"""

import sys
import os
import time
import struct
import math

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])


def human():
    for i in range(10):
        n = r.u32(r.u32(0x8ECF40 + 4 * i) + 0x10)
        while n:
            b = n + 0x20
            d = r.u32(r.u32(b + 0xC) + 4)
            if r.mem(b + 1, 1)[0] == 5 and r.u32(d + 0x11C) == 5:
                return b, d
            n = r.u32(n + 0x10)


def F(a, k):
    return struct.unpack(f"<{k}f", r.mem(a, 4 * k))


try:
    r.start(size="640x480", wait=22)
    for k in "Return Return Up Return".split():
        r.key(k, gap=2.0)
    t0 = time.time()
    h = None
    while time.time() - t0 < 90 and not h:
        try:
            h = human()
        except Exception:
            pass
        time.sleep(0.3)
    print("car", h)
    b, d = h
    r.xdo("keydown", "Up")
    time.sleep(10)
    r.xdo("keyup", "Up")
    time.sleep(6)
    st = r.u32(b + 0x2C)
    m = F(st, 12)
    print("before", F(st + 0x580, 3), m)
    if len(sys.argv) > 2:
        sys.exit()
    m = list(m)
    m[0:3] = [-x for x in m[0:3]]
    m[4:7] = [-x for x in m[4:7]]
    p = F(st + 0x580, 3)
    r.write(st, struct.pack("<12f", *m))
    r.write(st + 0x580, struct.pack("<3f", p[0], p[1] + 1.4, p[2]))
    r.write(st + 0x5D0, bytes(12))
    r.write(st + 0x4E0, bytes(12))
    mo = r.u32(d + 0xC0)
    T0 = r.f32(0x5917C4)
    t0 = time.time()
    last = -1
    while time.time() - t0 < 40:
        T = r.f32(0x5917C4) - T0
        fa = r.u32(mo + 0x104)
        al = r.f32(d + 0x74)
        m = F(st, 12)
        wh = [r.mem(r.u32(b + 0x9C) + 0x10C * i + 0xFC, 1)[0] for i in range(4)]
        if T - last > 0.1:
            last = T
            print(
                f"{T:7.3f} handle {fa:#x} alpha {al:.3f} up.y {m[5]:.3f} roll {math.degrees(math.atan2(-m[1], m[5])):.1f} speed {r.f32(d + 0xD4):.2f} wheels {wh} pos",
                *(f"{x:.2f}" for x in F(st + 0x580, 3)),
                f"lap {r.f32(d + 0x64):.6f}",
                flush=True,
            )
        if T > 9:
            break
        time.sleep(0.01)
    r.shot(
        os.path.join(
            os.path.dirname(os.path.abspath(__file__)),
            "../../../artifacts/reference/work/collision/reset.png",
        )
    )
finally:
    r.stop()
