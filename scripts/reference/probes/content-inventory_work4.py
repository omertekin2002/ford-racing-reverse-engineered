#!/usr/bin/env python3
"""Plays challenge WORK_4 (WORKHORSES, F350) from the live menus to see what its unknown rival does.  content-inventory_work4.py INSTANCE OUTDIR"""

import sys
import os
import re
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from progression_live import L

live = L(int(sys.argv[1]), sys.argv[2])
r = live.r
r.env["WINEDEBUG"] = "-all,+seh"


def key(*k):
    for x in k:
        r.key(x + ":.18")
        time.sleep(0.7)


try:
    print("pid", r.start(size="640x480"))
    live.wait(lambda: live.mod() in (0x3E, 0x13))
    time.sleep(3)
    for _ in range(12):
        if live.mod() == 0x13:
            break
        key("Return")
        time.sleep(1.5)
    live.go(0x13)
    live.shot("main")
    key("Return")
    live.go(0x3D, 8)
    live.say("module", live.st())  # the menu opens on SINGLE PLAYER
    live.shot("single")
    key("Down", "Return")
    live.go(2)
    key("Return")
    time.sleep(1)
    live.shot("themes")  # Return closes the help box
    if live.u(0x8DA2A0) != 1:
        live.say("not on the theme page", live.u(0x8DA2A0))
    key(*["Down"] * 5)
    live.shot("workhorses")
    key("Return")
    live.wait(lambda: live.u(0x8DA2A0) == 3, 5)
    time.sleep(1)
    key("Right", "Right")
    live.shot("car")
    key("Return")
    live.go(0x17)
    live.shot("instructions")

    p = live.u(live.u(0x5917B4) + 0x48 + 0x44)
    while p:
        live.say(
            "participant",
            r.get(p, "str"),
            "car record",
            hex(live.u(p + 0x64)),
            "control",
            live.u(p + 0x48),
            "livery",
            live.u(p + 0x4C),
        )
        p = live.u(p + 0x68)
    key("Down")
    live.shot("race_row")
    key("Return")
    t = time.time()
    while time.time() - t < 15 and r.pid():
        try:
            live.say("state", live.st())
            if live.st()[:2] == (24, 23) and time.time() - t > 3:
                key("Return")
        except Exception as x:
            live.say("gone", x)
            break
        time.sleep(0.3)
    f0 = live.u(0x5879F4), live.u(0x592620)
    time.sleep(1)
    live.say("frame time and seed 1 s apart", f0, (live.u(0x5879F4), live.u(0x592620)))
    live.say("pid after", r.pid())
    r.shot(sys.argv[2] + "/after.png")
finally:
    r.stop()
    t = open(r.dir + "/wine.log", errors="replace").read()
    print(
        *[x[:200] for x in re.findall(r".*(?:c0000005|eip=|Unhandled|addr).*", t)][:14],
        sep="\n",
    )
