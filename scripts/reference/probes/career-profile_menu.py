#!/usr/bin/env python3
"""Opponents chosen by leaving the RACE_OPTIONS screen of the live original with the keyboard, and the lap record of a race that is driven to the line.
career-profile_menu.py N     writes rust/crates/fr3-career/tests/data/career-profile_menu.txt in the format of career-profile_races.py"""

import importlib.util
import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import names

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("races", H + "/career-profile_races.py")
races = importlib.util.module_from_spec(sp)
sp.loader.exec_module(races)

# car, track, mode, keys
# the last race is driven to the line
CASES = [
    ("FOCUS_WRC", "PACBR", "ELIMINATION", []),
    ("MODEL_A", "JAPAR", "RACELINE", ["Down", "Down", "Right"]),
    ("BRONCO_66", "ALASCR", "RACING_BOOST", ["Down", "Down", "Right", "Down", "Right"]),
    ("GT90", "TSPRING", "RELAY", []),
    ("COBRA_1999", "OVAL1F", "RACING", ["Left", "Left", "Down", "Left"]),
]


def main():
    out = []
    with races.Game(int(sys.argv[1])) as g:
        known = set(names("cars"))
        for car, track, mode, keys in CASES:
            assert car in known, car
            g.screen("RACE_OPTIONS", car=car, track=track, mode=mode)
            for k in keys:
                g.key(k)
            time.sleep(0.5)
            seed, count, field = (
                g._u(0x592620),
                struct.unpack("<i", g.rd(0x8DA8A8, 4))[0],
                g._u(0x8DA89C),
            )
            for _ in range(4):
                if g.stage == 0x18 and g.race_state == 4 and g.module == 0x39:
                    g.key("Return:.2")
                    time.sleep(1.5)
            g._loaded(True)
            row = races.look(g)
            # navigate.py adds the player without a livery, as no car page was used: he gets one like the rivals
            out.append(
                "|".join(
                    [
                        f"menu {mode}",
                        str(seed),
                        "collection",
                        *row,
                        f"{car}:0",
                        f"{field}:{count}",
                    ]
                )
            )
            print(out[-1], flush=True)
            if len(out) == len(CASES):
                out.append(drive(g, track, car))
                print(out[-1][:80], flush=True)
    path = races.R + "/rust/crates/fr3-career/tests/data/career-profile_menu.txt"
    open(path, "w").write("\n".join(out) + "\n")


def drive(g, track, car):
    """The AI drives the player's car over the line; the game itself stores the record."""
    before = races.table(g, track)
    name = (
        g.rd(0x8D9960 + g.profile * 0x1DC + 0x46, 64).decode("utf-16le").split("\0")[0]
    )
    human = g.cars()[0][2]
    g.scripted(True)
    g.handover()
    g.wait_go()
    lap = 0.0
    for _ in range(3000):
        g.step(10)
        lap = g._f(human + 0x1E8) or lap
        if g.race_state != 3:
            break
    return "|".join(
        [
            "laps",
            track,
            name,
            repr(lap),
            "0",
            before.hex(),
            races.table(g, track).hex(),
            f"{car} {car}",
        ]
    )


if __name__ == "__main__":
    main()
