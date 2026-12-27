#!/usr/bin/env python3
"""Snapshots and recordings for audio-effects_passes.py, audio-effects_model.py and audio-effects_recording.py: races with the sound device of audio-effects_live.py (run its `setup` once).
  audio-effects_snapshots.py N DIR [NAME ...]
N must be a free instance number: starting an instance stops whatever runs under the same number.
DIR/one: six cars with boosts on JAPCF (moving objects); DIR/two: split screen there; DIR/zones: FLORB, whose reverb zones and one-shots are many.
DIR/rec0..2.wav with .json: 4 s of the original while it stands still in that race, and its channels at that moment.
With names, only these races (`MORE`), without recordings: other modes, one car, no human, no reverb, cars without a sound layer.
About 800 MB a snapshot: delete them when done."""

import importlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
L = importlib.import_module("audio-effects_live")


# track, arguments of Game.race, ticks after GO
MORE = dict(
    line=(
        "ALASBF",
        dict(car="F150", mode="RACELINE", ai=["ESCORT_RS", "FOCUS_WRC"]),
        80,
    ),
    alone=("PACAF", dict(car="ESCORT_RS", mode="TIMEATTACK", ai=0), 80),
    oval=(
        "OVAL1F",
        dict(
            car="MODEL_T",
            mode="OVERTAKE",
            ai=["TAURUS_STOCK_A", "SHELBY_GR1", "INDIGO"],
        ),
        80,
    ),
    boost=(
        "JAPCF",
        dict(
            car="F150",
            mode="RACING_BOOST",
            ai=["FOCUS_WRC", "GT90", "F350", "COBRA", "RS500_RALLY"],
        ),
        150,
    ),
    split=("FLORB", dict(car="ESCORT_RS", p2="F150", ai=["GT90"], flow=3), 60),
    # leaving this race with leave_race() crashes the game: the last one
    demo=("SPRING", dict(car=None, ai=["GT90", "THUNDERBIRD"]), 80),
)


def drive(g, ticks, humans=1):
    for _ in range(ticks):
        for c in g.cars()[:humans]:
            g.controls(c, 1.0)
        g.step(1)


def details(g):
    out = []
    em = g._u(0x5906CC)
    while em:
        e = g._u(em)
        ch = g._u(e + 0x30)
        while ch:
            out.append(
                dict(
                    name=g.rd(ch + 8, 64).split(b"\0")[0].decode(),
                    state=g._u(ch + 0x54),
                    kind=g._u(ch + 0x60),
                    volume=g._f(ch + 0x88),
                    pan=g._f(ch + 0x8C),
                    frequency=g._u(ch + 0x6C),
                    rate=g._u(ch + 0x70),
                    emitter=e,
                )
            )
            ch = g._u(ch + 0x9C)
        em = g._u(em + 8)
    return out


if __name__ == "__main__":
    n, out = int(sys.argv[1]), sys.argv[2]
    with L.Pulse() as p, L.SoundGame(n, p) as g:
        g.unlock_all()
        for name in [m for m in MORE if m in sys.argv[3:]]:
            track, race, ticks = MORE[name]
            g.race(track, **race)
            g.wait_go(400)
            drive(g, ticks, humans=int(bool(race["car"])))
            print(name, g.snapshot(f"{out}/{name}"), flush=True)
            if name != "demo":
                g.leave_race()
        if sys.argv[3:]:
            sys.exit()
        field = ["FOCUS_WRC", "COBRA", "F150", "GT70", "MODEL_T"]
        g.race("JAPCF", car="FORD_GT", mode="RACING_BOOST", ai=field)
        g.wait_go(400)
        drive(g, 60)
        print("one", g.snapshot(out + "/one"), flush=True)
        g.leave_race()
        g.race("JAPCF", car="FORD_GT", p2="FOCUS_WRC", ai=["F150"], flow=3)
        g.wait_go(400)
        drive(g, 40, humans=2)
        print("two", g.snapshot(out + "/two"), flush=True)
        g.leave_race()
        g.race("FLORB", car="FORD_GT", ai=["FOCUS_WRC", "COBRA"])
        g.wait_go(400)
        for i, ticks in enumerate((20, 70, 70)):
            drive(g, ticks)
            with open(f"{out}/rec{i}.json", "w") as f:
                json.dump(details(g), f)
            p.record(4, f"{out}/rec{i}.wav")
        print("zones", g.snapshot(out + "/zones"), flush=True)
