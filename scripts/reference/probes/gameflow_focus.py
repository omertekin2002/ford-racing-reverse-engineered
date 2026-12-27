#!/usr/bin/env python3
"""The window loses and gets the focus in every state of the program, and how long the start of a race takes, in the running original.

  gameflow_focus.py N OUT.json [REFRESH]

REFRESH: refresh rate of the display that the game is told (0x5b3488); the harness has 60 Hz.

What the plugin does when the focus goes (P:c880: 0x499eb0) and comes back (the routine in [0x58c878], once) is called on the game's own thread.
The race runs without drawing, so that a pass takes its 16.5 ms (the pages do their work while they draw): `pass` counts them. Each line: what was done, and stage, page, race state, pause, time scale, demo, render set and
game time after it. `timing`: race state, countdown started, game time, passes and row of the frame table at each change. `ticks`: game time,
row and real time of each tick before GO."""

import json
import os
import struct
import sys
import threading
import time

from os.path import abspath, dirname, join

sys.path.insert(0, join(dirname(abspath(__file__)), ".."))
from navigate import GF, SES, B, Game

LOST, CALLBACK = 0x499EB0, 0x58C878


def state(g):
    s = g._u(SES)
    f = g._u(GF)
    return {
        "stage": g._u(f + 0xBA0),
        "module": g._u(f + 0xBA8),
        "raceState": g._u(f + 0xC10),
        "show": g._u(f + 0xC00),
        "paused": bool(s and g._u(g._u(s + 4) + 0x50)),
        "scale": g._f(0x8E3544),
        "demo": bool(g._u(0x8D9780)),
        "race": bool(s),
        "game_time": g._f(0x5917C4),
        "back": g._u(CALLBACK),
        "pass": g._u(B + 4),
    }


def main():
    n, out = sys.argv[1], sys.argv[2]
    log, timing, lengths, done = [], [], [], threading.Event()

    def note(what):
        s = state(g)
        log.append({"what": what} | s)
        print(what, s, flush=True)

    def off_and_on(what, again=1.0):
        note(what)
        g.call(LOST)
        time.sleep(0.3)
        note("off")
        time.sleep(again)
        note("still off")
        back = g._u(CALLBACK)
        if back:
            g.call(back)
            g.w32(CALLBACK, 0)
        time.sleep(0.5)
        note("on")

    def watch():
        """Writes down each change of race state and of "countdown started" (session +0x60 bit 0). With a file of its own: the other thread seeks in its."""
        last, f = None, os.open(f"/proc/{g.pid()}/mem", os.O_RDONLY)

        def u(a, t="I"):
            return struct.unpack("<" + t, os.pread(f, 4, a))[0]

        while not done.is_set():
            try:
                s = u(SES)
                now = u(u(GF) + 0xC10), bool(s and u(u(s + 4) + 0x60) & 1)
                if now != last:
                    last = now
                    timing.append([*now, u(0x5917C4, "f"), u(B + 4), u(0x592C10)])
                t = u(0x5917C4, "f")
                if now[0] == 6 and (not lengths or t != lengths[-1][0]):
                    lengths.append([t, u(0x592C10), time.time()])
            except (OSError, struct.error):
                pass
            time.sleep(0.0005)
        os.close(f)

    def follow(until):
        g.wait(lambda: g._u(SES), 60, "race")
        g.drawing(False)
        g.wait(lambda: g._u(g._u(GF) + 0xC10) == until, 60, f"race state {until}")

    def keys(*names):
        g.drawing()
        for key in names:
            g.key(key + ":0.2")
            time.sleep(0.8)

    def play():
        off_and_on("menu")
        keys("Up", "Return")  # QUICK RACE
        follow(6)
        time.sleep(1.0)
        off_and_on("intro")
        follow(3)
        time.sleep(1.0)
        off_and_on("race")
        keys("Return")
        note("continue")
        keys("Escape")
        off_and_on("paused")
        keys("Down", "Return", "Left", "Return")  # RESTART
        follow(6)
        follow(3)  # the whole intro and countdown
        keys("Escape", "Down", "Return", "Left", "Return")
        follow(6)
        time.sleep(0.4)
        g.key("Return:0.05")
        time.sleep(1.0)
        off_and_on("countdown")
        follow(3)
        keys("Escape", "Up", "Return", "Left", "Return")
        g.wait(lambda: g.module == 0x3A, 20, "results")
        time.sleep(1.0)
        off_and_on("results")

    with Game(n, index=0) as g:
        if len(sys.argv) > 3:
            g.w32(0x5B3488, int(sys.argv[3]))
        watcher = threading.Thread(target=watch)
        watcher.start()
        try:
            play()
        finally:
            done.set()
            watcher.join()
    for line in timing:
        print(*line)
    with open(out, "w") as f:
        json.dump({"log": log, "timing": timing, "ticks": lengths}, f, indent=1)


if __name__ == "__main__":
    main()
