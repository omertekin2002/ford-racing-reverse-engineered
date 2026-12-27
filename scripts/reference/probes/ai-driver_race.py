#!/usr/bin/env python3
"""Live AI trace of the first quick race (JAPBF, 6 cars): one TSV row per car and frame.
ai-driver_race.py N OUT.tsv SECONDS DIFFICULTY(1..3) parked|handover|crash
handover: the player's car is given to the AI at GO, so no human is in the race; crash: Up + Left held from GO for 6 s (off the road / into a wall), then handed over"""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

F = dict(
    prog=0x64,
    v=0xD4,
    catch=0xEC,
    off=0x100,
    rl=0x104,
    grip=0x108,
    acc=0xE4,
    thr=0xFC,
    brk=0xE0,
    steer=0xF8,
    skill=0x204,
)


def models(r):
    root = r.u32(0x594AF0)
    n = r.u32(root + 0x10) if root else 0
    o = []
    while n:
        o.append(n + 0x20)
        n = r.u32(n + 0x10)
    return o


def main():
    n, out, secs, diff, how = (
        sys.argv[1],
        sys.argv[2],
        float(sys.argv[3]),
        int(sys.argv[4]),
        sys.argv[5],
    )
    r = Ref(n)
    try:
        print("pid", r.start(size="640x480", wait=22))
        for k in "Return Return Up Return".split():
            [r.write(0x8D99E8 + p * 0x1DC, struct.pack("<I", diff)) for p in range(8)]
            r.key(k, gap=2.0)
        f = open(out, "w")
        f.write(
            "\t".join(
                [
                    "T",
                    "state",
                    "dt",
                    "sub",
                    "car",
                    "ctl",
                    "beh",
                    "lap",
                    "pow",
                    "gear",
                    *F,
                ]
            )
            + "\n"
        )
        last = go = None
        crash = 0
        t0 = time.time()
        while time.time() - t0 < secs * 3 + 60:
            try:
                M = models(r)
                st = r.u32(r.u32(0x5917B4) + 0xC10)
                T = r.f32(0x5917C4)
                if len(M) < 6 or st not in (3, 6) or T == last:
                    time.sleep(0.002)
                    continue
                C = [r.u32(r.u32(r.u32(m) + 0xC) + 4) for m in M]
                if st == 3 and go is None:
                    go = T
                    if how == "crash":
                        [r.xdo("keydown", k) for k in ("Up", "Left")]
                        crash = go + 6
                    if how == "handover":
                        [
                            r.write(c + 0x11C, struct.pack("<I", 1))
                            for c in C
                            if r.u32(c + 0x11C) == 5
                        ]
                if crash and T > crash:
                    [r.xdo("keyup", k) for k in ("Up", "Left")]
                    crash = 0
                    [
                        r.write(c + 0x11C, struct.pack("<I", 1))
                        for c in C
                        if r.u32(c + 0x11C) == 5
                    ]
                rows = [
                    (r.mem(c, 0x260), r.mem(m, 0x160))
                    for c, m in zip(C, M, strict=False)
                ]
                d = r.f32(0x8E3550), r.f32(0x5948C8)
                if r.f32(0x5917C4) != T:
                    continue
            except (OSError, struct.error):
                time.sleep(0.01)
                continue
            last = T

            def u(b, o, t="f"):
                return struct.unpack_from("<" + t, b, o)[0]

            for i, (b, m) in enumerate(rows):
                f.write(
                    "\t".join(
                        map(
                            str,
                            [
                                round(T - (go or T), 4),
                                st,
                                round(d[0], 6),
                                round(d[1], 6),
                                i,
                                u(b, 0x11C, "I"),
                                u(b, 0x1F8, "I"),
                                b[0x1DA],
                                round(u(m, 0x154), 5),
                                u(m, 0x11, "b"),
                                *(round(u(b, o), 6) for o in F.values()),
                            ],
                        )
                    )
                    + "\n"
                )
            if go and T - go > secs:
                break
        f.close()
    finally:
        r.stop()


main()
