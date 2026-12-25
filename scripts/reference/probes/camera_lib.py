#!/usr/bin/env python3
"""Camera / mounting / director objects of the original on a snapshot (emu.py).
Usage: camera_lib.py SNAPSHOT        lists directors, cameras (in list order), mountings, state."""

import os
import sys
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

GROUP = "INVALID BONNET CHASE_HIGH CHASE_LOW DEBUG FINISH_LINE_REPLAY HILL_CLIMB INTRO LOOK_AHEAD MIRROR OUTRO REVERSE_BONNET REVERSE_CHASE SUBJECT_TRANSITION TV_CAR TV_TRACK".split()


class Cam:
    """Object handles are {u32 type; void *data}; list operations go through per-type tables, stride 0x68."""

    def __init__(s, e):
        s.e = e

    def d(s, o):
        return s.e.ru32(o + 4)

    def op(s, table, o, k):
        return s.e.call(s.e.ru32(s.e.ru32(o) * 0x68 + table + 4 * k), eax=o, edx=k).eax

    def first(s, o, k):
        return s.op(0x8DC9E0, o, k)  # first child in list k

    def next(s, o, k):
        return s.op(0x8DD950, o, k)  # next in list k

    def owner(s, o, k):
        return s.op(0x8DE8C0, o, k)  # owner of o in list k

    def session(s):
        return s.e.call(0x4EB320).eax

    def walk(s, o, k):
        p = s.first(o, k)
        while p:
            yield p
            p = s.next(p, k)

    def director(s):
        return s.first(s.session(), 5)

    def camera(s):
        return s.first(s.director(), 8)  # active primary camera

    def mounting(s, c):
        return s.first(c, 3)

    def subject(s):
        return s.first(s.director(), 6)  # car


def main():
    e = Emu(sys.argv[1])
    c = Cam(e)
    f = e.rf32
    u = e.ru32
    act = c.camera()
    for D in c.walk(c.session(), 5):
        d = c.d(D)
        print(
            f"director {D:x} data {d:x} player {u(d + 0x104)} active {u(d + 0x108)} k,damp {f(d + 0xA4)},{f(d + 0xA8)} lead {f(d + 0x94)} default {e.call(0x4E5CC0, eax=D).eax} subj {c.subject():x}"
        )
        for i, o in enumerate(c.walk(D, 7)):
            a = c.d(o)
            m = c.d(c.mounting(o))
            s = [u(m + x) for x in range(0xA8, 0xCC, 4)]
            print(
                i,
                "*" if o == act else " ",
                f"sub {u(a + 0xC):x} {GROUP[u(a + 0xAC)]:18} {e.r(a + 0x134, 32).split(bytes(1))[0].decode()!r:20} lvl {u(a + 0xA8)} sec {u(a + 0xB0)} vis {u(a + 0xCC)} base/spec {u(a + 0xC0)}{u(a + 0xC4)} t {f(a + 0xD4):.3f}/{f(a + 0xD0):.3f} fov {f(a + 0x10C):.3f} off",
                *(f"{x:g}" for x in f(a + 0x124, 4)),
                "mnt",
                *(f"{x:g}" for x in f(m + 0xCC, 4)),
                "scale",
                f(m + 0xA0),
                "shake",
                *(f"{x:g}" for x in (f(s[5], 5) if s[5] else ())),
                "zone %.4f %.4f" % f(a + 0xD8, 2),
            )


if __name__ == "__main__":
    main()
