#!/usr/bin/env python3
"""Checks of cup round places, ESC, the reward chain and the COMPETITION CUP line in the live original.
progression_check.py N OUTDIR overtake | racing | late | chain | esc | last | restart | held
last: the last round of cup 14 not finished, second in the end. restart: a won cup saved, then its details after a new start. held: C held on the main menu: do the
arrows move the cursor, does Return leave the page in the middle of the cheat?"""

import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from progression_live import L


def begin(live):
    live.r.start(size="640x480")
    live.wait(lambda: live.mod() in (0x3E, 0x13))
    time.sleep(3)
    if live.mod() == 0x3E:
        live.r.key("Return")
        time.sleep(1.5)
    if live.mod() == 12:
        live.r.key("Return")
    live.go(0x13)
    live.r.key("Return")
    live.go(0x3D)
    live.say(live.points(), live.cup())


def cupcar(live, keys):
    b = 0x8D99EC + live.i(0x8D9830) * 0x1DC
    [live.w(b + 4 * i, 1) for i in range(1, 5)]  # help boxes seen
    live.r.key("Return")
    live.go(7)
    time.sleep(1)
    live.shot("cmpsl")
    for k in keys:
        live.r.key(k)
        time.sleep(0.6)
    live.shot("chosen")
    live.r.key("Return")
    time.sleep(1.5)
    live.shot("after")
    if live.mod() == 7:
        live.r.key("Left", "Return")
        time.sleep(1.5)
    live.go(6)
    live.shot("cmpds")
    live.r.key("Return")
    live.go(5)
    live.shot("car")


def torace(live):
    for _ in range(25):
        if live.gf(0xC10) == 3 and live.gf(0xBA0) == 0xF:
            break
        if live.mod() in (5, 0x43, 0x42) and live.gf(0xBA0) == 0x18:
            live.r.key("Return")
        time.sleep(1.5)
    live.wait(lambda: live.gf(0xC10) == 3 and live.gf(0xBA0) == 0xF, 60)
    time.sleep(1)


def quit_race(live):
    """END RACE; again if a slow machine lost a key."""
    for _ in range(4):
        end_race(live)
        if live.mod() == 0x3A:
            return


def end_race(live):
    def paused():
        return live.gf(0xBA0) == 0x18 and live.mod() == 0x35 and live.u(0x591A80) == 4

    for _ in range(8):
        if paused():
            break
        live.r.key("Escape:.4")
        live.wait(paused, 4)
    time.sleep(2)
    live.r.key("Up:.4")
    time.sleep(2)
    live.shot("endrace")
    live.r.key("Return:.4")
    time.sleep(3)
    live.r.key("Left:.4")
    time.sleep(2)
    live.shot("question")
    live.r.key("Return:.4")
    live.go(0x3A, 25)


def press(live, key, m, n=12):
    """press until module m is open"""
    for _ in range(n):
        if live.mod() == m:
            break
        live.r.key(key)
        live.wait(lambda: live.mod() == m, 3)
    return live.go(m, 10)


def unlock(live, kind, idx):
    n = live.u(live.u(0x59170C) + 0x10)
    while live.u(n + 4) != kind:
        n = live.u(n + 0x10)
    a = live.u(n + 0x48) + idx * live.u(n + 0x44)
    live.r.write(a, bytes([live.r.get(a, "u8") | 1 << live.i(0x8D9830)]))


def behind(live, d):
    """does +0x1d8 still change while the results are open?"""

    def f():
        return (
            live.r.get(d + 0x1D8, "u8"),
            live.r.get(d + 0x1F4, "i32"),
            round(live.r.f32(d + 0x64), 4),
        )

    live.say("place, state, progress", f())
    time.sleep(4)
    live.say(f())
    old = live.u(d + 0x1F4)
    live.w(d + 0x1F4, 0 if old == 1 else 1)
    time.sleep(1.5)
    live.say("player state changed by hand ->", f())
    live.shot("results")


def after(live):
    for m in (0x44, 0x45, 0x16, 0x47):
        if m == 0x16 and live.gf(0x30) not in (1, 3):
            continue
        press(live, "Return", m)
        live.shot(f"m{m:02x}")
        live.say(live.cup())
    live.r.key("Escape")
    time.sleep(1.5)
    live.shot("ernd_esc")


def main():
    n, out, what = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    live = L(n, out)
    st = live.shot
    k0 = live.r.key
    live.r.key = lambda *ks, gap=0.4: k0(
        *[k if ":" in k else k + ":.25" for k in ks], gap=gap
    )  # slow frames lose short presses
    try:
        begin(live)
        if what == "held":
            live.r.key("Escape")
            live.go(0x13)
            keys = ["Up", "Down", "Left", "Right", "Left", "Down", "Up", "Right", "Down", "Up"]  # fmt: skip
            live.r.xdo("keydown", "c")
            time.sleep(0.6)
            live.r.key("Down", "Down")
            live.say("wrong keys", [live.i(0x591834 + 4 * j) for j in range(3)])
            live.shot("cursor")
            for i, k in enumerate(keys):
                live.r.key(k)
                live.say(k, live.mod(), [live.i(0x591834 + 4 * j) for j in range(3)])
                if i == 3:
                    live.r.key("Return")
                    time.sleep(3)
                    live.say("page", live.mod())
                    live.shot("page")
            live.r.xdo("keyup", "c")
            time.sleep(1)
            live.say([live.i(0x591834 + 4 * j) for j in range(3)], live.points())
            live.shot("held")
        if what == "last":
            slot = live.i(0x8D9830)
            pr, cup = 0x8D9960 + slot * 0x1DC, 0x8F9C20 + slot * 0xAC
            [live.w(pr + 0x8C + 4 * i, 1) for i in range(1, 5)]
            press(live, "Return", 7)
            time.sleep(1)
            for _ in range(13):
                live.r.key("Right")
                time.sleep(0.5)
            live.shot("cmpsl")
            press(live, "Return", 6)
            live.say(live.cup())
            # five rounds raced: the player second in all of them, rival 1 first, rival 2 third
            for k, places in enumerate(((2,) * 5, (1,) * 5, (3,) * 5, (4,) * 5, (5,) * 5, (6,) * 5)):  # fmt: skip
                live.w(cup + 0x1C + k * 0x18, *places)
            live.r.key("Escape")
            live.go(7)
            live.w(cup + 0xC, 5)
            time.sleep(1)
            live.shot("inprogress")
            press(live, "Return", 6)
            live.shot("cmpds")
            for _ in range(20):
                if live.gf(0xC10) == 3 and live.gf(0xBA0) == 0xF:
                    break
                if live.gf(0xBA0) == 0x18:
                    live.r.key("Return")
                time.sleep(2)
            live.wait(lambda: live.gf(0xC10) == 3 and live.gf(0xBA0) == 0xF, 60)
            time.sleep(1)
            quit_race(live)  # did not finish: sixth
            old = None
            for _ in range(60):
                m = live.mod()
                g = live.u(0x8D97A4) if m == 0x3B else 0
                if (m, g) != old:
                    time.sleep(1.5)
                    live.shot(f"m{m:02x}")
                    live.say("reward", (live.i(g), live.i(g + 4)) if g else None, live.points(), live.cup())  # fmt: skip
                    old = m, g
                if live.mod() == 7:
                    break
                live.r.key("Return")
                time.sleep(1.5)
        if what == "restart":
            # cup 14 won by hand and saved with the changed flag, which is read when the main menu closes; then the game starts again
            slot = live.i(0x8D9830)
            pr = 0x8D9960 + slot * 0x1DC
            unlock(live, 4, 14)
            live.w(live.u(pr + 0xAC) + 14 * 4, 1)
            [live.w(pr + 0x8C + 4 * i, 1) for i in range(1, 5)]
            live.r.key("Escape")
            live.go(0x13)
            live.w(live.u(0x5917B4) + 0xC98, 2)
            live.r.key("Return")
            time.sleep(10)
            live.shot("saved")
            live.r.stop()
            begin(live)
            press(live, "Return", 7)
            time.sleep(1)
            for _ in range(13):
                live.r.key("Right")
                time.sleep(0.6)
            live.shot("restarted")
            press(live, "Return", 6)
            time.sleep(1)
            live.shot("details")
            live.say(live.cup())
        if what == "esc":
            cupcar(live, ())
            live.r.key("Escape")
            time.sleep(2)
            st("car_esc")
            live.r.key("Escape")
            time.sleep(2)
            st("car_esc2")
            live.say(live.cup())
        if (
            what == "overtake"
        ):  # OVERTAKE cup round lost on the clock, ESC in the car select, positions behind the results screen
            cupcar(live, ["Right"] * 4)
            live.r.key("Escape")
            time.sleep(3)
            live.shot("car_esc")
            press(live, "Return", 5)
            live.r.key("Return")
            torace(live)
            d = live.car()
            live.say("racing", live.gf(0x30), "place", live.r.get(d + 0x1D8, "u8"))
            live.r.write(0x8E123C, struct.pack("<f", 0.05))
            live.go(0x3A, 20)
            live.say("results", [live.gf(0xC44 + 4 * i) for i in range(12)])
            behind(live, d)
            after(live)
        if (
            what == "racing"
        ):  # COLLECTED line, RACING round, warning box for another cup
            unlock(live, 4, 1)
            cupcar(live, ())
            live.r.key("Return")
            torace(live)
            d = live.car()
            live.w(d + 0x1F4, 1)
            live.w(0x8E12CC, 1)
            live.w(0x8E12E8, live.u(0x8E12EC))
            time.sleep(0.6)
            quit_race(live)
            live.say("results", [live.gf(0xC44 + 4 * i) for i in range(12)])
            behind(live, d)
            after(live)
            for _ in range(3):
                live.r.key("Down")
                time.sleep(0.5)
            live.shot("mainfocus")
            live.r.key("Return")
            time.sleep(1.5)
            live.shot("mainbox")
            live.r.key("Left")
            time.sleep(0.5)
            live.r.key("Return")
            live.go(7)
            live.shot("cmpsl2")
            live.r.key("Right")
            time.sleep(1)
            live.r.key("Return")
            time.sleep(2)
            live.shot("warning")
            live.r.key("Escape")
            time.sleep(1)
            live.shot("warning_esc")
            live.r.key("Return")
            time.sleep(1.5)
            live.shot("cancelled")
            live.say(live.cup())
            live.r.key("Return")
            time.sleep(1.5)
            live.r.key("Left")
            time.sleep(0.5)
            live.r.key("Return")
            time.sleep(3)
            live.shot("ok")
            live.say(live.cup())
        if (
            what == "late"
        ):  # which places count: those at the end of the race or those when the results are closed?
            cupcar(live, ["Right"] * 4)
            live.r.key("Return")
            torace(live)
            d = live.car()
            live.say("mode", live.gf(0x30))
            live.r.write(0x8E123C, struct.pack("<f", 0.05))
            live.go(0x3A, 20)
            live.say("results", [live.gf(0xC44 + 4 * i) for i in range(12)])
            behind(live, d)
            press(live, "Return", 0x44)
            live.shot("m44")
            live.say(live.cup())
        if (
            what == "chain"
        ):  # 27 tokens, 14 cups, 6 shields, theme 6 with 3 of 4 won; then 46_CONVERTIBLE won on HARD
            pr = 0x8D9960 + live.i(0x8D9830) * 0x1DC
            ch = live.u(pr + 0xB0)
            [live.w(pr + 0x8C + 4 * i, 1) for i in range(1, 5)]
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
                live.w(ch + 4 * c, 1)
                unlock(live, 10, c)
            for c in range(1, 15):
                unlock(live, 4, c)
            for c in (1, 2, 3, 4, 5, 7):
                unlock(live, 9, c)
            live.w(pr + 0x88, 3)
            live.r.key("Down")
            time.sleep(0.6)
            press(live, "Return", 2)
            time.sleep(1)
            live.r.key("Return")
            time.sleep(3)
            live.r.key("Return")
            live.go(0x17)
            live.shot("instr")
            live.r.key("Down")
            time.sleep(0.5)
            live.r.key("Return")
            torace(live)
            d = live.car()
            live.say("car", live.u(live.u(d + 0x208)))
            live.w(d + 0x1F4, 1)
            live.w(0x8E12CC, 1)
            live.w(0x8E12E8, live.u(0x8E12EC))
            time.sleep(0.6)
            quit_race(live)
            old = None
            for _ in range(45):
                m = live.mod()
                g = live.u(0x8D97A4) if m == 0x3B else 0
                if (m, g) != old:
                    time.sleep(1.5)
                    live.shot(f"m{m:02x}")
                    live.say(
                        "reward",
                        (live.i(g), live.i(g + 4)) if g else None,
                        live.points(),
                    )
                    old = m, g
                if m == 0x38:
                    break
                live.r.key("Return")
                time.sleep(1.5)
    finally:
        live.r.stop()


if __name__ == "__main__":
    main()
