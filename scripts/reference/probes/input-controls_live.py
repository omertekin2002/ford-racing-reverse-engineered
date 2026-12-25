#!/usr/bin/env python3
"""Real key presses against the original, one main-loop pass at a time: which pass the input word, pedal targets and steering react.
usage: input-controls_live.py INSTANCE"""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game


def row(g, m, p):
    w = g._u(m + 4)
    st = g._u(p + 0x5C) if False else 0
    return (
        "%04x acT %.3g brT %.3g acc %.5f brk %.5f thr %.5f b %.5f hb %.4f steer %.4f gear %d eng %.3f"
        % (
            w & 0xFFFF,
            *g._f(m + 0x14, 2),
            *g._f(m + 0x20, 2),
            g._f(m + 0x30),
            g._f(m + 0x34),
            g._f(m + 0x38),
            g._f(m + 0x44),
            struct.unpack("b", g.rd(m + 0x11, 1))[0],
            g._f(m + 0x3C),
        )
    )


def main(n):
    with Game(n) as g:
        g.setting(0x1B4, 1)
        print(
            "mapping types",
            g._u(0x8D9B14),
            g._u(0x8D9B18),
            "controller types",
            g._u(0x8D9B0C),
            g._u(0x8D9B10),
            "vib/ff",
            g._u(0x8D9AC8),
            g._u(0x8D9AD0),
            "joy slots",
            g._u(0x8B67D4),
        )
        g.race("JAPBF", mode="RACING_BOOST", ai=1, manual=1)
        g.wait_go()
        g.step(5)
        m, p, car, st = g.cars()[0]

        def do(*acts, n=5):
            for a in acts:
                g.xdo(*a.split(":"))
            time.sleep(0.15)
            print("##", *acts)
            for i in range(n):
                g.step(1)
                print("  ", i + 1, row(g, m, p), "pause", g._u(0x8E3544))

        print("dt", g._f(0x8E3550))
        do(n=1)
        do("keydown:Up")
        do("keyup:Up")
        do("keydown:Down", n=3)
        do("keyup:Down", n=3)
        do("keydown:Left", n=3)
        do("keydown:Right", n=3)
        do("keyup:Right", n=3)
        do("keyup:Left", n=3)
        do("keydown:Right", n=3)
        do("keydown:Left", n=3)
        do("keyup:Right", n=3)
        do("keyup:Left", n=3)
        do("keydown:space", n=3)
        do("keyup:space", n=3)
        do("keydown:period", n=4)
        do("keyup:period", n=8)
        do("keydown:period", n=3)
        do("keyup:period", n=8)
        do("keydown:comma", n=4)
        do("keyup:comma", n=8)
        do("keydown:Control_R", n=4)
        do("keyup:Control_R", n=3)
        view = lambda: g._u(0x8D99CC + 0x80 + 0)
        print("camera", g._u(0x8D9960 + 0xEC))
        do("keydown:Return", n=3)
        do("keyup:Return", n=2)
        print("camera", g._u(0x8D9960 + 0xEC))
        print("-- modifier keys")
        do("keydown:Up", n=3)
        do("keydown:Shift_L", n=3)
        do("keyup:Up", n=4)
        do("keyup:Shift_L", n=3)
        do("keydown:Shift_R", "keydown:Up", n=3)
        do("keyup:Up", "keyup:Shift_R", n=3)
        print("-- others that must do nothing: W A D S E Q C")
        do("keydown:w", "keydown:a", "keydown:e", n=3)
        do("keyup:w", "keyup:a", "keyup:e", n=2)
        # user mapping with duplicates: BRAKE and ACCELERATOR on A, BOOST on P (reserved for pause)
        g.leave_race()
        g.run()
        slot = g.profile
        base = 0x8D14F0 + slot * 10000
        acts = [
            (10, 0x19),
            (9, 0x2D),
            (8, 0x2C),
            (7, 0xF),
            (6, 0x1F),
            (5, 0x2F),
            (4, 0x2E),
            (3, 2),
            (2, 0x1E),
            (1, 0x1E),
        ]
        g.w32(base, 1, 0, 0, 0, 0)
        for i, (a, k) in enumerate(acts):
            g.w32(base + 0x14 + i * 24, 0, 0, k, 0, a, 0)
        g.setting(0x1B4, 6)
        g.race("JAPBF", mode="RACING_BOOST", ai=1, manual=0)
        g.wait_go()
        g.step(5)
        m, p, car, st = g.cars()[0]
        print("-- user map, A = brake + accelerate, P = boost + pause")
        do("keydown:a", n=3)
        do("keyup:a", n=3)
        do("keydown:p", n=3)
        do("keyup:p", n=2)
        print(g.where())


if __name__ == "__main__":
    main(int(sys.argv[1]))
