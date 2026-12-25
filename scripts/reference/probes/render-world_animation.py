#!/usr/bin/env python3
"""The ORIGINAL's track animations over many frames: test data for fr3-render.

  venv/bin/python render-world_animation.py SNAPSHOT OUT.txt [FRAMES]

Calls 0x464260 (texture transforms, frame textures, moving objects, skeletons) and 0x464910 (start boxes) of a race snapshot with steps of
different length, 0 among them, while the camera goes in and out of the boxes. Lines:
  track NAME
  start KIND ...        state before the first frame, as below, with what does not show: phase | timer index | time skeleton playing inside | time
  step DT X Y Z         a frame: length of the step and the camera
  motion N u0 u1 u2 v0 v1 v2 / texture ANIMATED1 SHOWN / mover N TIME SKELETON VISIBLE / skeleton N TIME      state after it, every tenth frame"""

import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

KIND = "- WATERFALL WATER ARROWSLEFT ROTOR SURF WAVES WAVES2".split()


def main():
    e = Emu(sys.argv[1])
    frames = int(sys.argv[3]) if len(sys.argv) > 3 else 400
    u, f = e.ru32, e.rf32

    def text(a):
        return e.r(a, 40).split(b"\0")[0].decode("latin1").upper()

    db = 0x751B40 + (u(0x894DA0) >> 8 & 15) * 0x118
    tables = [0x896C04 + 0x4C * i for i in range(u(0x896C00))]
    names = [text(u(u(db + 0x98) + 4 * i)) for i in range(u(db + 0xC8))]
    number = [names.index(KIND[u(a)]) for a in tables]
    textures, titles, count = u(db + 0xF8), u(db + 0x108), u(db + 0xF0)
    slots = [
        a
        for a in (0x894E40 + 0x98 * i for i in range(16))
        if u(a) != 0xFFFFFFFF and u(a) < count
    ]
    first = [
        u(textures + 4 * j) for j in range(count)
    ]  # animated ones show another already
    movers = [u(0x894D10) + 0x28 * i for i in range(u(0x894D34))]
    skeletons = []
    a = u(0x894D14)
    while a:
        skeletons.append(a)
        a = u(a + 16)
    skeletons.reverse()

    def shown(a):
        now = u(textures + 4 * u(a))
        others = [j for j in range(count) if j != u(a) and first[j] == now]
        return text(u(titles + 4 * (others[0] if others else u(a))))

    out = ["track " + e.r(0x894BEC, 32).split(b"\0")[0].decode().upper()]

    def say(*x):
        out.append(" ".join(v if isinstance(v, str) else repr(v) for v in x))

    for n, a in zip(number, tables, strict=True):
        say("start motion", n, f(a + 4))
    for a in slots:
        say("start texture", text(u(titles + 4 * u(a))), f(a + 12), u(a + 20), shown(a))
    for i, a in enumerate(movers):
        say("start mover", i, f(a + 8), f(a + 12), u(a + 0x20), u(a + 0x24))
    for i, a in enumerate(skeletons):
        say("start skeleton", i, f(a + 8))
    groups = u(db + 0x28)
    boxes = []
    for a in movers:
        if u(a + 0x1C) == 0:
            g = groups + 8 * (u(u(a + 0x18) + 0x54) >> 16)
            c = f(u(g + 4), 6)
            boxes.append(((c[0] + c[2] + c[4]) / 3, (c[1] + c[3] + c[5]) / 3))
    rnd = random.Random(3)
    camera, eye = (0.0, 0.0, 0.0), e.alloc(16)
    for k in range(1, frames + 1):
        dt = rnd.choice([0.0, 0.0166, 0.0166, 0.0166, 0.0332, 0.0083, 0.3])
        if k % 7 == 0:
            camera = (0.0, 0.0, 0.0)
            if boxes and rnd.random() < 0.6:
                x, z = rnd.choice(boxes)
                camera = (x, 3.0, z)
        e.wf32(eye, *camera, 1.0)
        e.call(0x464260, stack=[e.f(dt)])
        e.call(0x464910, eax=1, edx=eye)
        say("step", dt, *f(eye, 3))
        if k % 10 == 0:
            for n, a in zip(number, tables, strict=True):
                m = f(a + 12, 16)
                say("motion", n, m[0], m[4], m[8], m[1], m[5], m[9])
            for a in slots:
                say("texture", text(u(titles + 4 * u(a))), shown(a))
            for i, a in enumerate(movers):
                say("mover", i, f(a + 8), f(a + 12), u(u(a + 4) + 0x70) & 1)
            for i, a in enumerate(skeletons):
                say("skeleton", i, f(a + 8))
    open(sys.argv[2], "w").write("\n".join(out) + "\n")
    print(sys.argv[2], len(out), "lines", len(movers), "movers", len(boxes), "boxes")


if __name__ == "__main__":
    main()
