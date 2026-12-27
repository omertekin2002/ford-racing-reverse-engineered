#!/usr/bin/env python3
"""Play a cup or a challenge in the live original with forced finishing places, logging every UI module and taking a picture of each.
  progression_live.py N OUTDIR cup COMP PLACE[,PLACE...]     progression_live.py N OUTDIR challenge KEYS   (KEYS: keys on CHALL.UI, e.g. Return+Return)
A place 0 leaves the race through the pause menu unfinished."""

import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

GF, SES = 0x5917B4, 0x592278


class L:
    def __init__(s, n, out):
        s.r = Ref(n)
        s.out = out
        os.makedirs(out, exist_ok=True)
        s.k = 0
        s.t0 = time.time()

    def u(s, a):
        return s.r.u32(a)

    def i(s, a):
        return s.r.get(a, "i32")

    def gf(s, o):
        return s.i(s.u(GF) + o)

    def mod(s):
        return s.gf(0xBA8)

    def st(s):
        return s.gf(0xBA0), s.mod(), s.gf(0xC10), s.u(0x591A80)

    def w(s, a, *v):
        s.r.write(a, struct.pack("<%dI" % len(v), *[x & 0xFFFFFFFF for x in v]))

    def say(s, *a):
        print(f"{time.time() - s.t0:7.2f}", *a, flush=True)

    def shot(s, tag):
        p = f"{s.out}/{s.k:02d}_{tag}.png"
        s.k += 1
        s.r.shot(p)
        s.say("shot", p, "state", s.st())

    def wait(s, f, t=60):
        t1 = time.time() + t
        while time.time() < t1:
            try:
                if f():
                    return True
            except (OSError, struct.error, TypeError):
                pass
            time.sleep(0.05)
        s.say("TIMEOUT", s.st())
        return False

    def go(s, m, t=60):
        ok = s.wait(lambda: s.mod() == m and s.u(0x591A80) == 4, t)
        time.sleep(1.2)
        return ok

    def car(s):
        return s.u(s.u(s.u(s.u(SES) + 4) + 0x1B4) + 4)

    def points(s):
        p = s.i(0x8D9830)
        b = 0x8D9960 + p * 0x1DC
        if p < 0:
            return "no profile yet"
        return dict(
            profile=p,
            points=s.i(b + 0xBC),
            rating=s.i(b + 0xC0),
            cups=[s.i(s.u(b + 0xAC) + 4 * i) for i in range(1, 15)],
            ch=[
                s.i(s.u(b + 0xB0) + 4 * i)
                for i in range(148)
                if s.i(s.u(b + 0xB0) + 4 * i)
            ],
            flags=[s.i(b + 0x8C + 4 * i) for i in range(5)],
        )

    def cup(s):
        b = 0x8F9C20 + s.i(0x8D9830) * 0xAC
        v = [s.i(b + 4 * i) for i in range(7)]
        return dict(
            active=v[0],
            car=v[1],
            comp=v[2],
            done=v[3],
            livery=v[4],
            pos=[[s.i(b + 0x1C + c * 24 + 4 * r) for r in range(6)] for c in range(6)],
            table=[(s.i(0x8F9BF0 + 8 * i), s.i(0x8F9BF4 + 8 * i)) for i in range(6)],
        )

    def race(s, place):
        s.wait(lambda: s.gf(0xC10) == 3 and s.gf(0xBA0) == 0xF, 90)
        time.sleep(1.5)
        s.say("racing", "mode", s.gf(0x30), "laps", s.gf(0x10))
        d = s.car()
        if place:  # finished = +0x1f4 1; order is by +0x68 inside equal +0x1f4 (modes-standard 4)
            s.w(d + 0x1F4, 1)
            s.w(0x8E12CC, 1)
            s.w(0x8E12E8, s.u(0x8E12EC))
            time.sleep(0.6)
        s.say("place now", s.r.get(d + 0x1D8, "u8"))
        s.shot("race")
        s.r.key("Escape")
        s.go(0x35)
        s.shot("pause")
        s.r.key("Up")
        time.sleep(0.5)
        s.r.key("Return")
        time.sleep(1.5)
        s.r.key("Left")
        time.sleep(0.5)
        s.r.key("Return")
        s.wait(lambda: s.mod() not in (0x35, 0x42), 15)
        return


def main():
    n, out, _what = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    live = L(n, out)
    print("pid", live.r.start(size="640x480"))
    try:
        live.wait(lambda: live.mod() in (0x3E, 0x13))
        time.sleep(3)
        live.say("start", live.st(), live.points())
        if live.mod() == 0x3E:
            live.r.key("Return")
            time.sleep(1.5)
            live.shot("title")
        if live.mod() == 12:
            live.r.key("Return")
        live.go(0x13)
        live.shot("main")
        live.r.key("Return")
        live.go(0x3D)
        live.shot("single")
        steps = sys.argv[4:]
        for a in steps:  # script: key names, shot:TAG, wait:MODULE, sleep:S, cup, points, race:PLACE, poke:ADDR:VALUE, to:MODULE, until:MODULE
            k, _, v = a.partition(":")
            if k == "shot":
                live.shot(v)
            elif k == "wait":
                live.go(int(v, 0))
            elif k == "sleep":
                time.sleep(float(v))
            elif k == "to":  # press Return until the module is M
                for _ in range(20):
                    if live.mod() == int(v, 0):
                        break
                    live.r.key("Return")
                    live.wait(lambda v=v: live.mod() == int(v, 0), 2.5)
                time.sleep(1.8)
            elif (
                k == "until"
            ):  # press Return and photograph every new module until module M (all of the end-of-race chain)
                for _ in range(60):
                    m = live.mod()
                    live.go(m, 5)
                    time.sleep(1.5)
                    live.shot(f"m{m:02x}")
                    live.say(live.cup())
                    if m == int(v, 0):
                        break
                    if live.mod() == m and m != 0xF:
                        live.r.key("Return")
                    live.wait(lambda m=m: live.mod() != m, 4)
            elif k == "cheat":  # on the main menu: hold C, type the sequence
                live.r.xdo("keydown", "c")
                time.sleep(0.4)
                live.r.key(
                    "Up",
                    "Down",
                    "Left",
                    "Right",
                    "Left",
                    "Down",
                    "Up",
                    "Right",
                    "Down",
                    "Up",
                    gap=0.25,
                )
                live.r.xdo("keyup", "c")
                time.sleep(1)
            elif k == "diff":
                live.w(0x8D9960 + live.i(0x8D9830) * 0x1DC + 0x88, int(v))
            elif k == "cup":
                live.say(live.cup())
            elif k == "points":
                live.say(live.points())
            elif k == "race":
                live.race(int(v))
            elif k == "poke":
                x, y = v.split(":")
                live.w(int(x, 0), int(y, 0))
            elif k == "fold":
                live.r.key(*v.split("+"))
            else:
                live.r.key(a)
                time.sleep(0.5)
            live.say(a, live.st())
    finally:
        live.r.stop()


if __name__ == "__main__":
    main()
