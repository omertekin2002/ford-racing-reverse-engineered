#!/usr/bin/env python3
"""The ghost of TIMEATTACK as it is drawn, in the running original: which livery it has, where its hubs stand, its lights, and that a replay shows it.
  ~/.local/share/fr3-tools/venv/bin/python sim-track_ghost_live.py INSTANCE OUTDIR [CHALLENGE] [LETTER]
A challenge with TIMEATTACK (TRACK_1, OLD_1, HATCH_4) is started; LETTER (1..12, `ui-race-setup.md` 3) is written over the letter that the car pages remember (gameflow
+0xc08). The player drives over the line and is taken to the end of the lap twice by his stored progress; then the same in the replay of that race."""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

n, out = int(sys.argv[1]), sys.argv[2]
file = sys.argv[3] if len(sys.argv) > 3 else "TRACK_1"
letter = int(sys.argv[4]) if len(sys.argv) > 4 else None


def nodes(g, v, base):
    """First hub and first wheel node of each wheel: x y z, angles."""
    o = []
    for w in range(4):
        hub = g._u(g._u(v + base + 4 + 0x1C * w))
        wheel = g._u(g._u(v + base + 8 + 0x1C * w))
        o.append([[round(x, 6) for x in g._f(p + 0x10, 7)] for p in (hub, wheel)])
    return o


def look(g, name):
    v = g.cars()[0][2]
    ghost = g._u(v + 0x88)
    if not ghost:
        return print(name, "no ghost")
    d = g._u(ghost + 4)
    drawn, own = g._u(d + 0xAC), g._u(v + 0xC4)
    print(
        name,
        "total %.4f" % g._f(v + 0x64),
        "playing",
        g._u(d + 0x120),
        "best",
        g._u(d + 0x124),
        "of",
        g._u(d + 0x12C),
        "index",
        g._u(d + 0x130),
        "shown",
        g._u(drawn + 0x70) & 1,
        "flags %x car %x" % (g._u(drawn + 0x70), g._u(own + 0x70)),
        "livery %x car %x" % (g._u(drawn + 8), g._u(own + 8)),
        "opacity %d" % (g._u(drawn + 0x70) >> 16 & 255),
        "pos",
        [round(x, 2) for x in g._f(d + 0x44, 3)],
        "car",
        [round(x, 2) for x in g._f(v + 0x44, 3)],
        flush=True,
    )
    return v, d


def lap(g):
    """Stored progress of the player: the last node of the lap. He walks over the line in the next ticks."""
    v = g.cars()[0][2]
    count = g._u(g._u(0x8F9E30) + 0x94)
    k = int(g._f(v + 0x64) // 1)
    u = struct.unpack("<f", struct.pack("<f", (count - 1) / count))[0]
    g.wr(v + 0x12, struct.pack("<h", count - 1))
    g.wf(v + 0x64, k + u, u, k + u, u)


def laps(g, tag, drive):
    def step(ticks):
        for _ in range(ticks):
            if drive:
                g.controls(g.cars()[0], throttle=0.6)
            g.step(1)

    for _ in range(1500):
        step(1)
        if g._f(g.cars()[0][2] + 0x64) > 0.004:
            break
    look(g, tag + " over the line")
    step(200)
    lap(g)
    step(30)
    look(g, tag + " lap 1")
    # beside the road at the line: the ghost drives away from there
    c = g.cars()[0]
    g.place(c, g._f(c[2] + 0x64) // 1 + 0.0035, 5.0)
    step(1)
    look(g, tag + " placed")
    step(90)
    look(g, tag + " ghost")
    if drive:
        v, d = look(g, tag + " nodes")
        print("ghost", *nodes(g, d, 0xB0), sep="\n  ")
        print("car", *nodes(g, v, 0x284), sep="\n  ")
    g.drawing(True)
    for i in range(6):
        g.step(2)
        g.shot(f"{out}/{tag}{i}.png")
        look(g, f"{tag} photo {i}")
        g.step(12)
    g.drawing(False)


os.makedirs(out, exist_ok=True)
with Game(n) as g:
    g.unlock_all()
    print("letters at program start", g.gf(0xC08), g.gf(0xC0C))
    if letter:
        g.w32(g._u(0x5917B4) + 0xC08, letter)
    g.challenge(file)
    p = g._u(0x5917B4)
    print(
        "letters",
        g.gf(0xC08),
        g.gf(0xC0C),
        "participant",
        g.rd(p, 0x30).hex(),
        "mode",
        g.gf(0x30),
    )
    look(g, "made")
    g.scripted()
    g.wait_go()
    laps(g, "race", True)
    # end of the race, then VIEW REPLAY: stage 0x19
    g.keyboard()
    g.run()
    g.call(0x49F120)
    g.wait(lambda: g.stage == 0x18 and g.ui == 4, 60, "results")
    g.w32(0x5917D8, 0x38)  # RACE_END: VIEW REPLAY, RETRY, EXIT with the cursor
    g.w32(0x591A80, 2)
    g.wait(lambda: g.module == 0x38 and g.ui == 4, 30, "race end")
    g.passes(90)
    g.key("Up", "Up", "Return")
    g.wait(lambda: g.stage == 0xF and g.race_state in (3, 6), 120, "replay")
    g.freeze()
    print(
        "replay request, mode",
        g._u(g._u(0x595260) + 8),
        g._u(g._u(0x595260) + 12),
        "speed of the program",
        g._f(0x8E3544),
    )
    g.drawing(False)
    laps(g, "replay", False)
