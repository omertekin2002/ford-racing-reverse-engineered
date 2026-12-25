#!/usr/bin/env python3
"""The RELAY subject transition and the TV candidate lists on a race snapshot against camera.md (sections 7.3, 8).  venv python camera_transition.py SNAPSHOT"""

import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from camera_port import Car, H, PAR, add, ln, mul, scale_offset, sub

h = H(sys.argv[1])
e = h.e
D = h.D
dd = h.c.d(D)
ses = h.c.session()
cars = list(h.c.walk(ses, 0x13))
dt = 1 / 60
e.wf32(0x8E3550, dt)


def nm(o):
    return e.r(h.c.d(o) + 0x134, 32).split(bytes(1))[0].decode()


def car(o):
    c = h.c.d(o)
    return Car(
        list(e.rf32(c + 0x44, 3)),
        [list(e.rf32(c + 0x14 + 16 * i, 3)) for i in range(3)],
        e.rf32(c + 0xD4),
        e.rf32(c + 0xD8),
        list(e.rf32(e.call(0x43E360, eax=e.ru32(c + 0xC8)).eax, 6)),
        h.gb,
    )


for start in ("GAMECHASEA", "GAMECHASEB", "GAMEBONNET", "Reverse Chase"):
    e.save()
    e.hook(0x49C5A0, lambda e: 8)
    e.hook(0x4D7E40, lambda e: 0)
    e.hook(0x4D9560, lambda e: None)
    if start == "Reverse Chase":
        h.activate(h.k["GAMECHASEA"])
        e.call(0x4E3080, eax=D)
    else:
        e.call(0x4E5E90, eax=D, edx=h.k[start], ebx=0, ecx=0)
    old = h.car
    new = [c for c in cars if c != old][1]
    e.call(0x4E4E40, eax=D, edx=new)
    e.call(0x4E3390, eax=D)
    base = start if start in PAR else "GAMECHASEA" if start == "Reverse Chase" else None
    if base:
        off, tgt, chase = PAR[base][0], PAR[base][1], True
    else:
        off, tgt, chase = [0, 1.5, -1.05], [0, 1.5, 10.0], False

    def ideal(c, chase=chase, off=off, tgt=tgt):
        return (
            add(c.centre(), c.rot(scale_offset(c, off, chase))),
            add(c.centre(), c.rot(tgt)),
        )

    A, B = ideal(car(old)), ideal(car(new))
    E, G = sub(A[0], B[0]), sub(A[1], B[1])
    f = 1.0
    W = 0
    n = 0
    print(
        start,
        "->",
        nm(h.c.camera()),
        "distance of the cars %.1f" % ln(sub(car(old).centre(), car(new).centre())),
        "fov",
        h.pose(h.c.camera())["fov"],
        end=" ",
    )
    while nm(h.c.camera()) == "Subject Transition" and n < 100:
        e.call(0x4E57A0, eax=D, stack=[e.f(dt)])
        if nm(h.c.camera()) != "Subject Transition":
            break
        n += 1
        q = h.pose(h.c.camera())
        W = max(
            W,
            *(abs(x - y) for x, y in zip(add(B[0], mul(E, f)), q["eye"], strict=False)),
            *(abs(x - y) for x, y in zip(add(B[1], mul(G, f)), q["tgt"], strict=False)),
        )
        f = max(0.0, f - dt)
    print(
        "ticks",
        n,
        "max difference %.1e" % W,
        "->",
        nm(h.c.camera()),
        "setting",
        e.ru32(0x8D9A4C + 0x1DC * e.call(0x4A0EA0).eax),
    )
    e.hooks = {}
    e.restore()
out = e.alloc(64)
prev = None
print("TV candidates by lap fraction (0x4e55b0):")
for i in range(401):
    r = e.call(0x4E55B0, eax=D, stack=[e.f(i * 0.0025), out, 10]).eax
    L = [nm(e.ru32(out + 4 * k)) for k in range(r)]
    if L != prev:
        print(f"  {i * 0.0025:.4f} {r}", *L)
        prev = L
