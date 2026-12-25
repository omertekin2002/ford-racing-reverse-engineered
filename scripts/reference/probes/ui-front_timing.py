#!/usr/bin/env python3
"""Sample the main menu's EXIT question at ~100 Hz: usage ui-front_timing.py INSTANCE (game on GAMEF). Prints t, box visible, contents visible,
BG and contents colour-channel t, focus id, then the menu -> OPTIONS -> back timeline (module state, screen, TITLE x)."""

import sys
import os
import struct
import time
import threading
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)
r = Ref(sys.argv[1])
m = open(f"/proc/{r.pid()}/mem", "rb", 0)


def rd(a, n):
    m.seek(a)
    return m.read(n)


def u(a):
    return struct.unpack("<I", rd(a, 4))[0]


def f(a):
    return struct.unpack("<f", rd(a, 4))[0]


def ident(o):
    if not o:
        return None
    p = u(u(o + 4) + 0xB8)
    return rd(p, 60).decode("utf-16le").split("\0")[0] if p else None


def run(label, keys, dur, line):
    print("#", label)
    t0 = time.time()
    last = None
    th = threading.Thread(target=lambda: r.key(*keys))
    th.start()
    while time.time() - t0 < dur:
        try:
            s = line()
        except (OSError, struct.error):
            s = "read error"
        if s != last:
            print(f"{time.time() - t0:.3f}\t{s}")
            last = s
        time.sleep(0.008)
    th.join()


def box():
    b, c = u(0x591D54), u(0x591D5C)
    bd, cd = u(b + 4), u(c + 4)
    td = u(u(0x591D58) + 4)
    return f"bg vis {u(bd + 0xA4) >> 5 & 1} t {f(bd + 0xC0):.3f} contents vis {u(cd + 0xA4) >> 5 & 1} t {f(cd + 0xC0):.3f} title {rd(td + 0x191, 1).hex()} focus {ident(u(0x5918E4))}"


def nav():
    s = u(0x8CB970)
    return f"module {u(u(0x5917B4) + 0xBA8)} state {u(0x591A80)} screen {ident(s)} focus {ident(u(0x5918E4))}"


run("EXIT question", ["Up", "Up", "Return"], 2.6, box)
run("close with NO", ["Return"], 1.2, box)
run("OPTIONS", ["Up", "Up", "Return"], 2.6, nav)
run("ESC", ["Escape"], 1.2, nav)
