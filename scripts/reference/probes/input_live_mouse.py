#!/usr/bin/env python3
"""The mouse in the running original: it does nothing on the title, not even to the idle clock, and a click ends the demo.
usage: input_live_mouse.py INSTANCE [BUTTON]     (use a new instance number: its game directory loses the saved game)"""

import os
import shutil
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import S, Ref

IDLE, DEMO, FLOW = 0x590784, 0x8D9780, 0x5917B4


def main(n):
    r = Ref(n)
    if not os.path.exists(r.game):
        shutil.copytree(f"{S}/fr3run", r.game, symlinks=True, copy_function=os.link)
    # without a saved game the title comes first
    shutil.rmtree(r.game + "/SAVEDATA/AUTOSAVE", ignore_errors=True)
    r.start(size="640x480")
    try:

        def say(text):
            stage, module = r.u32(r.u32(FLOW) + 0xBA0, 2)
            print(
                f"{text}: stage {stage:x} module {module:x} idle {r.f32(IDLE):.2f} demo {r.u32(DEMO)} left {r.f32(0x8D977C):.1f}",
                flush=True,
            )

        while r.f32(IDLE) == 0:
            time.sleep(0.5)
        time.sleep(1)
        say("title")
        for i in range(3):
            r.xdo("mousemove", 100 + 80 * i, 200)
            r.xdo("click", 1)
            time.sleep(0.4)
            say("  moved and clicked")
        r.write(IDLE, struct.pack("<f", 61))
        end = time.time() + 90
        while time.time() < end and not (r.u32(DEMO) and 0 < r.f32(0x8D977C) < 117):
            time.sleep(0.5)
        say("demo")
        r.xdo("mousemove", 300, 220)
        time.sleep(1)
        say("  moved")
        r.xdo("click", int(sys.argv[2]) if len(sys.argv) > 2 else 1)
        for _ in range(16):
            time.sleep(2)
            say("  clicked")
    finally:
        r.stop()


main(sys.argv[1])
