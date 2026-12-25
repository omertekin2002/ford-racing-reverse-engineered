#!/usr/bin/env python3
"""Run the ORIGINAL in one special mode through a rewritten QRACE_1.DAT (in the instance's own copy) and log the mode's state block.
  modes-special_live.py INSTANCE MODE TRACK SECONDS OUTDIR [auto|full|none] [CAR]     MODE: OVERTAKE DRAFTING RACELINE RELAY DRIVING_SKILLS SECONDS_OUT
auto = the AI drives the player's car (control type poked to 1), full = hold the accelerator."""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

n, mode, track, secs, out = (
    sys.argv[1],
    sys.argv[2],
    sys.argv[3],
    float(sys.argv[4]),
    sys.argv[5],
)
how = sys.argv[6] if len(sys.argv) > 6 else "none"
CAR = sys.argv[7] if len(sys.argv) > 7 else "COBRA"
ONE = mode in ("DRIVING_SKILLS", "SECONDS_OUT")


def part(car, ctl, team=None, one=False):
    return (
        ":PARTICIPANT\n"
        + ("\t:PLAYER_INDEX PLAYER_ONE\n" if one else "")
        + (f"\t:TEAM {team}\n" if team is not None else "")
        + f"\t:CAR {car}\n\t:CONTROL {ctl}\n\n"
    )


if mode == "RELAY":
    ps = [
        part(CAR, "AI_ACTIVE", 0),
        *[part(CAR, "AI_INACTIVE", 0)] * 2,
        part(CAR, "PLAYER_ACTIVE", 1, True),
        *[part(CAR, "PLAYER_INACTIVE", 1)] * 2,
    ]
else:
    ps = [part(CAR, "PLAYER_ACTIVE", None, True)] + (
        []
        if ONE
        else [
            part(c, "AI_ACTIVE")
            for c in ("FR500", "FR100", "MUSTANG_GTR", "GT90", "VISOS")
        ]
    )
txt = (
    f":TRACK {track}\n\n:GAMEPLAY {mode}\n\n:NUMBER_OF_LAPS {1 if ONE else 3}\n\n"
    + "".join(ps)
    + ":END\n"
)
S = {
    "OVERTAKE": dict(
        finished=(0x8E1220, "u32"),
        count=(0x8E1224, "u32"),
        needed=(0x8E1228, "u32"),
        recycling=(0x8E1234, "i32"),
        streak=(0x8E1230, "u32"),
        cool=(0x8E1240, "f32"),
        time=(0x8E123C, "f32"),
    ),
    "DRAFTING": dict(
        finished=(0x8E1080, "u32"),
        count=(0x8E1090, "u32"),
        id=(0x8E1098, "u32"),
        bar=(0x8E10B0, "f32"),
        cool=(0x8E10B4, "f32"),
        delay=(0x8E10B8, "f32"),
        time=(0x8E10A0, "f32"),
    ),
    "RACELINE": dict(
        online=(0x8E1284, "u32"),
        state=(0x8E12B0, "u32"),
        charge=(0x8E12A0, "f32"),
        colour=(0x8E12A8, "f32"),
    ),
    "RELAY": dict(
        run0=(0x8E1354, "u32"),
        run1=(0x8E1358, "u32"),
        in0=(0x8E135C, "u32"),
        in1=(0x8E1360, "u32"),
        t0=(0x8E1340, "f32"),
        t1=(0x8E1344, "f32"),
        d0=(0x8E1338, "f32"),
        d1=(0x8E133C, "f32"),
    ),
    "DRIVING_SKILLS": dict(
        gates=(0x8E1590, "u32"),
        streak=(0x8E1598, "u32"),
        hit=(0x8E159C, "u32"),
        missed=(0x8E15A0, "u32"),
        passed=(0x8E15A4, "u32"),
        combos=(0x8E15A8, "u32"),
        time=(0x8E15AC, "f32"),
        limit=(0x8E15B0, "f32"),
    ),
    "SECONDS_OUT": dict(
        left=(0x8E1378, "u32"),
        got=(0x8E137C, "u32"),
        bad=(0x8E1380, "u32"),
        tokens=(0x8E1388, "u32"),
        needed=(0x8E138C, "u32"),
        time=(0x8E1390, "f32"),
        limit=(0x8E1394, "f32"),
    ),
}[mode]
r = Ref(n)
q = r.game + "/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"
if not os.path.exists(q):
    r.start(size="640x480", wait=1)
    r.stop()
os.path.exists(q) and os.remove(q)
open(q, "w").write(txt)
try:
    print("pid", r.start(size="640x480", wait=13))
    t = time.time()
    g = 0
    for k in ("Return:.15", "Return:.15", "Up:.15", "Return:.15"):
        r.key(k)
        time.sleep(2)
    while time.time() - t < 60:
        g = r.u32(0x5917B4)
        st = r.u32(g + 0xC10) if g else 0
        if st == 6:
            r.key("Return")
        if st == 3:
            break
        time.sleep(0.3)
    print(
        "race state",
        r.u32(g + 0xC10),
        "after",
        round(time.time() - t, 1),
        "mode",
        r.u32(g + 0x30),
        "track",
        r.get(g, "str"),
        "len",
        r.f32(r.u32(0x8F9E30) + 0x48),
    )

    def cars():
        o = []
        s = r.u32(r.u32(0x592278) + 4)
        return r.u32(s + 0x1B4)

    pl = r.u32(cars() + 4)
    print(
        "player ctl",
        r.u32(pl + 0x11C),
        "progress",
        r.f32(pl + 0x64),
        "AI mod",
        r.f32(r.u32(r.u32(0x592278) + 4) + 0x6C),
    )
    prev = {}
    t0 = time.time()
    shots = 0
    if mode == "OVERTAKE":
        print(
            "order",
            [
                (
                    hex(c),
                    round(
                        (r.f32(r.u32(c + 4) + 0x64) - r.f32(pl + 0x64))
                        * r.f32(r.u32(0x8F9E30) + 0x48),
                        1,
                    ),
                )
                for c in r.u32(0x8E1250, 7)
                if c
            ],
        )
    if mode == "DRAFTING":
        c = r.u32(0x8E1100)
        print(
            "target ahead m",
            (r.f32(r.u32(c + 4) + 0x64) - r.f32(pl + 0x64))
            * r.f32(r.u32(0x8F9E30) + 0x48),
        )
    if how == "full":
        r.xdo("keydown", "Up")
    if how == "auto":
        r.write(pl + 0x11C, struct.pack("<I", 1))
    while time.time() - t0 < secs:
        o = {k: r.get(*v) for k, v in S.items()}
        T = time.time() - t0
        if T > shots * 10:
            r.shot(f"{out}/{mode}_{track}_{shots:02d}.png")
            shots += 1
        c = r.u32(cars() + 4)
        o["fin"] = r.get(c + 0x1F4, "i32")
        o["lap"] = r.mem(c + 0x1DA, 1)[0]
        o["pos"] = r.mem(c + 0x1D8, 1)[0]
        o["ctl"] = r.u32(c + 0x11C)
        o["race"] = r.u32(g + 0xC10)
        ch = {
            k: v for k, v in o.items() if not isinstance(v, float) and prev.get(k) != v
        }
        if ch or T - prev.get("T", -9) > 3:
            print(
                f"{T:7.2f}",
                ch,
                {k: round(v, 3) for k, v in o.items() if isinstance(v, float)},
                "prog",
                round(r.f32(c + 0x64), 4),
                "v",
                round(r.f32(c + 0xD4), 1),
                flush=True,
            )
            o["T"] = T
            prev = o
        if o["race"] != 3:
            break
        time.sleep(0.02)
    p = g + 0xC44
    time.sleep(2)
    r.shot(f"{out}/{mode}_{track}_end.png")
    print(
        "result won",
        r.u32(p),
        "fin",
        r.u32(p + 4),
        "c50",
        r.u32(p + 0xC),
        "c54",
        r.u32(p + 0x10),
        "beaten..",
        r.u32(p + 0x18, 4),
        "pos",
        r.u32(p + 0x28),
        "time",
        r.f32(p + 0x30),
        "target",
        r.f32(p + 0x34),
        "best",
        r.f32(p + 0x3C),
    )
finally:
    r.stop()
