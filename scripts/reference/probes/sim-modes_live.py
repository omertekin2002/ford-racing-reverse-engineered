#!/usr/bin/env python3
"""Races of the running original, tick by tick, for rust/crates/fr3-sim/tests/sim-modes_live.rs: what the rules knew and did in every tick in which a car
completed a lap.   sim-modes_live.py INSTANCE [NAME ...]
The races are loaded by the game itself (grid, targets, opponents). After GO the AI drives the players' cars too; to make laps short a car is put on the road shortly before the
line when it has just crossed it. Nothing of the rules is touched. One of the races is in split screen for every mode that has rules for two."""

import json
import os
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
from navigate import Game  # noqa: E402

OUT = R + "/rust/crates/fr3-sim/tests/data/sim-modes_live.json"
FLOW, SESSION = 0x5917B4, 0x592278
BLOCKS = {1: (0x8E12C0, 0x34), 2: (0x8E12C0, 0x34), 3: (0x8E11D0, 0x4C), 5: (0x8E1110, 0xB4), 11: (0x8E1610, 0x24)}
# lead: the players are put on the road in front of the others; slow: laps to whose clock a minute is added
RACES = dict(
    racing=dict(mode="RACING", laps=2),
    racing_split=dict(mode="RACING", laps=2, ai=2, p2="FR500", flow=3, lead=True),
    boost_split=dict(mode="RACING_BOOST", laps=3, ai=1, p2="FR500", flow=3),
    elimination=dict(mode="ELIMINATION", laps=3),
    elimination_won=dict(mode="ELIMINATION", laps=3, lead=True),
    elimination_split=dict(mode="ELIMINATION", laps=3, ai=4, p2="FR500", flow=3, lead=True),
    duel=dict(mode="DUEL", laps=3),
    duel_won=dict(mode="DUEL", laps=3, lead=True),
    timeattack=dict(mode="TIMEATTACK", laps=3, ai=0, slow=[1, 2]),
    timeattack_record=dict(mode="TIMEATTACK", laps=4, ai=0, flow=2, fr_type=3, slow=[1, 3]),
)


class Watch:
    def __init__(w, g):
        w.g = g
        w.flow = g._u(FLOW)
        w.mode = g._u(w.flow + 0x30)
        w.cars = [g._u(c[1] + 0xC) for c in g.cars()]
        w.data = [g._u(c + 4) for c in w.cars]

    def car(w, d):
        """What the rules read and write in a car."""
        b = w.g.rd(d, 0x204)

        def u(o, t="i"):
            return struct.unpack_from("<" + t, b, o)[0]

        return dict(
            place=b[0x1D8],
            boosts=b[0x1D9],
            lap=b[0x1DA],
            control=u(0x11C),
            finish=u(0x1F4),
            best=u(0x1E8, "I"),
            time=u(0x1EC, "I"),
            last=u(0x1F0, "I"),
            burn=u(0x1E4, "I"),
            line=u(0x110, "I"),
        )

    def block(w):
        """The mode's block; pointers to cars become 0xCA000000 + grid index."""
        at, n = BLOCKS[w.mode]
        names = {c: 0xCA000000 + i for i, c in enumerate(w.cars)}
        return [names.get(x, x) for x in struct.unpack(f"<{n // 4}I", w.g.rd(at, n))]

    def row(w):
        return dict(cars=[w.car(d) for d in w.data], block=w.block())

    def order(w):
        """Grid indices in the order of the car updates (entity list 3)."""
        g = w.g
        e = g._u(g._u(g._u(0x8DB740 + 12) + 4))
        out = []
        while e:
            out.append(w.cars.index(e))
            e = g._u(g._u(e + 4) + 4)
        return out


def race(g, name, limit=4000):
    settings = dict(RACES[name])
    lead, slow = settings.pop("lead", False), settings.pop("slow", [])
    g.race("OVAL1F", car="COBRA", **settings)
    w = Watch(g)
    f = w.flow
    human = [i for i, d in enumerate(w.data) if g._u(d + 0x11C) == 5]
    players = [g._u(g._u(g._u(SESSION) + 4) + 0x1B4 + 4 * p) for p in range(2)]
    out = dict(
        name=name,
        mode=w.mode,
        laps=g._u(f + 0x10),
        humans=g._u(f + 0x20),
        flow=[g._u(f + 0xB90), g._u(f + 0xB98)],
        players=[w.cars.index(p) if p else -1 for p in players],
        updates=w.order(),
        start=w.row(),
        progress=[g._u(d + 0x64) for d in w.data],
        ticks=[],
    )
    assert len(human) == out["humans"]
    g.scripted()
    # intro: ticks until the countdown starts, countdown: until GO
    session = g._u(g._u(SESSION) + 4)
    n = [0, 0]
    while g.race_state == 6:
        g.step()
        n[g._u(session + 0x60) & 1] += 1
    out["intro"], out["countdown"] = n
    for i in human:
        g.w32(w.data[i] + 0x11C, 1)
    was = w.row()
    after = tick = 0
    while after < 3 and tick < limit:
        g.step()
        tick += 1
        now = w.row()
        # +0x110 changes when event 8 is sent
        if any(a["line"] != b["line"] for a, b in zip(was["cars"], now["cars"], strict=True)) or was["block"] != now["block"]:
            out["ticks"].append(dict(tick=tick, before=was["cars"], after=now, state=g.race_state, results=list(struct.unpack("<19i", g.rd(f + 0xC44, 0x4C)))))
        after += g.race_state == 1
        moved = False
        for i, c in enumerate(g.cars()):
            d = w.data[i]
            lap = g.rd(d + 0x1DA, 1)[0]
            if name == "duel_won" and i not in human:
                continue  # an opponent drives his lap, so the player leads at the line
            if g._u(d + 0x1F4) == 0 and g._f(d + 0x64) < lap - 0.5:
                back = 0.03 if lead and i in human else 0.06 + 0.012 * now["cars"][i]["place"]
                g.place(c, lap - back, -2.5 + 5 * (i % 2), 30.0)
                if lap in slow:
                    g.wf(d + 0x1EC, 60.0)
                moved = True
        was = w.row() if moved else now
    print(name, "intro", n, "race", tick, "ticks,", len(out["ticks"]), "with events; state", g.race_state, flush=True)
    return out


def main():
    names = sys.argv[2:] or list(RACES)
    done = {}
    if os.path.exists(OUT) and sys.argv[2:]:
        done = {r["name"]: r for r in json.load(open(OUT))}
    with Game(int(sys.argv[1])) as g:
        g.unlock_all()
        for name in names:
            done[name] = race(g, name)
            with open(OUT, "w") as out:
                out.write("[\n" + ",\n".join(json.dumps(r) for r in done.values()) + "\n]\n")


if __name__ == "__main__":
    main()
