#!/usr/bin/env python3
"""Live trace of the player's drivetrain: one TSV row per physics frame.
  car-drivetrain_trace.py N OUT.tsv SCRIPT [--keys "Return Return ..."]    SCRIPT: comma list  t:down:Key  t:up:Key  t:shot:FILE  t:end  (seconds after the race model appears)
--swap I: give the player the engine/gearbox/setup of grid car I (pokes the per-car database pointers before the start).
--rev: hold the throttle so that the revs sit at the engine's peak-power rpm until the green light (super start), then keep it down.
Boots the game with instance N, presses --keys (default: into a quick race), logs until t:end, stops the instance."""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

COL = dict(
    thr=0x30,
    brk=0x34,
    hb=0x38,
    eng=0x3C,
    steer=0x44,
    eff=0x70,
    nitro=0x74,
    sspow=0x7C,
    sst=0x80,
    tq=0x88,
    rpm=0x8C,
    load=0x98,
    cs=0xA0,
    axt=0xA8,
    ax=0xAC,
    ratio=0xB0,
    tg=0xB4,
    roll=0xD0,
    ve4=0xE4,
)


def player(r):
    root = r.u32(0x594AF0)
    n = r.u32(root + 0x10) if root else 0
    while n:
        try:
            ph = r.u32(n + 0x20)
            c = r.u32(r.u32(ph + 0xC) + 4)
            if r.u32(c + 0x11C) == 5:
                return n + 0x20, c, ph
        except (OSError, struct.error):
            return None
        n = r.u32(n + 0x10)


def swap(r, p, i):
    root = r.u32(0x594AF0)
    n = r.u32(root + 0x10)
    k = 0
    while k < i:
        n = r.u32(n + 0x10)
        k += 1
    me, ot = (r.u32(r.u32(r.u32(x) + 0xC) + 4) for x in (p[0], n + 0x20))

    def st(x):
        return 0x8ECF88 + r.mem(r.u32(x), 1)[0] * 0x31C

    for o, q in ((0x19C, 0x294), (0x1A8, 0x2A4), (0x1AC, 0x2A8)):
        v = r.u32(r.u32(ot + 0x208) + o)
        r.write(r.u32(me + 0x208) + o, struct.pack("<I", v))
        r.write(st(p[0]) + q, struct.pack("<I", v))


def trace(r, out, script):
    acts = sorted(
        (float(a.split(":", 1)[0]), a.split(":", 1)[1]) for a in script.split(",")
    )
    f = open(out, "w")
    while not (p := player(r)):
        time.sleep(0.02)
    m, c, ph = p
    held = False
    peak = None
    if "--swap" in sys.argv:
        swap(r, p, int(sys.argv[sys.argv.index("--swap") + 1]))
    t0 = time.time()
    last = None
    f.write(
        "\t".join(
            [
                "t",
                "T",
                "dt",
                "sub",
                "state",
                "gear",
                "flags",
                "sstype",
                *COL,
                "speed",
                "nboost",
                "tboost",
            ]
        )
        + "\n"
    )
    while 1:
        t = time.time() - t0
        while acts and acts[0][0] <= t:
            a = acts.pop(0)[1].split(":")
            if a[0] == "end":
                return f.close()
            if a[0] == "shot":
                r.shot(a[1])
            else:
                r.xdo("key" + a[0], a[1])
        try:
            T = r.f32(0x5917C4)
            if T == last:
                time.sleep(0.001)
                continue
            b = r.mem(m, 0x160)
            e = r.mem(c, 0x210)
            T2 = r.f32(0x5917C4)
            g = r.u32(0x5917B4)
            st = r.u32(g + 0xC10)
        except (OSError, struct.error):
            time.sleep(0.01)
            continue
        if T2 != T:
            continue
        last = T
        if "--rev" in sys.argv:
            peak = peak or r.f32(
                r.u32(0x8ECF88 + r.mem(ph, 1)[0] * 0x31C + 0x2A4) + 0x2C
            )
            w = st == 3 or struct.unpack_from("<f", b, 0x8C)[0] < peak * 0.97
            if w != held and st in (3, 6):
                r.xdo("keydown" if w else "keyup", "Up")
                held = w

        def u(o, b=b):
            return struct.unpack_from("<f", b, o)[0]

        f.write(
            "\t".join(
                map(
                    str,
                    [
                        round(t, 4),
                        round(T, 5),
                        round(r.f32(0x8E3550), 6),
                        round(r.f32(0x5948C8), 6),
                        st,
                        struct.unpack_from("b", b, 0x11)[0],
                        hex(struct.unpack_from("<H", b, 4)[0]),
                        struct.unpack_from("<I", b, 0x50)[0],
                        *(round(u(o), 5) for o in COL.values()),
                        round(struct.unpack_from("<f", e, 0xD4)[0], 4),
                        e[0x1D9],
                        round(struct.unpack_from("<f", e, 0x1E4)[0], 3),
                    ],
                )
            )
            + "\n"
        )


if __name__ == "__main__":
    r = Ref(sys.argv[1])
    keys = (
        sys.argv[sys.argv.index("--keys") + 1].split()
        if "--keys" in sys.argv
        else "Return Return Up Return".split()
    )
    try:
        print("pid", r.start(size="640x480", wait=22))
        for i, k in enumerate(keys):
            r.key(k, gap=2.0)
            r.shot(sys.argv[2] + ".%d.png" % i) if "--shots" in sys.argv else None
        trace(r, sys.argv[2], sys.argv[3])
    finally:
        r.stop()
