#!/usr/bin/env python3
"""Snapshots of races of every kind in the live original, taken when a race has been made (race state 6, before its first tick), and from them the test data of
fr3-sim's race creation and whole ticks (rust/crates/fr3-sim/tests/data/sim-core_race_*.bin).

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-core_races.py live N [NAME ...]      snapshots of the races of RACES into artifacts/reference/work/sim-core/NAME (700 MB each: delete them when done)
  $PY sim-core_races.py images [NAME ...]      images: state "loaded" and the states after the ticks of TICKS, run in the emulator with the script of the race
  $PY sim-core_races.py drawn N                image of ticks of the live game
  $PY sim-core_races.py sweep N COUNT          all cars on COUNT tracks, for a comparison by hand
  $PY sim-core_races.py sound                  what the car sounds read
  $PY sim-core_races.py list
"""

import os
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
WORK = R + "/artifacts/reference/work/sim-core/"
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-core_race_"

THROTTLE = "0:t=1"
WEAVE = "0:t=1,430:s=0.35,470:s=-0.35,510:s=0,590:t=0;b=1,630:b=0;t=1;s=0.6,660:s=0;h=1,680:h=0;s=-0.5,720:s=0"
RACES = {
    "racing": (dict(track="JAPBF", car="COBRA", mode="RACING", laps=2, ai=5), WEAVE),
    "boost": (dict(track="FLORB", car="66_GT40", mode="RACING_BOOST", laps=1, ai=5, difficulty=3), THROTTLE + ",500:n=1"),
    "elimination": (dict(track="ALASBF", car="F150", mode="ELIMINATION", laps=2, ai=3, difficulty=1), WEAVE),
    "overtake": (dict(track="OVAL1F", car="FORD_GT", mode="OVERTAKE", laps=2, ai=5), THROTTLE),
    "duel": (dict(track="FUKUOKA", car="BOSS_302", mode="DUEL", laps=2, ai=5), THROTTLE),
    "drafting": (dict(track="OVAL2F", car="FORD_GT", mode="DRAFTING", laps=3, ai=5), THROTTLE),
    "raceline": (dict(track="JAPAR", car="COBRA", mode="RACELINE", laps=2, ai=4), WEAVE),
    "relay": (dict(challenge="OLD_2"), THROTTLE),
    "timeattack": (dict(track="PACAF", car="F150", mode="TIMEATTACK", laps=2, ai=0), WEAVE),
    "split": (dict(track="ENGAF", car="COBRA", p2="FORD_GT", mode="RACING", laps=2, ai=2, flow=3), THROTTLE),
    "skills": (dict(track="JAPBF", car="COBRA", mode="DRIVING_SKILLS", laps=1, ai=0), WEAVE),
    "seconds": (dict(track="JAPBF", car="COBRA", mode="SECONDS_OUT", laps=1, ai=0), WEAVE),
}
# the attract demo; other rows of the frame table: 1 (120 Hz) and 23 (two substeps in a tick)
RACES["demo"] = (dict(demo=True), "")
RACES["fast"] = (dict(track="JAPBF", car="COBRA", mode="RACING", laps=2, ai=5), THROTTLE + ",900:s=0.4,960:s=0")
RACES["slow"] = (dict(track="PACAF", car="F150", mode="RACING", laps=2, ai=5, difficulty=3), WEAVE)
ROWS = dict(fast=1, slow=23)
LATER = dict(fast=(1, 736, 1200))
# ticks of the live game with its pictures
DRAWN = (1, 60, 185, 260, 450)
# the intro ends with tick 182, GO is on tick 377
TICKS = (1, 183, 378, 700)


def start(g, race):
    if "challenge" in race:
        g.challenge(race["challenge"])
    elif "demo" in race:
        # the title page, and its idle time (0x590784) nearly over
        g.leave_race() if g.race_state != 4 else None
        g.run()
        g.screen("START")
        g.run()
        g.wf(0x590784, 60.5)
        # the stage stays that of the menu; the page is closed when the race is there
        g.wait(lambda: g._u(0x8D9780) == 1 and g.race_state == 2 and g.ui == 3, 60, "demo")
        g.freeze()
    else:
        g.race(**race)


def live(n, names):
    from navigate import Game

    with Game(n) as g:
        g.unlock_all()
        for name in names:
            start(g, RACES[name][0])
            print(name, g.snapshot(WORK + name), flush=True)


def drawn(n):
    """The race "racing" in the live game with its pictures, every tick one or more: what the renderer changes in the state."""
    from navigate import Game
    from world_dump import Dump

    with Game(n) as g:
        g.unlock_all()
        start(g, RACES["racing"][0])
        g.snapshot(WORK + "drawn")
        d = Dump(WORK + "drawn")
        d.state("loaded", g.rd)
        g.keyboard(False)
        done = 0
        for tick in DRAWN:
            g.step(tick - done)
            done = tick
            d.state(str(tick), g.rd)
        d.save(DATA + "drawn.bin")


def images(names):
    from trace import Sim, script
    from world_dump import Dump

    for name in names:
        ctl = script(RACES[name][1])
        s = Sim(WORK + name, index=ROWS.get(name))
        d = Dump(WORK + name)
        d.state("loaded", s.rd)
        ticks = LATER.get(name, TICKS)
        for i in range(max(ticks)):
            for human in [c for c in s.cars() if s._u(c[2] + 0x11C) == 5][:1]:
                s.controls(human, **ctl(i))
            s.tick()
            if i + 1 in ticks:
                d.state(str(i + 1), s.rd)
        d.save(DATA + name + ".bin")


def sweep(n, count):
    """All 148 cars, six in a race, on `count` tracks taken evenly from the 125, levels in turn: images WORK/sweep/NAME.bin with the states "loaded" and "500" (throttle held).
    `FR3_SWEEP=<that folder> cargo test --release -p fr3-sim --test sim-core_race sweep` compares them."""
    import shutil
    from navigate import Game, names
    from trace import Sim, script
    from world_dump import Dump

    cars, tracks = names("cars"), names("tracks")
    os.makedirs(WORK + "sweep", exist_ok=True)
    with Game(n) as g:
        g.unlock_all()
        for i in range(count):
            out = f"{WORK}sweep/{i:02}.bin"
            if os.path.exists(out):
                continue
            six = [cars[(6 * i + k) % len(cars)] for k in range(6)]
            track = tracks[i * len(tracks) // count]
            if track in ("DTOWN3F", "DTOWN3R"):  # the original crashes
                track = "DTOWN1F"
            print(i, track, six, flush=True)
            g.race(track, car=six[0], ai=six[1:], mode=("RACING", "ELIMINATION", "RACING_BOOST")[i % 3], laps=2, difficulty=i % 3 + 1)
            g.snapshot(WORK + "s")
            s, d, ctl = Sim(WORK + "s"), Dump(WORK + "s", fresh=True), script(THROTTLE)
            d.state("loaded", s.rd)
            for t in range(500):
                s.controls(next(c for c in s.cars() if s._u(c[2] + 0x11C) == 5), **ctl(t))
                s.tick()
            d.state("500", s.rd)
            d.save(out)
            shutil.rmtree(WORK + "s")


def sound():
    """What the car sounds read of the cars at the end of the image "slow": the numbers of audio-effects_passes.py."""
    import importlib.util
    import json
    from trace import Sim, script

    spec = importlib.util.spec_from_file_location("passes", os.path.dirname(os.path.abspath(__file__)) + "/audio-effects_passes.py")
    passes = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(passes)

    class Words(list):
        def u(self, *v):
            self.extend(x & 0xFFFFFFFF for x in v)

    ctl = script(RACES["slow"][1])
    s = Sim(WORK + "slow", index=ROWS["slow"])
    for i in range(700):
        s.controls(next(c for c in s.cars() if s._u(c[2] + 0x11C) == 5), **ctl(i))
        s.tick()
    out = {}
    for c in s.cars():
        words = Words()
        passes.car_state(s.e, words, c[2], s.scratch(64))
        out[s.rd(s._u(c[2] + 0x78), 1)[0]] = words
    d = s._u(s._u(s._u(s._u(0x8DB740 + 16) + 4)) + 4)  # data of the director
    ears = s._u(d + 0x74)
    with open(DATA + "sound.json", "w") as f:
        json.dump(dict(cars=[out[i] for i in sorted(out)], ears=list(struct.unpack("<24I", s.rd(ears, 96)))), f)


def main():
    if len(sys.argv) < 2 or sys.argv[1] == "list":
        sys.exit(__doc__ + "  ".join(RACES))
    if sys.argv[1] == "live":
        live(int(sys.argv[2]), sys.argv[3:] or list(RACES))
    elif sys.argv[1] == "sweep":
        sweep(int(sys.argv[2]), int(sys.argv[3]))
    elif sys.argv[1] == "sound":
        sound()
    elif sys.argv[1] == "drawn":
        drawn(int(sys.argv[2]))
    else:
        images(sys.argv[2:] or list(RACES))


if __name__ == "__main__":
    main()
