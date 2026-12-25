#!/usr/bin/env python3
"""Emulate start_countdown_overlay (0x531670) on a race snapshot and list every overlay keyframe it queues, in creation order.
~/.local/share/fr3-tools/venv/bin/python race-flow_countdown.py [SNAPSHOT]"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(
    sys.argv[1]
    if len(sys.argv) > 1
    else os.path.join(H, "../../../artifacts/reference/snap_race0"),
    fpcw=0x1E7F,
)


def W32():
    return e.ru32(0x90 and (e.reg("esp")), 12)


e.hook(0x51D660, lambda e: print("  preload speech", e.reg("eax")))
order = []


def dump(p, seen, depth=0):
    def f(o):
        return e.rf32(p + o)

    def u(o):
        return e.ru32(p + o)

    def b(o):
        return e.r(p + o, 1)[0]

    anim = u(0x30)
    print(
        f"{'  ' * depth}{p:08x} x={f(0x10):g} y={f(0x14):g} dur={f(0x18):.4f} speech(+3c)={u(0x3C):#x} head0={u(0):#x} fx(+38)={u(0x38)} cb(+5c)={u(0x5C):#x} colour(+50)={u(0x50):#x} slide={b(10)}:({f(0x20):g},{f(0x24):g}) ease(+7,+8)={b(7)},{b(8)} scale={b(9)} flags={e.ru32(anim)} s1=({e.rf32(anim + 4):g},{e.rf32(anim + 8):g}) s2=({e.rf32(anim + 12):g},{e.rf32(anim + 16):g}) spr={u(0x40):#x} n={u(0x44)} +5={b(5)} +6={b(6)} +d={b(13)} +e={b(14)}"
    )
    n = u(0x58)
    if n:
        dump(n, seen, depth)


if __name__ == "__main__":
    e.save()
    lists = (0x8FBB2C, 0x8FBB28)
    for head_ptr in lists:
        e.wu32(head_ptr, 0)
    e.call(0x531670)
    for head_ptr in lists:
        p = e.ru32(head_ptr)
        print("list", hex(head_ptr))
        L = []
        while p:
            L.append(p)
            p = e.ru32(p + 0x54)
        for p in reversed(L):
            print("CHAIN")
            dump(p, set())
    # tick-exact timeline: run the overlay updater 0x52d1d0 with a fixed frame time and note when each keyframe starts
    for ft in map(
        float.fromhex, ("0x1.0ff97p-7", "0x1.0ff97p-6", "0x1.10cb28p-5")
    ):  # table entries 1 (>=120 Hz), 13 (60 Hz), 23 (30 fps)
        for head_ptr in lists:
            e.wu32(head_ptr, 0)
        # refill the free list the snapshot had: reuse the original allocator state by restoring memory
        e.restore()
        e.save()
        for head_ptr in lists:
            e.wu32(head_ptr, 0)
        e.call(0x531670)
        e.wf32(0x8E3550, ft)
        go = []
        clock = {"tick": 0}  # the hook must see the tick it is called in
        e.hook(0x4ECB50, lambda e, go=go, clock=clock: go.append(clock["tick"]))
        head = None
        tick = 0
        ev = []
        while e.ru32(lists[0]) and tick < 3000:
            h = e.ru32(lists[0])
            if h != head:
                ev.append(
                    (
                        tick,
                        round(e.rf32(h + 0x18), 2),
                        hex(e.ru32(h + 0x3C)),
                        e.ru32(h + 0x38),
                    )
                )
                head = h
            clock["tick"] = tick
            e.call(0x52D1D0)
            tick += 1
        print(
            f"frame {e.rf32(0x8E3550)!r}: release at end of tick {go[0] + 1} ({(go[0] + 1) * ft:.4f} s), chain empty after {tick}"
        )
        print("  (ticks before start, duration, speech, sound):", ev)
