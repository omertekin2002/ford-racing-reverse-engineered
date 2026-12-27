#!/usr/bin/env python3
"""Matrices of the moving objects and skeletons of a track from the live ORIGINAL at several times: test data for fr3-render.

  render-world_poses.py N OUT.txt TRACK [STEPS]

Repeats STEPS (default 5) times: some frames, then a scene file (render-world_pictures.py) with extra lines, and `end`:
  pose N m00 m01 m02 m10 .. m32              visible object of T_ANIMATIONS
  bones mover|skeleton N PLACE m00 .. m32    skeleton matrix, computed by the original's 0x4347d0 for the time in the file"""

import importlib.util
import os
import struct
import sys

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
_s = importlib.util.spec_from_file_location("pictures", H + "/render-world_pictures.py")
P = importlib.util.module_from_spec(_s)
_s.loader.exec_module(P)


def places(g, record, count):
    for i in range(count):
        a = record + 0xA0 * i
        yield g._u(a + 4)
        yield from places(g, g._u(a + 0x9C), g._u(a + 0xC))


def main():
    from navigate import Game

    n, out, track = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    steps = int(sys.argv[4]) if len(sys.argv) > 4 else 5
    text = []
    with Game(n, size="640x480") as g:
        g.unlock_all()
        g.race(track, car="COBRA", laps=2, ai=1)
        g.wait_go()
        g.handover()
        g.freeze()
        def rows(a):
            return " ".join(
                    f"{x:.7g}" for r in range(4) for x in g._f(a + 16 * r, 3)
                )

        def bones(kind, i, o, t):
            palette, shape = g._u(o + 0x88), g._u(o + 4)
            if not palette:
                return
            base = g._u(0x751B5C + (shape >> 8 & 15) * 0x118) + (shape >> 16) * 0x5C
            g.call(0x4347D0, eax=o, stack=[struct.unpack("<I", struct.pack("<f", t))[0]])
            count = g.rd(base + 0x13, 1)[0]
            for k in sorted(set(places(g, g._u(base + 0x3C), count))):
                text.append(f"bones {kind} {i} {k} {rows(palette + 64 * k)}")

        for step in range(steps):
            g.step(23 + 31 * step)
            text += P.scene_text(g.rd, track, (640, 480)).splitlines()
            for i in range(g._u(0x894D34)):
                a = g._u(0x894D10) + 0x28 * i
                o = g._u(a + 4)
                if g._u(o + 0x70) & 1:
                    text.append(f"pose {i} {rows(o + 0x10)}")
                    bones("mover", i, o, g._f(a + 12))
            a, chain = g._u(0x894D14), []
            while a:
                chain.append((g._u(a + 4), g._f(a + 8)))
                a = g._u(a + 16)
            for i, (o, t) in enumerate(reversed(chain)):
                bones("skeleton", i, o, t)
            text.append("end")
    keep = ("track", "players", "size", "view", "mover", "skeleton", "pose", "bones", "end")
    text = [x for x in text if x.split()[0] in keep]
    open(out, "w").write("\n".join(text) + "\n")
    print(out, sum(x.startswith("pose") for x in text), "poses", sum(x.startswith("bones") for x in text), "bones")


if __name__ == "__main__":
    main()
