#!/usr/bin/env python3
"""Two situations of a network race in which the running original locks itself up. It is the host here, the Rust game its guest.

  multiplayer_ends.py time N OUT      the 90 s after the first finisher run out while the original's pause menu is open
  multiplayer_ends.py focus N OUT     the original's window loses the focus in the race (0x499eb0 is called), then CONTINUE
N: instance number of the original; FR3_SAVE: a save file for the Rust game, as for multiplayer_live.py. About a minute each."""

import os
import struct
import sys
import time

import multiplayer_live as L
from navigate import Game

LAUNCH = "wait module=32 timeout=60; sleep 2; dump joined; key Return; sleep .5; dump ready\nwait raceState=6 timeout=90; sleep 1; dump grid\nwait raceState=3 timeout=90; dump go; sleep 2\n"


def state(g, tag):
    s = g._u(0x5917B4)
    L.log(
        tag,
        g.where(),
        "module",
        hex(g._u(s + 0xBA8)),
        f"time left {g._f(0x8E1774):.2f} scale {g._f(0x8E3544)} told {g._u(0x591348)} focus {L.focus(g)}",
        L.original_table(g),
        [
            (c["control"], round(c["progress"], 5), c["solid"])
            for c in L.original_cars(g)
        ],
    )


def seen(r, name):
    cars = r.dump(name)["cars"]
    L.log(
        "Rust",
        name,
        [
            (c["control"], round(c["progress"], 5), c["solid"], round(c["speed"], 1))
            for c in cars
        ],
    )


def time_out(g, r, out):
    r.dump("results")
    L.escape(g)
    state(g, "paused")
    g.w32(0x8E1774, struct.unpack("<I", struct.pack("<f", 0.5))[0])
    time.sleep(2)
    state(g, "time over")
    g.shot(out + "/over.png")
    for key in ("Return", "Down", "Escape", "Return"):
        g.key(key + ":0.3")
        time.sleep(1.5)
        state(g, key)
    g.shot(out + "/end.png")


def lost(g, r, out):
    me = next(x for x in g.cars() if g._u(x[2] + 0x11C) == 5)
    g.freeze()
    g.place(me, 0.05, 0, 30)
    g.run()
    time.sleep(0.3)
    g.call(0x499EB0)
    for i in range(2):
        time.sleep(1.5)
        state(g, "without the focus")
        seen(r, f"s{3 + 2 * i}")
    g.key("Return:0.3")
    for i in range(2):
        time.sleep(2)
        state(g, "CONTINUE")
        seen(r, f"s{9 + 3 * i}")


def main(what, n, out):
    os.makedirs(out, exist_ok=True)
    with Game(n, index=0) as g:
        L.network_menu(g)
        g.key("Return")
        g.wait(lambda: g.module == 0x1E and g.ui == 4, 20, "create")
        time.sleep(1)
        g.key("Return")
        g.wait(lambda: g.module == 0x20 and g.ui == 4, 30, "lobby")
        join = f"key Up; key Up; key Return\nwait module=75; sleep 1; key Return; type {L.address(g)}; key Return; key Down; key Return\n"
        script = L.TO_NETWORK + join + LAUNCH
        if what == "time":
            script += L.FINISH + "wait module=58; dump results; sleep 60\n"
        else:
            script += "".join(f"sleep 1; dump s{i}\n" for i in range(30))
        r = L.Rust(out + "/rust", script, L.address(g))
        try:
            r.dump("ready")
            time.sleep(1)
            L.go(g, "Down", "START_MATCH_BUTTON")
            g.key("Return")
            r.dump("grid")
            g.key("Return")
            r.dump("go")
            g.wait(lambda: g.race_state == 3, 60, "go")
            (time_out if what == "time" else lost)(g, r, out)
        finally:
            r.stop()


if __name__ == "__main__":
    main(sys.argv[1], int(sys.argv[2]), os.path.abspath(sys.argv[3]))
