#!/usr/bin/env python3
"""Whole launches, a boost burn and manual gears of the original, offline: the exe's own game tick (trace.Sim, fpcw 0x1e7f) from a snapshot taken on the grid.
  python car-drivetrain_launch.py snap N DIR              make the snapshots DIR/A (RACING) and DIR/B (RACING_BOOST) with live instance N (COBRA, JAPBF, 5 AI; ~700 MB each)
  python car-drivetrain_launch.py launch|flat|boost|manual DIR [INDEX]     INDEX 13 = 0.0166 s (default), 1 = 0.0083 s
Run with ~/.local/share/fr3-tools/venv/bin/python."""

import sys
import os

sys.path.insert(0, os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/.."))


def snap(n, d):
    from navigate import Game

    for name, mode, dif in (("A", "RACING", 3), ("B", "RACING_BOOST", 1)):
        with Game(n) as g:
            g.race("JAPBF", car="COBRA", mode=mode, laps=2, ai=5, difficulty=dif)
            g.snapshot(f"{d}/{name}")


def start(d, index):
    import navigate
    from trace import Sim

    s = Sim(d, index)
    s.call(0x49EE70, eax=s.e.ru32(navigate.SES))
    return s  # 0x49ee70 = skip the intro


def run(
    d,
    index,
    hold,
    after,
    ticks,
    before=None,
    show=lambda k: False,
    msgs=None,
    manual=False,
):
    s = start(d, index)
    c = s.cars()[0]
    e = s.e
    m, car = c[0], c[2]
    go = None

    def f(o, b=m):
        return e.rf32(b + o)

    if manual:
        e.hook(
            0x4A1320, lambda e: 0
        )  # profile: manual gears (hook before the first tick: translated code ignores later hooks)
    if msgs is not None:
        e.hook(0x52D970, lambda e: msgs.append(hex(e.reg("edx"))))
    for i in range(3000):
        k = None if go is None else i - go
        s.controls(
            c,
            throttle=1.0
            if (hold(s.state(c)["rpm"]) if k is None else after(k))
            else 0.0,
            boost=int(k in (60, 61, 62) and d.endswith("B")),
        )
        if before and k is not None:
            before(s, m, k)
        s.tick()
        x = s.state(c)
        if go is None and s.world()["race_state"] == 3:
            go, k = i, 0
        if k is not None and show(k):
            print(
                f"| {k} | {x['gear']} | {x['clutch']:.4f} | {f(0x70):.4f} | {x['rpm']:.2f} | {f(0x88):.2f} | {f(0x98):.2f} | {f(0xA0):.2f} | {f(0xA8):.2f} | {f(0xAC):.3f} | {f(0xB0):.4f} | {f(0xE4):.3f} | {x['speed']:.4f} | {x['ss']} | {f(0x80):.4f} | {x['boost']:g} | {f(0x1E4, car):.4f} | {f(0x220, car):.4f} |"
            )
        if k is not None and k >= ticks:
            return go


HEAD = (
    "| tick | gear | eng | eff | rpm | Te | load | cs | Td | axrpm | ratio | ve4 | speed | ss | ssT | boost | boost timer | flame |\n"
    + "|---" * 18
    + "|"
)
if __name__ == "__main__":
    if sys.argv[1] == "snap":
        snap(int(sys.argv[2]), sys.argv[3])
        sys.exit()
    what, d, ix = sys.argv[1], sys.argv[2], int((sys.argv + ["13"])[3])
    A, B = d + "/A", d + "/B"
    if what == "launch":
        for lo in (5445, 5126, 6105, 6600, 3300):
            ms = []
            print(f"\nkey held while rpm < {lo}, then flat out; COBRA PEAK 5500")
            print(HEAD)
            go = run(
                A,
                ix,
                lambda r, lo=lo: r < lo,
                lambda k: True,
                3,
                show=lambda k: True,
                msgs=ms,
            )
            print("GO tick", go, "message", ms)
    elif what == "flat":
        print(HEAD)
        run(
            A,
            ix,
            lambda r: True,
            lambda k: True,
            400,
            show=lambda k: (
                k in (0, 1, 2, 3, 5, 10, 20, 40, 60, 80, 120, 160, 200, 240, 300, 400)
            ),
        )
    elif what == "boost":
        print(HEAD)
        run(
            B,
            ix,
            lambda r: True,
            lambda k: True,
            1000 if ix == 1 else 500,
            show=lambda k: (
                k in (59, 60, 61, 62, 100, 480, 481, 482, 483, 484, 902, 903, 904, 905)
            ),
        )
    elif what == "manual":

        def keys(s, m, k):
            a = {
                10: 0x496B90,
                11: 0x496BC0,
                90: 0x496B90,
                91: 0x496BC0,
                140: 0x496C00,
                141: 0x496C30,
            }.get(k)
            if a:
                s.e.call(a, eax=m)

        print(HEAD)
        run(
            A,
            ix,
            lambda r: r < 5445,
            lambda k: True,
            146,
            before=keys,
            manual=True,
            show=lambda k: k < 2 or 9 <= k < 24 or 89 <= k < 106 or k >= 139,
        )
