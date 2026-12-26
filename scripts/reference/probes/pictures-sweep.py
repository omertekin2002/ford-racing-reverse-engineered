#!/usr/bin/env python3
"""Every track and every car once in the pictures of the running ORIGINAL: a race on each track that it can load, six cars to a race, so that each of the 148 cars is
there mostly several times. The intro's cameras show the grid, then come the countdown and a second and a half of the race. The pictures and states are those of
pictures-standard_live.py, and rust/crates/fr3-play/tests/race_pictures.rs compares them the same way (FR3_RACE_PICTURES=OUTDIR, test `by_hand`).

  ~/.local/share/fr3-tools/venv/bin/python pictures-sweep.py N OUTDIR [FIRST LAST [intro]]     races by number, 0 to 121; intro: only the cameras of the intro"""

import importlib.util
import os
import sys
import time

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
sys.path.insert(0, H)


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


live = load("pictures-standard_live")
sweep = load("race-sweep_races")


INTRO = "intro" in sys.argv
if INTRO:  # the film ends 170 ticks behind the state that it takes for the start of the race: that of the intro; nobody drives
    live.GO = 6
    live.races.humans = lambda x: ()


def spec(k):
    cars, roads = sweep.base_names("cars"), sweep.tracks()
    six = [cars[(6 * k + i * (1 + k // 25)) % len(cars)] for i in range(6)]
    return live.scene(
        roads[k],
        six[0],
        ticks=170 if INTRO else 90,
        laps=1,
        ai=six[1:],
        intro=True,
        camera=1 + k % 3,
        shots=(20, 70, 120, 170) if INTRO else (2, 90),
    )


def main():
    from navigate import Game

    n, out, *ends = [a for a in sys.argv[1:] if a != "intro"]
    first, last = map(int, ends or (0, len(sweep.tracks()) - 1))
    os.makedirs(out, exist_ok=True)
    left = [
        k for k in range(first, last + 1) if not os.path.exists(f"{out}/sweep_{k}.json")
    ]
    tried = set()
    while left:
        with Game(int(n), size="640x480", ttl=6500) as g:
            g.unlock_all()
            while left:
                k, begin = left[0], time.time()
                try:
                    live.capture(
                        g, f"sweep_{k}", spec(k), os.path.abspath(out), "640x480"
                    )
                    print(
                        f"  {spec(k)['race']['track']} {time.time() - begin:.0f} s",
                        flush=True,
                    )
                except (RuntimeError, OSError, AssertionError) as x:
                    print("FAILED", k, repr(x)[:300], flush=True)
                    if k not in tried:
                        tried.add(k)
                        break
                left.pop(0)


if __name__ == "__main__":
    main()
