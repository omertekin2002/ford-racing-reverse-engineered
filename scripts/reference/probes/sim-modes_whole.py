#!/usr/bin/env python3
"""Whole races for rust/crates/fr3-sim/tests/sim-modes_whole.rs: from GO to a second after the end, nothing forced, in the original's own ticks. The AI drives the players' cars.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-modes_whole.py live N [NAME ...]     snapshots at GO of the running game: artifacts/reference/work/sim-modes/NAME (700 MB each: delete them when done)
  $PY sim-modes_whole.py run [NAME ...]        runs them in the emulator to the end and writes tests/data/sim-modes_whole_NAME.bin and .json
States: "start", then the tick number: ticks in which something ended or a car went out, the end of the race, a second later."""

import json
import os
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
WORK = R + "/artifacts/reference/work/sim-modes/"
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-modes_whole_"
FLOW, GAMEPLAY = 0x5917B4, 0x5924DC
RACES = dict(
    racing=dict(track="OVAL1F", car="GT90", mode="RACING", laps=2, ai=3, difficulty=3),
    boost=dict(track="OVAL1F", car="COBRA", mode="RACING_BOOST", laps=2, ai=5, difficulty=1),
    elimination=dict(track="OVAL1F", car="FR500", mode="ELIMINATION", laps=3, ai=5, difficulty=2),
    duel=dict(track="OVAL1F", car="GT90", mode="DUEL", laps=3, ai=["F150", "COBRA", "F150", "COBRA", "F150"], difficulty=1),
    timeattack=dict(track="OVAL1F", car="COBRA", mode="TIMEATTACK", laps=2, ai=0, flow=2, fr_type=3, difficulty=2),
    split=dict(track="OVAL1F", car="COBRA", p2="FR500", mode="ELIMINATION", laps=3, ai=4, flow=3, difficulty=2),
)


# block of the state of each mode (modes-standard.md)
BLOCKS = {1: (0x8E12C0, 0x34), 2: (0x8E12C0, 0x34), 3: (0x8E11D0, 0x4C), 5: (0x8E1110, 0xB4), 11: (0x8E1610, 0x24)}


def clear_old_blocks(s, mode):
    """The blocks of the races before this one keep pointers to cars that are gone."""
    for at, size in BLOCKS.values():
        if at != BLOCKS[mode][0]:
            s.wr(at, bytes(size))


def live(n, names):
    from navigate import Game

    with Game(n) as g:
        g.unlock_all()
        for name in names:
            g.race(**RACES[name])
            g.wait_go()
            g.freeze()
            print(name, g.snapshot(WORK + name), flush=True)


def run(name):
    from trace import Sim
    from world_dump import Dump
    # "boost_slow": the snapshot of "boost" with three substeps in a tick (22.5 frames per second)
    snapshot = WORK + name.removesuffix("_slow")
    s = Sim(snapshot, index=26 if name.endswith("_slow") else None)
    e = s.e
    flow, gameplay = s._u(FLOW), s._u(s._u(GAMEPLAY) + 4)
    mode = s._u(flow + 0x30)
    clear_old_blocks(s, mode)
    said = []
    text = {}
    e.watch(0x4F9630, lambda e: text.update(id=e.reg("eax")))
    e.watch(0x531E70, lambda e: said.append([s.n + 1, "banner", text["id"]]))
    e.watch(0x532090, lambda e: said.append([s.n + 1, "banner2", e.r(e.reg("edx"), 64).decode("utf-16le").split("\0")[0]]))
    e.watch(0x51D600, lambda e: said.append([s.n + 1, "say", e.reg("eax")]))
    e.watch(0x51CE20, lambda e: said.append([s.n + 1, "play", e.reg("eax")]))
    s.handover()
    d = Dump(snapshot)
    d.state("start", s.rd)
    cars = [c[2] for c in s.cars()]

    def key():
        return [s.rd(c + 0x1DA, 1)[0] for c in cars], [s._u(c + 0x1F4) for c in cars], s.e.ru32(flow + 0xC10)

    was, over = key(), 0
    laps = []
    while over < 60 and s.n < 12000:
        s.tick()
        now = key()
        if now != was:
            laps.append([s.n, *now])
            out = [c for c, (a, b) in enumerate(zip(was[1], now[1], strict=True)) if a != b and b != 0]
            if out or now[2] != was[2]:
                d.state(str(s.n), s.rd)
        was = now
        over += now[2] == 1
    d.state(str(s.n), s.rd)
    d.save(DATA + name + ".bin")
    results = list(struct.unpack("<19i", s.rd(flow + 0xC44, 0x4C)))
    with open(DATA + name + ".json", "w") as f:
        json.dump(dict(mode=mode, ticks=s.n, laps=laps, said=said, results=results, gameplay=s._u(gameplay + 0x33C)), f)
        f.write("\n")
    print(name, "ticks", s.n, "results", results, laps[-1], flush=True)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    if sys.argv[1] == "live":
        live(int(sys.argv[2]), sys.argv[3:] or list(RACES))
    else:
        for name in sys.argv[2:] or list(RACES):
            run(name)
