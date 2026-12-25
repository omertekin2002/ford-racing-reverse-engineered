#!/usr/bin/env python3
"""Plays challenge WORK_4 (WORKHORSES, F350) from the live menus to see what its unknown rival does.  content-inventory_work4.py INSTANCE OUTDIR"""

import sys
import os
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from progression_live import L

l = L(int(sys.argv[1]), sys.argv[2])
r = l.r
r.env["WINEDEBUG"] = "-all,+seh"
import re


def key(*k):
    for x in k:
        r.key(x + ":.18")
        time.sleep(0.7)


try:
    print("pid", r.start(size="640x480"))
    l.wait(lambda: l.mod() in (0x3E, 0x13))
    time.sleep(3)
    for _ in range(12):
        if l.mod() == 0x13:
            break
        key("Return")
        time.sleep(1.5)
    l.go(0x13)
    l.shot("main")
    key("Return")
    l.go(0x3D, 8)
    l.say("module", l.st())  # the menu opens on SINGLE PLAYER
    l.shot("single")
    key("Down", "Return")
    l.go(2)
    key("Return")
    time.sleep(1)
    l.shot("themes")  # Return closes the help box
    if l.u(0x8DA2A0) != 1:
        l.say("not on the theme page", l.u(0x8DA2A0))
    key(*["Down"] * 5)
    l.shot("workhorses")
    key("Return")
    l.wait(lambda: l.u(0x8DA2A0) == 3, 5)
    time.sleep(1)
    key("Right", "Right")
    l.shot("car")
    key("Return")
    l.go(0x17)
    l.shot("instructions")
    import struct

    p = l.u(l.u(0x5917B4) + 0x48 + 0x44)
    while p:
        l.say(
            "participant",
            r.get(p, "str"),
            "car record",
            hex(l.u(p + 0x64)),
            "control",
            l.u(p + 0x48),
            "livery",
            l.u(p + 0x4C),
        )
        p = l.u(p + 0x68)
    key("Down")
    l.shot("race_row")
    key("Return")
    t = time.time()
    while time.time() - t < 15 and r.pid():
        try:
            l.say("state", l.st())
            if l.st()[:2] == (24, 23) and time.time() - t > 3:
                key("Return")
        except Exception as x:
            l.say("gone", x)
            break
        time.sleep(0.3)
    f0 = l.u(0x5879F4), l.u(0x592620)
    time.sleep(1)
    l.say("frame time and seed 1 s apart", f0, (l.u(0x5879F4), l.u(0x592620)))
    l.say("pid after", r.pid())
    r.shot(sys.argv[2] + "/after.png")
finally:
    r.stop()
    t = open(r.dir + "/wine.log", errors="replace").read()
    print(
        *[x[:200] for x in re.findall(r".*(?:c0000005|eip=|Unhandled|addr).*", t)][:14],
        sep="\n",
    )
