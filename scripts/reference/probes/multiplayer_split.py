#!/usr/bin/env python3
"""Split-screen races of the running original.
usage: multiplayer_split.py INSTANCE OUTDIR race            one race of two humans + 2 AI: state, views, catch-up, pause of both players, finish, results
       multiplayer_split.py INSTANCE OUTDIR end             whose view stays after the race
       multiplayer_split.py INSTANCE OUTDIR modes [1..11]   every mode started through the menus: options offered, grid, HUD picture
Keys used while driving are written straight into the control records (navigate.controls)."""

import sys
import os
import time
import struct
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from navigate import Game, MODES

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("mm", H + "/multiplayer_menus.py")
MM = importlib.util.module_from_spec(sp)
sp.loader.exec_module(MM)
Game._i = lambda g, a: struct.unpack("<i", g.rd(a, 4))[0]


def views(g):
    for p in range(2):
        for t in (0, 2):
            a = 0x8F3600 + p * 0x840 + t * 0x2C0
            d = g.rd(a, 0x2C0)

            def u(o, d=d):
                return struct.unpack_from("<I", d, o)[0]

            def f(o, d=d):
                return struct.unpack_from("<f", d, o)[0]

            print(
                f" view p{p} type{t} used={u(0)} on={u(0x29C)} rect={[round(f(o), 3) for o in (0x10, 0x14, 0x18, 0x1C)]} hfov={f(0x248):.7f} vfov={f(0x24C):.7f} near={f(0x250):.7f} mode={u(0x2A0)} fov2b4={f(0x2B4):.7f} asp={f(0x2B8):.4f}/{f(0x2BC):.4f} ring={u(0x23C)}"
            )


def info(g):
    gp = g._u(0x5917B4)
    print(
        " race",
        g.rd(gp, 16).split(b"\0")[0],
        "laps",
        g._u(gp + 0x10),
        "humans",
        g._u(gp + 0x20),
        "cars",
        g._u(gp + 0x28),
        "mode",
        MODES[g._u(gp + 0x30)],
        "flow",
        g._u(gp + 0xB90),
        "| one-player scenery flag",
        g._u(0x894CEC),
        "particle share",
        g._f(0x58FEF0),
        "views on",
        g._u(0x594B40),
        "difficulty",
        g._u(g._u(g._u(0x592278) + 4) + 0x7C),
    )
    for i, c in enumerate(g.cars()):
        s = g.state(c)
        n = g._u(c[2] + 0x208)
        print(
            f"  car{i}",
            g.rd(n + 3, 32).split(b"\0")[0].decode(),
            {
                k: (round(s[k], 6) if isinstance(s[k], float) else s[k])
                for k in (
                    "control",
                    "progress",
                    "off_line",
                    "line",
                    "place",
                    "lap",
                    "nboost",
                    "finish",
                )
            },
            "team",
            g._u(c[2] + 0x1DC),
            "catchup",
            round(g._f(c[0] + 0x78), 5),
        )


def shot(g, out, n, draw=True):
    g.shot(f"{out}/{n}.png")
    print("shot", n, g.where(), flush=True)


def drive(g, sec, ctl):
    t = time.time()
    while time.time() - t < sec:
        for i, k in ctl.items():
            g.controls(g.cars()[i], **k)
        g.step(1)


def race(g, out):
    g.race("JAPBF", car="COBRA", p2="MUSTANG_GTR", ai=2, laps=1, flow=3, difficulty=2)
    info(g)
    views(g)
    g.step(30)
    shot(g, out, "s0_intro")
    g.wait_go()
    g.scripted(True, True)
    info(g)
    views(g)
    g.step(2)
    shot(g, out, "s1_go")
    for _k in range(90):
        g.controls(g.cars()[0], throttle=1.0)
        g.controls(g.cars()[1], throttle=1.0)
        g.step(1)
    shot(g, out, "s2_drive")
    info(g)
    g.place(g.cars()[0], 0.30, 0, 20)
    g.place(g.cars()[1], 0.30 - 70 / 4407.4, 0, 20)
    g.step(3)
    info(g)
    shot(g, out, "s3_behind")
    g.place(g.cars()[1], 0.30 - 12 / 4407.4, 2, 20)
    g.place(g.cars()[0], 0.30, 0, 20)
    g.step(6)
    shot(g, out, "s4_marker")
    g.scripted(False)
    g.run()
    g.key("Escape")
    time.sleep(1.5)
    MM.dump(g, out, "s5_pause1")
    g.key("Return")
    time.sleep(1)
    print(g.where())
    for k in ("F1", "q", "Tab", "1"):
        g.key(k)
        time.sleep(0.6)
        if g.stage == 0x18:
            MM.dump(g, out, f"s6_pause2_{k}")
            g.key("Return")
            time.sleep(1)
        else:
            shot(g, out, f"s6_key_{k}")
    g.key("BackSpace:.1")
    g.key("Return")
    time.sleep(0.5)
    shot(g, out, "s7_view1")
    g.freeze()
    g.scripted(True, True)
    g.place(g.cars()[0], 0.9995, 0, 40)
    for _k in range(60):
        g.controls(g.cars()[1], throttle=0.5)
        g.step(1)
    shot(g, out, "s8_first_done")
    info(g)
    print(g.world())
    g.place(g.cars()[1], 0.9995, 0, 40)
    g.step(20)
    print(g.where())
    g.scripted(False)
    g.run()
    time.sleep(0.3)
    shot(g, out, "s9_end")
    views(g)
    for k in range(1, 7):
        time.sleep(2.5)
        MM.dump(g, out, f"t{k}")
        g.key("Return") if g.module != 0x38 else None
    r = g._u(0x5917B4) + 0xC44
    print(
        "results record",
        struct.unpack("<19I", g.rd(r, 0x4C)),
        [round(x, 3) for x in struct.unpack("<19f", g.rd(r, 0x4C))],
    )


def end(g, out):
    """Which player does the single view after the race follow? player 1 far from player 2, race ended by the exe's own function."""
    g.screen("GAME_FLOW_MULTIPLAYER", settle=0.8, flow=3)
    g.key("Return")
    time.sleep(
        1.2
    )  # race options of STANDARD RACE: the lowest and highest number of opponents
    for _ in range(30):
        if [x["id"] for x in MM.T.tree(g.rd) if x["focus"]] == ["BUTTON1"]:
            break
        g.key("Right:.15", gap=0.4)
    for _k in range(9):
        if g.module == 0x39:
            break
        g.key("Return")
        time.sleep(1.4)
    print("limits", g._i(0x8DA8AC), g._i(0x8DA894), "now", g._i(0x8DA8A8))
    g.key("Down", "Down", *["Left"] * 7)
    print("lowest", g._i(0x8DA8A8))
    MM.dump(g, out, "e_low")
    g.key(*["Right"] * 8)
    print("highest", g._i(0x8DA8A8))
    g.race("JAPBF", car="COBRA", p2="MUSTANG_GTR", ai=0, laps=1, flow=3)
    info(g)
    g.wait_go()
    g.place(g.cars()[0], 0.30, 0, 20)
    g.place(g.cars()[1], 0.60, 0, 20)
    g.step(5)
    g.call(0x49F120)
    g.step(5)
    views(g)
    s = g._u(0x592278)
    for p in (0, 1):
        d = g.call(0x4EBBB0, s, p)[0]
        print(
            " director",
            p,
            hex(d),
            "view on",
            g._u(g._u(d + 4) + 0x108),
            "tv",
            g._u(g._u(d + 4) + 0x44),
        )
    for p in (0, 1):
        c = g.call(0x4F0900, p)[0]
        print(
            " car of player",
            p,
            [round(g._f(g._u(c + 4) + 0x44 + 4 * i), 1) for i in range(3)],
        )
    print(
        " eye p0",
        [round(g._f(0x8F3600 + 0x258 + 0x30 + 4 * i), 1) for i in range(3)],
        "p1",
        [round(g._f(0x8F3600 + 0x840 + 0x258 + 0x30 + 4 * i), 1) for i in range(3)],
    )
    shot(g, out, "e0_after")


def modes(g, out, ms):
    for i in range(1, 5):
        g.setting(0x8C + 4 * i, 1)
    for m in ms:
        g.screen("MULTIPLAYER_MODE", settle=1, flow=3, mode=MODES[m])
        g.w32(0x591BB4, m)
        g.screen("GAME_FLOW_MULTIPLAYER", settle=0.8, flow=3)
        g.key("Return")
        time.sleep(1.2)
        for _ in range(30):
            if [x["id"] for x in MM.T.tree(g.rd) if x["focus"]] == [f"BUTTON{m}"]:
                break
            g.key("Right:.15", gap=0.4)
        for _k in range(9):
            if g.module == 0x39 or g.stage != 0x18:
                break
            g.key("Return")
            time.sleep(1.4)
        MM.dump(g, out, f"m{m}_ropt")
        for _ in range(4):
            if g.stage == 0x18 and g.race_state == 4:
                g.key("Return:.2")
                time.sleep(1.5)
        g.wait(lambda: g.stage == 0xF and g.race_state in (3, 6), 120, "race")
        g.freeze()
        info(g)
        g.step(1)
        g.wait_go()
        g.scripted(True, True)
        for _k in range(75):
            g.controls(g.cars()[0], throttle=1.0)
            g.controls(g.cars()[1], throttle=0.6)
            g.step(1)
        shot(g, out, f"m{m}_race")
        info(g)
        g.scripted(False)
        g.leave_race()


if __name__ == "__main__":
    n, out, what = int(sys.argv[1]), sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    with Game(n) as g:
        race(g, out) if what == "race" else end(g, out) if what == "end" else modes(
            g, out, [int(x) for x in sys.argv[4:]] or range(1, 12)
        )
