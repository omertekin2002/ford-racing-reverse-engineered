#!/usr/bin/env python3
"""Music through restart, race end, return to the menus, a demo and the AUDIO page (playing itself skipped, stop / pause / resume counted).
music-speech-movies_flow.py N"""

import sys
import os
import struct
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

C = 0x8FDFA0  # counters: play, stop, pause, resume, fade; last speech id, speech count
short = "demo" in sys.argv  # only the last part
with Game(int(sys.argv[1])) as g:

    def inc(k):
        return b"\xff\x05" + struct.pack("<I", C + 4 * k)

    g.w32(C, *[0] * 8)
    g.wr(0x4758F0, inc(0) + b"\xb8\1\0\0\0\xc3")
    g.wr(0x475910, inc(1) + b"\xc3")
    g.wr(0x475930, inc(2) + b"\xc3")
    g.wr(0x475950, inc(3) + b"\xc3")
    for a in (0x51D5D0, 0x51D600):
        g.wr(a, b"\xa3" + struct.pack("<I", C + 20) + inc(6) + b"\xc3")
    g.wr(0x8B2CC0, struct.pack("<I", 1))
    t0 = time.time()

    def look(t):
        p, n, cap, cur = struct.unpack("<4I", g.rd(0x8B0B20, 16))
        o = struct.unpack(f"<{2 * n}I", g.rd(p, 8 * n))[1::2] if n and p else ()
        c = struct.unpack("<7I", g.rd(C, 28))
        print(
            f"{time.time() - t0:6.1f} {t}: list {n} cap {cap} cursor {cur} vol {g._f(0x590720):.4f} mode {g._u(0x8F91C0)} race {g.race_state} stage {g.stage:#x} module {g.module:#x} profile {g.profile} "
            f"plays {c[0]} stops {c[1]} pauses {c[2]} resumes {c[3]} speech {c[5]:#x} n {c[6]} svol {g._f(0x59072C):.4f} order {[x >> 18 & 0x3FF for x in o][:8]}",
            flush=True,
        )

    def do(name, f):
        try:
            f()
            look(name)
        except Exception as e:
            print(name, "FAILED", type(e).__name__, str(e)[:200], flush=True)

    look("menu")
    run = do
    if short:

        def do(name, f):
            return None

    do("race loaded", lambda: g.race("JAPBF", freeze_at_load=False))
    do("GO", lambda: g.wait_go(freeze=False))

    def pause():
        g.key("Escape")
        g.wait(lambda: g.module in (0x34, 0x35, 0x36) and g.stage == 0x18, 20, "pause")
        time.sleep(1)

    do("pause", pause)

    def audio():
        g.w32(0x5917D8, 0x2B)
        g.w32(0x591A80, 2)
        g.wait(lambda: g.module == 0x2B and g.ui == 4, 20, "audio")
        time.sleep(1.5)
        g.w32(0x5917D8, 0)

    do("AUDIO page over the race", audio)
    if not short:
        print(
            "profile volumes",
            [round(x, 3) for x in g._f(0x8D9A64 + g.profile * 0x1DC, 6)],
        )
    for k in ("Left", "Down Left", "Down Left", "Down Left"):
        do("  keys " + k, lambda k=k: (g.key(*k.split()), time.sleep(0.6)))
    do("page left", lambda: (g.key("Escape"), time.sleep(3)))
    if not short:
        print(
            "profile volumes",
            [round(x, 3) for x in g._f(0x8D9A64 + g.profile * 0x1DC, 6)],
        )

    def restart():
        g.call(0x4A5FF0)
        g.call(0x49F0E0)
        g.wait(lambda: g.stage == 0x14 or g.race_state == 2, 20, "restart")
        g.wait(lambda: g.stage == 0xF, 120, "reloaded")
        time.sleep(0.5)

    do("RESTART 0x49f0e0", restart)
    do("GO", lambda: g.wait_go(freeze=False))
    do("race end 0x49f120", lambda: (g.call(0x49F120), time.sleep(4)))

    def replay():
        g.call(0x4A5FF0)
        g.call(0x49C190, 0x19, 0, 2)
        g.wait(lambda: g.race_state == 2, 20, "load")
        g.wait(lambda: g.stage == 0xF, 120, "replay")
        time.sleep(3)

    do("watch the replay (stage 0x19)", replay)
    if not short:
        print("   replay mode", g.call(0x524680)[0])
    do("race end", lambda: (g.call(0x49F120), time.sleep(4)))
    do(
        "back to the menus (stage 7)",
        lambda: (
            g.call(0x4A5FF0),
            g.call(0x49C190, 7, 0, 2),
            g.wait(lambda: g.race_state == 4 and g.stage == 0x18, 60, "menu"),
            time.sleep(2),
        ),
    )
    do = run
    do("Escape on the main menu -> START", lambda: (g.key("Escape"), time.sleep(4)))

    def idle():
        g.wf(0x590784, 100.0)
        g.wait(lambda: g._u(0x8D9780) == 1 and g.race_state != 4, 120, "demo")
        time.sleep(8)

    def end():
        g.wf(0x8D977C, 0.05)
        g.wait(lambda: g._u(0x8D9780) == 0 and g.race_state == 4, 60, "end")
        time.sleep(4)

    do("demo", idle)
    print("   demo: replay mode", g.call(0x524680)[0])
    do("demo timed out (its 120 s clock set to 0.05)", end)
    g.call(0x4A0E80, 0xFFFFFFFF)
    do("no profile", lambda: None)
    do("demo", idle)
    do("demo timed out (its 120 s clock set to 0.05)", end)
