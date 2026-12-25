#!/usr/bin/env python3
"""What the music does at the end of a race and on a restart (playing itself skipped).   music-speech-movies_raceend.py N"""

import sys
import os
import struct
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

with Game(int(sys.argv[1])) as g:
    g.wr(0x4758F0, b"\xb8\1\0\0\0\xc3")
    g.wr(0x8B2CC0, struct.pack("<I", 1))

    def look(t):
        p, n, cap, cur = struct.unpack("<4I", g.rd(0x8B0B20, 16))
        o = struct.unpack(f"<{2 * n}I", g.rd(p, 8 * n))[1::2] if n and p else ()
        print(
            f"{t}: list {n} cursor {cur} volume {g._f(0x590720):.4f} race state {g._u(g._u(0x5917B4) + 0xC10)} stage {g._u(g._u(0x5917B4) + 0xBA0):#x} order {[x >> 18 & 0x3FF for x in o]}",
            flush=True,
        )

    look("menu")
    g.race("JAPBF")
    look("race")
    g.wait_go()
    look("go")
    g.call(0x49EEB0)
    time.sleep(2)
    look("race_goto_results 0x49eeb0")
    time.sleep(3)
    look("results")
