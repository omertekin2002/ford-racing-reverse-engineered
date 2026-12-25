#!/usr/bin/env python3
"""The cameras of the running game, with its own keys and pictures, for rust/crates/fr3-sim/tests/sim-camera_live.rs.
  PY sim-camera_live.py N OUT.bin [split] [replay] [demo] [relay]
  PY sim-camera_live.py keep FILE OUT STEP[:LAST] ...
The files of the crate: sim-camera_live_split 3:7 6:1 7:2 11:2 13:2 15:2 16:2 18:2 19:1 20:2, sim-camera_live_replay 1:1 2:2 3:2 4:2 5:2 7:2 9:2 13:2.
Memory images of ticks that follow each other: "SCENE STEP i" for i = 0, 1, .. (keys that were read before a tick wait in the directors, so nothing else is needed).
split: a race on a split screen from the first tick of the intro: views of both players, looking behind, the end of the race; replay: the replay of a short one with F2 and F1.
demo: the attract demo until the car that it shows has changed.
relay: the hand-over at the end of the first lap, near which the car is put."""

import os
import shutil
import struct
import sys
import time
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
sys.path.insert(0, R + "/scripts/reference/probes")
from navigate import MODULES, SES, Game  # noqa: E402
from world_dump import Dump  # noqa: E402

WORK = R + "/artifacts/reference/work/sim-camera/live"


class Film:
    def __init__(s, g):
        s.g, s.count, s.dump = g, 0, None

    def begin(s):
        """What memory a world needs, asked anew for each race."""
        s.g.snapshot(WORK)
        d = Dump(WORK, fresh=True)
        shutil.rmtree(WORK)
        if s.dump:
            s.dump.ranges = d.ranges
        else:
            s.dump = d

    def skip(s, n):
        """Ticks without pictures: many times faster on a slow machine."""
        s.g.drawing(False)
        s.g.step(n)
        s.g.drawing(True)

    def ticks(s, scene, n=1):
        s.count += 1
        for i in range(n + 1):
            if i:
                s.g.step(1)
            s.dump.state(f"{scene} {s.count} {i}", s.g.rd)
        print(scene, s.count, flush=True)

    def press(s, scene, key, ticks=4):
        """A key goes down and up while the ticks run."""
        s.g.xdo("keydown", key)
        s.ticks(scene, ticks)
        s.g.xdo("keyup", key)
        s.g.step(3)


def split(g, f):
    g.race("ENGAF", car="COBRA", p2="FORD_GT", mode="RACING", laps=1, ai=2, flow=3)
    f.begin()
    f.ticks("intro")
    f.skip(90)
    f.ticks("intro")
    f.skip(84)
    f.ticks("intro", 8)
    f.press("countdown", "Return")
    f.press("countdown", "1")
    f.skip(150)
    g.xdo("keydown", "Up")
    g.xdo("keydown", "w")
    f.skip(60)
    f.ticks("race", 2)
    for key in ("Return", "Return", "1", "Return", "1", "1"):
        f.skip(25)
        f.press("race", key)
    for key in ("BackSpace", "Tab"):
        g.xdo("keydown", key)
        f.ticks("race", 4)
        f.skip(20)
        f.ticks("race")
        g.xdo("keyup", key)
        f.ticks("race", 4)
    f.skip(100)
    f.ticks("race")
    g.xdo("keyup", "Up")
    g.xdo("keyup", "w")
    f.skip(3)
    g.call(0x49F120)
    f.ticks("end", 2)
    g.step(130)  # the results behind it need the drawing
    f.ticks("end", 2)


def tap(g, key):
    """A key for two pictures, however long they take."""
    g.xdo("keydown", key)
    g.passes(2)
    g.xdo("keyup", key)
    g.passes(3)
    time.sleep(0.5)


def replay(g, f):
    """A short race, then VIEW REPLAY of the page behind the results."""
    g.race("ENGAF", car="COBRA", p2="FORD_GT", mode="RACING", laps=1, ai=2, flow=3)
    f.skip(300)
    g.xdo("keydown", "Up")
    g.xdo("keydown", "w")
    f.skip(500)
    g.xdo("keyup", "Up")
    g.xdo("keyup", "w")
    g.step(2)
    g.call(0x49F120)
    g.run()
    g.wait(lambda: g.stage == 0x18 and g.ui == 4, 60, "results")
    while MODULES.get(g.module) != "RACE_END":
        tap(g, "Return")
    g.wait(lambda: g.ui == 4, 60, "end")
    time.sleep(3)
    tap(g, "Up")
    tap(g, "Up")
    g.shot(OUT + "_end.png")
    tap(g, "Return")
    g.wait(lambda: g.stage == 0xF and g.race_state in (3, 6), 60, "replay")
    g.freeze()
    f.begin()
    f.ticks("replay", 2)
    for key in ("F2", "F2", "F1", "F2", "F2", "F1", "F2", "F1", "F2", "F2", "F2", "F2"):
        f.skip(30)
        f.press("replay", key)
    f.ticks("replay", 2)
    g.shot(OUT + "_replay.png")


def demo(g, f):
    g.leave_race() if g.race_state != 4 else None
    g.run()
    g.screen("START")
    g.run()
    g.wf(0x590784, 60.5)
    g.wait(lambda: g._u(0x8D9780) == 1 and g.race_state == 2 and g.ui == 3, 60, "demo")
    g.freeze()
    f.begin()
    f.ticks("demo", 2)
    for _ in range(40):
        f.skip(37)
        f.ticks("demo")


def relay(g, f):
    g.challenge("EURO_3")
    f.begin()
    f.skip(400)
    g.keyboard(False)
    player = g._u(g._u(SES) + 4) + 0x1B4
    first = g._u(player)
    human = next(c for c in g.cars() if g._u(c[2] + 0x11C) == 5)
    g.place(human, 0.97, speed=30)
    g.drawing(False)
    for _tick in range(1500):
        g.controls(human, throttle=1.0)
        before = [g.rd(a, n) for a, n in f.dump.ranges]
        g.step(1)
        if g._u(player) != first:
            break
    else:
        raise SystemExit("no hand-over")
    g.drawing(True)
    f.count += 1
    f.dump.states.append((f"relay {f.count} 0", before))
    f.dump.state(f"relay {f.count} 1", g.rd)
    f.ticks("relay", 6)
    f.skip(20)
    f.ticks("relay", 2)
    f.skip(27)
    f.ticks("relay", 10)


def keep(file, out, *wanted):
    """Copies the ticks "STEP" or "STEP:LAST" of a file: the test data of the crate."""
    raw = zlib.decompress(open(file, "rb").read()[4:])
    at = 8

    def word():
        nonlocal at
        at += 4
        return struct.unpack_from("<I", raw, at - 4)[0]

    def take(n):
        nonlocal at
        at += n
        return raw[at - n : at]

    states = []
    for _ in range(word()):
        name = take(word()).decode()
        states.append((name, [(word(), take(word())) for _ in range(word())]))
    d = Dump.__new__(Dump)
    first = states[0][1]
    d.ranges, d.states = [(a, len(x)) for a, x in first], []
    last = {k: int(n or 99) for k, _, n in (w.partition(":") for w in wanted)}
    for name, seg in states:
        _, step, i = name.split()
        if int(i) > last.get(step, -1):
            continue
        data = [bytearray(x) for _, x in first]
        for a, x in seg:
            k = next(k for k, (b, n) in enumerate(d.ranges) if b <= a < b + n)
            o = a - d.ranges[k][0]
            data[k][o : o + len(x)] = x
        d.states.append((name, [bytes(x) for x in data]))
    d.save(out)


def main():
    global OUT
    if sys.argv[1] == "keep":
        return keep(*sys.argv[2:])
    n, out, *scenes = sys.argv[1:]
    OUT = out.removesuffix(".bin")
    with Game(int(n)) as g:
        g.unlock_all()
        for scene in scenes:
            f = Film(g)
            try:
                globals()[scene](g, f)
            finally:
                f.dump and f.dump.save(out.replace(".bin", f"_{scene}.bin"))


if __name__ == "__main__":
    main()
