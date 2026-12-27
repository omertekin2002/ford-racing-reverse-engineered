#!/usr/bin/env python3
"""Two-human results of the one-player modes, player 2's use of the RACELINE charge, and OVERTAKE's split HUD, in the running original.
usage: multiplayer_results.py INSTANCE OUTDIR [duel duellost raceline timeattack drafting skills seconds overtake ...]
overtake replaces the crashing call of the penalty banner (0x4f3121 -> 0x531e70) by NOPs in this instance's memory; every other case runs the exe as it is."""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from navigate import Game, MODES
import multiplayer_split as S

H = os.path.dirname(os.path.abspath(__file__))


def res(g, out, n):
    """the first two pages of RACE_RESULTS and the record behind them"""
    g.scripted(False)
    g.run()
    g.wait(lambda: g.module == 0x3A and g.stage == 0x18 and g.ui == 4, 60, "results")
    r = g._u(0x5917B4) + 0xC44
    d = struct.unpack("<19i", g.rd(r, 0x4C))
    f = struct.unpack("<19f", g.rd(r, 0x4C))
    print(
        n,
        "won",
        d[0],
        "finished",
        d[1:3],
        "humans",
        d[5],
        "places",
        d[10:12],
        "left %.2f target %.2f" % f[12:14],
        "best",
        [round(x, 3) for x in f[15:17]],
        "winner",
        d[18],
        flush=True,
    )
    g.passes(150)
    g.shot(f"{out}/{n}_p0.png")
    g.key("Return")
    g.passes(90)
    S.MM.dump(g, out, n + "_p1")


def start(g, mode, ai=4, laps=1):
    g.race(
        "BAYAF",
        car="COBRA",
        p2="SHELBY_SUPERSNAKE",
        ai=ai,
        laps=laps,
        mode=mode,
        flow=3,
        difficulty=2,
    )
    g.wait_go()
    g.scripted(True)
    g.step(60)


def menu(g, m):
    """modes 9 and 10 need the menus: gates and tokens are chosen by RACE_OPTIONS -> 0x49f590"""
    [g.setting(0x8C + 4 * i, 1) for i in range(1, 5)]
    g.screen("MULTIPLAYER_MODE", settle=1, flow=3, mode=MODES[m])
    g.w32(0x591BB4, m)
    g.screen("GAME_FLOW_MULTIPLAYER", settle=0.8, flow=3)
    g.key("Return")
    time.sleep(1.2)
    for _ in range(30):
        if [x["id"] for x in S.MM.T.tree(g.rd) if x["focus"]] == [f"BUTTON{m}"]:
            break
        g.key("Right:.15", gap=0.4)
    for _k in range(9):
        if g.module == 0x39 or g.stage != 0x18:
            break
        g.key("Return")
        time.sleep(1.4)
    for _ in range(4):
        if g.stage == 0x18 and g.race_state == 4:
            g.key("Return:.2")
            time.sleep(1.5)
    g.wait(lambda: g.stage == 0xF and g.race_state in (3, 6), 120, "race")
    g.freeze()
    g.wait_go()
    g.scripted(True)
    g.step(60)


def cars(g):
    c = [g.call(0x4F0900, p)[0] for p in (0, 1)]
    return [next(x for x in g.cars() if g._u(k + 4) == x[2]) for k in c]


def until(g, n=400):
    for i in range(n):
        if g.race_state != 3:
            return i
        g.step(1)
    print("no end after", n, "ticks")


def line(g, first, second):
    """car `first` crosses the finish line, `second` is far behind"""
    g.place(second, 0.5, 0, 5)
    g.place(first, 0.9995, 0, 40)
    return until(g)


def duel(g, out):
    start(g, "DUEL", laps=3)
    p1, p2 = cars(g)
    for k in range(3):
        for c in g.cars():
            if c != p1:
                g.place(c, k + 0.2, 0, 5)
        g.place(p1, k + 0.9995, 0, 40)
        g.step(40)
        print(
            "duel lap",
            k + 1,
            "rivals beaten",
            g._u(0x8E1128),
            "rivals now",
            g._u(0x8E1118),
            "over",
            g._u(0x8E1110),
            "state",
            g.race_state,
        )
    until(g)
    res(g, out, "duel")


def duellost(g, out):
    start(g, "DUEL", laps=3)
    p1, p2 = cars(g)
    [g.place(c, 0.3, 0, 5) for c in g.cars() if c not in (p1, p2)]
    line(g, p2, p1)
    res(g, out, "duellost")


def raceline(g, out):
    start(g, "RACELINE")
    p1, p2 = cars(g)
    g.wf(0x8E12A0, 3.0)
    g.place(p1, 0.2, 6, 20)
    g.place(p2, 0.3, 6, 20)
    g.step(5)
    g.wf(0x8E12A0, 3.0)
    print("charge before", g._f(0x8E12A0))
    for _k in range(50):
        g.controls(p2, throttle=1.0, boost=1)
        g.step(1)
    print(
        "player 2 held boost 50 ticks: charge",
        g._f(0x8E12A0),
        "model boost p1, p2",
        g._f(p1[0] + 0x74),
        g._f(p2[0] + 0x74),
        "bar state",
        g._u(0x8E12B0),
    )
    g.controls(p2)
    g.step(2)
    print("released: charge", g._f(0x8E12A0), "boost p2", g._f(p2[0] + 0x74))
    [g.place(c, 0.1, 0, 5) for c in g.cars() if c not in (p1, p2)]
    line(g, p1, p2)
    res(g, out, "raceline")


def timeattack(g, out):
    menu(g, 11)
    p1, p2 = cars(g)
    line(g, p1, p2)
    res(g, out, "timeattack")


def skills(g, out):
    menu(g, 9)
    g.wf(0x8E15AC, 0.3)
    until(g)
    res(
        g, out, "skills"
    )  # ends on the shared clock: a car placed past its gates never tests the lap trigger


def seconds(g, out):
    menu(g, 10)
    p1, p2 = cars(g)
    g.w32(0x8E1378, 0)
    line(g, p2, p1)
    res(g, out, "seconds")


def drafting(g, out):
    start(g, "DRAFTING")
    g.wf(0x8E10A0, 0.3)
    until(g)
    res(g, out, "drafting")


def overtake(g, out):
    old = g.rd(0x4F3121, 5)
    g.patch(0x4F3121, b"\x90" * 5, old)
    start(g, "OVERTAKE", ai=4)
    S.info(g)
    p1, p2 = cars(g)
    print("clock", g._f(0x8E123C), "overtakes", g._u(0x8E1224), "of", g._u(0x8E1228))
    g.scripted(True, True)
    g.step(3)
    g.shot(f"{out}/overtake_hud.png")
    g.wf(0x8E1240, 0.0)
    a = g._f(0x8E123C)
    g.place(p2, 0.4, 0, 20)
    g.place(p1, 0.6, 0, 20)
    g.step(2)
    ai = next(c for c in g.cars() if c not in (p1, p2) and g._u(c[2] + 0x11C) == 1)
    g.place(ai, 0.4 + 6 / 4097, 0, 5)
    b = g._f(0x8E123C)
    g.step(30)
    print(
        "player 2 hits an AI car: clock",
        a,
        b,
        "->",
        g._f(0x8E123C),
        "cooldown",
        g._f(0x8E1240),
    )
    g.wf(0x8E123C, 0.3)
    until(g)
    g.patch(0x4F3121, old, b"\x90" * 5)
    res(g, out, "overtake")


if __name__ == "__main__":
    out = sys.argv[2]
    os.makedirs(out, exist_ok=True)
    with Game(int(sys.argv[1])) as g:
        for c in (
            sys.argv[3:]
            or "duel duellost raceline timeattack drafting skills seconds overtake".split()
        ):
            try:
                print("==", c, flush=True)
                globals()[c](g, out)
            except (TimeoutError, StopIteration) as e:
                print(c, "ERR", repr(e), flush=True)
                g.shot(f"{out}/{c}_err.png")
