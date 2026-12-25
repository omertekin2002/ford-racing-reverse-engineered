#!/usr/bin/env python3
"""Live checks for docs/original/addons-plugin.md: race clock against real time, split-screen view angles, free camera reset, focus loss, wheel paging.
usage: addons-plugin_live.py INSTANCE [part ...]     parts: views_menu wheel clock freecam split focus (default all); SIZE=1280x720 sets the window"""

import os
import sys
import time
import struct
import traceback

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

H = os.path.dirname(os.path.abspath(__file__))

out = os.path.realpath(H + "/../../../artifacts/reference/work/addons-plugin-check")
os.makedirs(out, exist_ok=True)


def part(f):
    if sys.argv[2:] and f.__name__ not in sys.argv[2:]:
        return
    try:
        f()
    except Exception:
        traceback.print_exc()


with Game(int(sys.argv[1]), size=os.environ.get("SIZE", "640x480"), index=0) as g:
    D = (0x4AB485 + struct.unpack("<i", g.rd(0x4AB481, 4))[0]) - 0x100014D0

    def P(a):
        return a + D

    print(
        "plugin at",
        hex(P(0x10000000)),
        "refresh",
        g._u(0x5B3488),
        "layout flag code 4a1e40",
        g.rd(0x4A1E40, 6).hex(),
    )

    def views():
        return [
            (
                i,
                [round(x, 3) for x in g._f(0x8F3610 + 0x2C0 * i, 4)],
                g._f(0x8F3600 + 0x2C0 * i + 0x248, 3),
            )
            for i in range(6)
            if g._u(0x8F3600 + 0x2C0 * i)
        ]

    g.unlock_all()

    def wheel():
        g.screen("CAR_SELECT", car="COBRA")
        g.key("Return")
        time.sleep(3)

        def page():
            return (
                g._u(P(0x100A5490)),
                g._u(0x591AF0),
                g.rd(P(0x100C9808), 24).decode("utf-16le"),
            )

        print("car page", page())
        for v in (-1.0, -1.0, 1.0, 1.0):
            g.wf(0x590804, v)
            time.sleep(0.8)
            print("wheel", v, page())

    part(wheel)

    def views_menu():
        g.screen("CAR_SELECT", car="COBRA")
        g.key("Return")
        time.sleep(3)
        print(
            "car page view 0: rect",
            g._f(0x8F3610, 4),
            "hfov vfov near",
            g._f(0x8F3848, 3),
            "kind",
            g._u(0x8F38A0),
            "aspect",
            g._f(0x8F38B8, 2),
        )
        g.shot(out + f"/{g.size}_car.png")

    part(views_menu)

    def clock():
        g.race("JAPBF", car="COBRA", ai=5)
        g.wait_go(freeze=False)
        g.drawing(False)
        time.sleep(2)
        a, ta = g._f(0x5917C4), time.perf_counter()
        time.sleep(20)
        b, tb = g._f(0x5917C4), time.perf_counter()
        g.drawing()
        print(
            "row",
            g._u(P(0x100460C8)),
            "game",
            b - a,
            "real",
            tb - ta,
            "ratio",
            (b - a) / (tb - ta),
        )

    part(clock)

    def freecam():
        def st(t):
            return print(
                t,
                "on",
                g._u(P(0x100C95B4)),
                "pos",
                [round(x, 2) for x in g._f(P(0x100C9600), 3)],
                "yaw pitch roll",
                [round(x, 4) for x in g._f(P(0x100C95F4), 3)],
                "fov",
                g._f(P(0x100C960C)),
                "frozen",
                g._u(0x5948A8),
                "game cam",
                [round(x, 2) for x in g._f(0x8F3600 + 0x258 + 48, 3)],
                "far",
                g._f(0x515F1D),
            )

        if g.race_state != 3:
            g.race("JAPBF", car="COBRA", ai=5)
            g.wait_go(freeze=False)
            time.sleep(1)
        g.key("F7:0.3")
        time.sleep(0.7)
        st("F7")
        g.key("w:1.0")
        g.key("z:0.5", "Prior:0.3")
        st("W Z PgUp")
        g.key("F11:0.3")
        time.sleep(0.7)
        st("F11:0.3")
        g.key("F9:0.3")
        time.sleep(0.5)
        g.shot(out + "/f9.png")
        g.key("F9:0.3")
        g.key("F10:0.3")
        time.sleep(0.5)
        st("F10")
        g.key("F7:0.3")
        time.sleep(0.5)
        st("F7 again")

    part(freecam)

    def split():
        g.race("JAPBF", car="COBRA", p2="COBRA", ai=0, flow=3)
        g.wait_go(freeze=False)
        time.sleep(2)
        print("split views", views())
        g.shot(out + "/split.png")

    part(split)

    def focus():
        if g.race_state != 3 or g._u(0x8E3544) == 0:
            g.race("JAPBF", car="COBRA", ai=5)
            g.wait_go(freeze=False)
            time.sleep(1)
        print(
            "active",
            g._u(0x5878AC),
            "windowed",
            g._u(0x5B3470),
            "5b373c",
            g._u(0x5B373C),
            "callbacks",
            hex(g._u(0x58C874)),
            hex(g._u(0x58C878)),
            "scale",
            g._f(0x8E3544),
        )
        g.xdo("keydown", "Up")
        g.w32(P(0x10046184), 1)
        g.w32(0x5878AC, 0)
        time.sleep(1.5)
        print(
            "lost: scale",
            g._f(0x8E3544),
            g.where(),
            "active",
            g._u(0x5878AC),
            hex(g._u(0x58C878)),
        )
        g.xdo("keyup", "Up")
        g.w32(0x5878AC, 1)
        time.sleep(1.5)
        print("back: scale", g._f(0x8E3544), g.where(), hex(g._u(0x58C878)))
        g.shot(out + "/focus.png")
        if g._f(0x8E3544) == 0:
            g.key("Escape")
            time.sleep(1.5)
            print("esc", g._f(0x8E3544))

    part(focus)
