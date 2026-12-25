#!/usr/bin/env python3
"""Checks of cup round places, ESC, the reward chain and the COMPETITION CUP line in the live original.
progression_check.py N OUTDIR overtake | racing | late | chain | esc"""

import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from progression_live import L


def begin(l):
    l.r.start(size="640x480")
    l.wait(lambda: l.mod() in (0x3E, 0x13))
    time.sleep(3)
    if l.mod() == 0x3E:
        l.r.key("Return")
        time.sleep(1.5)
    if l.mod() == 12:
        l.r.key("Return")
    l.go(0x13)
    l.r.key("Return")
    l.go(0x3D)
    l.say(l.points(), l.cup())


def cupcar(l, keys):
    b = 0x8D99EC + l.i(0x8D9830) * 0x1DC
    [l.w(b + 4 * i, 1) for i in range(1, 5)]  # help boxes seen
    l.r.key("Return")
    l.go(7)
    time.sleep(1)
    l.shot("cmpsl")
    for k in keys:
        l.r.key(k)
        time.sleep(0.6)
    l.shot("chosen")
    l.r.key("Return")
    time.sleep(1.5)
    l.shot("after")
    if l.mod() == 7:
        l.r.key("Left", "Return")
        time.sleep(1.5)
    l.go(6)
    l.shot("cmpds")
    l.r.key("Return")
    l.go(5)
    l.shot("car")


def torace(l):
    for _ in range(25):
        if l.gf(0xC10) == 3 and l.gf(0xBA0) == 0xF:
            break
        if l.mod() in (5, 0x43, 0x42) and l.gf(0xBA0) == 0x18:
            l.r.key("Return")
        time.sleep(1.5)
    l.wait(lambda: l.gf(0xC10) == 3 and l.gf(0xBA0) == 0xF, 60)
    time.sleep(1)


def quit_race(l):
    for _ in range(8):
        if l.mod() == 0x35:
            break
        l.r.key("Escape")
        l.wait(lambda: l.mod() == 0x35, 2)
    l.go(0x35)
    l.r.key("Up")
    time.sleep(1.5)
    l.r.key("Return")
    time.sleep(3)
    l.r.key("Left")
    time.sleep(1.5)
    l.r.key("Return")
    l.go(0x3A, 30)


def press(l, key, m, n=12):
    """press until module m is open"""
    for _ in range(n):
        if l.mod() == m:
            break
        l.r.key(key)
        l.wait(lambda: l.mod() == m, 3)
    return l.go(m, 10)


def unlock(l, kind, idx):
    n = l.u(l.u(0x59170C) + 0x10)
    while l.u(n + 4) != kind:
        n = l.u(n + 0x10)
    a = l.u(n + 0x48) + idx * l.u(n + 0x44)
    l.r.write(a, bytes([l.r.get(a, "u8") | 1 << l.i(0x8D9830)]))


def behind(l, d):
    """does +0x1d8 still change while the results are open?"""
    f = lambda: (
        l.r.get(d + 0x1D8, "u8"),
        l.r.get(d + 0x1F4, "i32"),
        round(l.r.f32(d + 0x64), 4),
    )
    l.say("place, state, progress", f())
    time.sleep(4)
    l.say(f())
    old = l.u(d + 0x1F4)
    l.w(d + 0x1F4, 0 if old == 1 else 1)
    time.sleep(1.5)
    l.say("player state changed by hand ->", f())
    l.shot("results")


def after(l):
    for m in (0x44, 0x45, 0x16, 0x47):
        if m == 0x16 and l.gf(0x30) not in (1, 3):
            continue
        press(l, "Return", m)
        l.shot(f"m{m:02x}")
        l.say(l.cup())
    l.r.key("Escape")
    time.sleep(1.5)
    l.shot("ernd_esc")


def main():
    n, out, what = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    l = L(n, out)
    st = l.shot
    k0 = l.r.key
    l.r.key = lambda *ks, gap=0.4: k0(
        *[k if ":" in k else k + ":.25" for k in ks], gap=gap
    )  # slow frames lose short presses
    try:
        begin(l)
        if what == "esc":
            cupcar(l, ())
            l.r.key("Escape")
            time.sleep(2)
            st("car_esc")
            l.r.key("Escape")
            time.sleep(2)
            st("car_esc2")
            l.say(l.cup())
        if (
            what == "overtake"
        ):  # OVERTAKE cup round lost on the clock, ESC in the car select, positions behind the results screen
            cupcar(l, ["Right"] * 4)
            l.r.key("Escape")
            time.sleep(3)
            l.shot("car_esc")
            press(l, "Return", 5)
            l.r.key("Return")
            torace(l)
            d = l.car()
            l.say("racing", l.gf(0x30), "place", l.r.get(d + 0x1D8, "u8"))
            l.r.write(0x8E123C, struct.pack("<f", 0.05))
            l.go(0x3A, 20)
            l.say("results", [l.gf(0xC44 + 4 * i) for i in range(12)])
            behind(l, d)
            after(l)
        if (
            what == "racing"
        ):  # COLLECTED line, RACING round, warning box for another cup
            unlock(l, 4, 1)
            cupcar(l, ())
            l.r.key("Return")
            torace(l)
            d = l.car()
            l.w(d + 0x1F4, 1)
            l.w(0x8E12CC, 1)
            l.w(0x8E12E8, l.u(0x8E12EC))
            time.sleep(0.6)
            quit_race(l)
            l.say("results", [l.gf(0xC44 + 4 * i) for i in range(12)])
            behind(l, d)
            after(l)
            for _ in range(3):
                l.r.key("Down")
                time.sleep(0.5)
            l.shot("mainfocus")
            l.r.key("Return")
            time.sleep(1.5)
            l.shot("mainbox")
            l.r.key("Left")
            time.sleep(0.5)
            l.r.key("Return")
            l.go(7)
            l.shot("cmpsl2")
            l.r.key("Right")
            time.sleep(1)
            l.r.key("Return")
            time.sleep(2)
            l.shot("warning")
            l.r.key("Escape")
            time.sleep(1)
            l.shot("warning_esc")
            l.r.key("Return")
            time.sleep(1.5)
            l.shot("cancelled")
            l.say(l.cup())
            l.r.key("Return")
            time.sleep(1.5)
            l.r.key("Left")
            time.sleep(0.5)
            l.r.key("Return")
            time.sleep(3)
            l.shot("ok")
            l.say(l.cup())
        if (
            what == "late"
        ):  # which places count: those at the end of the race or those when the results are closed?
            cupcar(l, ["Right"] * 4)
            l.r.key("Return")
            torace(l)
            d = l.car()
            l.say("mode", l.gf(0x30))
            l.r.write(0x8E123C, struct.pack("<f", 0.05))
            l.go(0x3A, 20)
            l.say("results", [l.gf(0xC44 + 4 * i) for i in range(12)])
            behind(l, d)
            press(l, "Return", 0x44)
            l.shot("m44")
            l.say(l.cup())
        if (
            what == "chain"
        ):  # 27 tokens, 14 cups, 6 shields, theme 6 with 3 of 4 won; then 46_CONVERTIBLE won on HARD
            pr = 0x8D9960 + l.i(0x8D9830) * 0x1DC
            ch = l.u(pr + 0xB0)
            [l.w(pr + 0x8C + 4 * i, 1) for i in range(1, 5)]
            for c in (
                6,
                7,
                13,
                15,
                16,
                25,
                27,
                31,
                34,
                42,
                45,
                59,
                62,
                69,
                72,
                73,
                75,
                78,
                79,
                81,
                82,
                85,
                90,
                92,
                109,
                110,
                114,
            ):
                l.w(ch + 4 * c, 1)
                unlock(l, 10, c)
            for c in range(1, 15):
                unlock(l, 4, c)
            for c in (1, 2, 3, 4, 5, 7):
                unlock(l, 9, c)
            l.w(pr + 0x88, 3)
            l.r.key("Down")
            time.sleep(0.6)
            press(l, "Return", 2)
            time.sleep(1)
            l.r.key("Return")
            time.sleep(3)
            l.r.key("Return")
            l.go(0x17)
            l.shot("instr")
            l.r.key("Down")
            time.sleep(0.5)
            l.r.key("Return")
            torace(l)
            d = l.car()
            l.say("car", l.u(l.u(d + 0x208)))
            l.w(d + 0x1F4, 1)
            l.w(0x8E12CC, 1)
            l.w(0x8E12E8, l.u(0x8E12EC))
            time.sleep(0.6)
            quit_race(l)
            old = None
            for _ in range(45):
                m = l.mod()
                g = l.u(0x8D97A4) if m == 0x3B else 0
                if (m, g) != old:
                    time.sleep(1.5)
                    l.shot(f"m{m:02x}")
                    l.say("reward", (l.i(g), l.i(g + 4)) if g else None, l.points())
                    old = m, g
                if m == 0x38:
                    break
                l.r.key("Return")
                time.sleep(1.5)
    finally:
        l.r.stop()


if __name__ == "__main__":
    main()
