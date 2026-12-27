#!/usr/bin/env python3
"""LIVE check of car-tyres-suspension.md on the running original: car-tyres-suspension_live.py N [TRACK]    (N = instance number)
Start pose before GO; then drives with the game's AI on every car, freezes every 45 ticks and, on the game's own thread, calls the original functions of each car and compares
every stored value with car-tyres-suspension_model.py bit by bit; prints control word, time steps, wind, extra grip and the probe distances seen."""

import sys
import os
import struct
import collections
import importlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + "/..")
from navigate import Game

M = importlib.import_module("car-tyres-suspension_model")


class Live:  # the emulator interface the model needs, on the live game
    def __init__(s, g):
        s.g = g

    def r(s, a, n):
        return s.g.rd(a, n)

    def w(s, a, d):
        s.g.wr(a, d)

    def ru32(s, a, n=1):
        v = struct.unpack(f"<{n}I", s.r(a, 4 * n))
        return v[0] if n == 1 else v

    def rf32(s, a, n=1):
        v = struct.unpack(f"<{n}f", s.r(a, 4 * n))
        return v[0] if n == 1 else v

    def wf32(s, a, *v):
        s.w(a, struct.pack(f"<{len(v)}f", *v))

    def wu32(s, a, *v):
        s.w(a, struct.pack(f"<{len(v)}I", *(x & 0xFFFFFFFF for x in v)))


def pose(e, tag):
    for i in range(6):
        c = M.Car(e, i)
        p = c.v(c.b + 0x580)
        w0 = c.p[0]
        n = c.v(w0 + 0x74)
        q = c.v(w0 + 0x94)
        print(
            tag,
            i,
            "height of the origin over the plane of wheel 0 %.5f"
            % sum((p[k] - q[k]) * n[k] for k in range(3)),
            "y",
            *("%.5f" % c.g(x + 4) for x in c.p[:4]),
            "spring",
            *("%.1f" % c.g(W + 0xF0) for W in c.W),
            "speed %.4f gear %d" % (c.g(c.st + 0x234), e.r(c.m + 0x11, 1)[0]),
            "gap",
            *("%.3f" % c.g(x + 0xE4) for x in c.p[:2]),
        )


def main():
    n = int(sys.argv[1])
    track = sys.argv[2] if len(sys.argv) > 2 else "JAPBF"
    stat = collections.defaultdict(lambda: [0, 0, ""])
    seen = collections.defaultdict(set)
    with Game(n) as g:
        g.unlock_all()
        g.race(track, car="CAPRI_RS2600_EV", mode="RACING", laps=2, ai=5)
        e = Live(g)
        g.freeze()
        print(g.where())
        pose(e, "before GO")
        g.wait_go()
        pose(e, "GO")
        g.handover()
        print(
            "control word %#x" % g.fpcw,
            "S",
            e.rf32(0x5948C8),
            "1/S",
            e.rf32(0x5948D0),
            "T",
            e.rf32(0x8E3550),
        )
        for k in range(16):
            g.step(45)
            for i in range(6):
                c = M.Car(e, i)
                seen["wind"].add(c.v(c.st))
                seen["extra grip"] |= {c.g(W + 0xB4) for W in c.W}
                seen["0x5948f8"].add(c.g(0x5948F8))
                seen["surfaces"] |= {e.r(p + 0x106, 1)[0] for p in c.p[:4]}
                seen["probe"] |= {round(c.g(p + 0xE4), 1) for p in c.p[:4]}
                for t, port, fn, a in (
                    (
                        "tyre",
                        lambda m, c=c, k=k: M.tyre(m, c, k & 3),
                        0x4FF9D0,
                        dict(eax=c.ph, edx=c.p[k & 3]),
                    ),
                    (
                        "contact_x",
                        lambda m, c=c: M.contact_x(m, c),
                        0x5101D0,
                        dict(eax=c.m),
                    ),
                    (
                        "steer",
                        lambda m, c=c: M.steer(m, c, c.g(c.m + 0x44), c.m + 0xCC),
                        0x50F320,
                        dict(eax=c.m, stack=[e.ru32(c.m + 0x44), c.m + 0xCC]),
                    ),
                    (
                        "ackermann",
                        lambda m, c=c: M.ackermann(m, c, c.m + 0xCC),
                        0x50F870,
                        dict(eax=c.m, stack=[0, c.m + 0xCC]),
                    ),
                    (
                        "camber",
                        lambda m, c=c: M.camber(m, c),
                        0x50E940,
                        dict(eax=c.m, stack=[0, g.scratch(16)]),
                    ),
                    (
                        "antiroll",
                        lambda m, c=c: M.antiroll(m, c),
                        0x50F100,
                        dict(eax=c.m),
                    ),
                    ("skid", lambda m, c=c: M.skid(m, c), 0x510B50, dict(eax=c.m)),
                    (
                        "publish",
                        lambda m, c=c: M.publish(m, c),
                        0x512AD0,
                        dict(eax=c.m),
                    ),
                ):
                    m = M.Mem(e)
                    port(m)
                    force = {x: e.r(x, 16) for x in (c.b + 0x490, c.b + 0x440)}
                    g.call(fn, **a)
                    q = stat[t]
                    for x, v in m.o.items():
                        o = e.ru32(x)
                        q[0] += 1
                        if o != v and (o | v) & 0x7FFFFFFF:
                            q[1] += 1
                            q[2] = (
                                f"{M.k_name(M.K.regions(e, c.ph) + [('model', c.m, 0x160)], x)} port {v:#x} original {o:#x}"
                            )
                    [e.w(x, d) for x, d in force.items()]
        for t, q in stat.items():
            print(f"{t:10s} {q[0]:6d} values, {q[1]} differ {q[2]}")
        for t, q in seen.items():
            print(t, sorted(q))


if __name__ == "__main__":
    main()
