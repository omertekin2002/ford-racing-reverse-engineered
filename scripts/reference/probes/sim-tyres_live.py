#!/usr/bin/env python3
"""Races of the RUNNING original, tick by tick, for rust/crates/fr3-sim/tests/sim-tyres_race.rs: the world at GO, the controls that the players' cars got before
each tick, and pose, velocities, wheels and engine of every car after it.
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/sim-tyres_live.py INSTANCE OUT_DIR [NAME[:TICKS] ...]
One file OUT_DIR/NAME.bin per race: states "TRACK start" and "end" (whole worlds), in "end" also the table at TABLE:
u32 ticks, humans, cars; the grid index of each human; the 4 vibration words of each human at the start; per tick 7 control words per human, then 23 words per car, then per human the ids and
the scales of the surface vibrations of the two front wheels (0x8d8c48)."""

import os
import random
import shutil
import struct
import subprocess
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
import world_dump  # noqa: E402
from navigate import Game  # noqa: E402

TABLE = 0x7FE00000
CONTROLS = (0x04, 0x14, 0x18, 0x20, 0x24, 0x44, 0xB4)
PROFILE = 0x8D9960  # + 0x1dc * profile: +0x1ac controller of player 1, +0x198 linearity (0x4a17c0, 0x4a1de0)
# at: the first player starts there: metres right of the centre line, speed; index: row of the frame table; wheel: player 1 steers with a wheel of this linearity; way: seed of the controls
RACES = dict(
    snow=dict(
        track="ALASBF",
        car="F150",
        ai="EQUATOR BRONCO_66 SUPERCHIEF EX EXPLORER".split(),
        way=1,
    ),
    pacific=dict(
        track="PACAF",
        car="EXPLORER_ADR",
        ai="FOCUS_WRC RS200 MIGHT350 F1_1948 STORMER".split(),
        way=2,
    ),
    pacific2=dict(
        track="PACBR",
        car="FIESTA_RALLYE",
        ai="ESCAPE RANGER ESCORT_RS_RALLY PUMA_RALLY SPORTRAC".split(),
        way=3,
        index=16,
    ),
    england=dict(
        track="ENGAF",
        car="FOCUS_SVT",
        ai="MODEL_T MODEL_A CAPRI_RS2600_EV GT90 PUMA".split(),
        way=4,
    ),
    england_fast=dict(
        track="ENGCR",
        car="INDIGO",
        ai="CHAMP_CAR QUAIFE_GT1 BENTLEY_SPEED_EIGHT AUDI_TT FR500".split(),
        way=5,
        index=1,
    ),
    japan_slow=dict(
        track="JAPCF",
        car="MONDEO_ST220",
        ai="FIESTA_ST TAURUS_SHO CROWN_VICTORIA POWERSTROKE RCODE".split(),
        way=6,
        index=26,
    ),
    oval=dict(
        track="OVAL1F",
        car="FORD_GT",
        ai="TAURUS_STOCK_A COBRA MUSTANG_GTR SHELBY_GR1 VISOS".split(),
        way=7,
    ),
    wheel=dict(
        track="JAPBF",
        car="MACH3",
        ai=["RS500", "MCLAREN_F1_GTR"],
        way=8,
        at=(4.0, 30.0),
        wheel=0.3,
    ),
    desert=dict(
        track="DESAF",
        car="LIGHTNING_SVT",
        ai="GT70_OFFROAD BRONCO F350SD DEFEND 2001_ESCAPE".split(),
        way=9,
    ),
    snow_edge=dict(
        track="ALASAF", car="F150", ai=["BRONCO_66", "EX"], way=11, at=(9.0, 28.0)
    ),
    pacific_edge=dict(
        track="PACCF",
        car="PUMA_RALLY",
        ai=["RANGER", "FREEL2"],
        way=12,
        at=(-7.0, 25.0),
    ),
    oval_edge=dict(
        track="OVAL1F", car="COBRA", ai=["VISOS", "SVX"], way=13, at=(-14.0, 40.0)
    ),
    england_edge=dict(
        track="ENGBF",
        car="AUDI_R8",
        ai=["RS200_EVOLUTION", "MACH1_AGENT"],
        way=14,
        at=(6.5, 30.0),
        wheel=0.7,
    ),
    jungle_edge=dict(
        track="JUNGA",
        car="FOCUS_WRC",
        ai=["DISCO3", "46_CONVERTIBLE"],
        way=15,
        at=(8.0, 25.0),
        index=20,
    ),
    ice_edge=dict(
        track="ICEAF",
        car="ESCORT_RS2000_73",
        ai=["F350", "NOBLE_M12_GTO"],
        way=16,
        at=(8.0, 25.0),
        index=8,
    ),
    split=dict(
        track="FLORB",
        car="THUNDERBIRD",
        p2="ESCORT_DX",
        flow=3,
        ai="F100_1956 49_COUPE".split(),
        way=10,
    ),
)


def driver(seed):
    """Controls that change at random moments: mostly full throttle, now and then hard lock, brakes and the handbrake."""
    rnd = random.Random(seed)
    now = {}
    until = 0

    def at(i):
        nonlocal now, until
        if i >= until:
            until = i + rnd.randrange(8, 60)
            what = rnd.random()
            now = dict(
                throttle=rnd.choice([1.0, 1.0, 1.0, 0.5, 0.0]),
                steer=rnd.choice(
                    [0.0, 0.0, 1.0, -1.0, rnd.uniform(-1, 1), rnd.uniform(-0.3, 0.3)]
                ),
            )
            if what < 0.12:
                now.update(throttle=0.0, brake=1.0)
            elif what < 0.2:
                now.update(handbrake=1, steer=rnd.choice([-1.0, 1.0]))
            now["steer"] = (
                round(now["steer"] * 127) / 127
            )  # a human's steering has 127 steps
        return now

    return at


def vibrations(g, player):
    """Effect and scale of the front wheels of a player, 0 when none runs."""
    ids, scales = [], []
    for i in range(2):
        record = g._u(0x8D8C48 + 8 * player + 4 * i)
        ids.append(g._u(g._u(record + 0x14)) if record else 0)
        scales.append(g._u(record + 0x10) if record else 0)
    return struct.pack("<4I", *ids, *scales)


def race(g, name, out, ticks):
    s = dict(RACES[name])
    way, track, wheel = s.pop("way"), s.pop("track"), s.pop("wheel", None)
    at = s.pop("at", None)
    g.index = s.pop("index", 13)
    g.leave_race()
    profile = PROFILE + 0x1DC * g.profile
    old = [g._u(profile + o) for o in (0x1AC, 0x1A0, 0x168, 0x16C)]
    g.race(track, difficulty=2, **s)
    g.w32(0x8FDC34, g.index)
    g.scripted()
    if wheel is not None:
        g.w32(profile + 0x1AC, 3)
        g.wf(profile + 0x1A0, wheel)
    g.w32(profile + 0x168, 1, 1)
    g.wait_go()
    if at:
        g.place(g.cars()[0], 0.05, *at)
        g.step(40)
    folder = f"{out}/snapshot_{name}"
    g.snapshot(folder)
    try:
        d = world_dump.Dump(folder, fresh=True)
    finally:
        shutil.rmtree(folder)
    cars = g.cars()
    human = [c for c in cars if g._u(c[2] + 0x11C) == 5]
    drivers = [driver(way + 100 * i) for i in range(len(human))]
    head = struct.pack("<3I", ticks, len(human), len(cars)) + bytes(
        b for c in human for b in struct.pack("<I", cars.index(c))
    )
    head += b"".join(vibrations(g, p) for p in range(len(human)))
    width = 4 * (len(CONTROLS) * len(human) + 23 * len(cars) + 4 * len(human))
    d.ranges.append((TABLE, len(head) + width * ticks))
    table = bytearray(len(head) + width * ticks)
    table[: len(head)] = head

    def rd(a, n):
        return (
            bytes(table[a - TABLE : a - TABLE + n])
            if TABLE <= a < TABLE + len(table)
            else g.rd(a, n)
        )

    where = []
    for m, p, car, st in cars:
        points = g._u(p + 0x9C)
        where.append(
            (
                m,
                g._u(p + 0x2C),
                car,
                st,
                points,
                [g._u(points + 0x10C * k + 0x100) for k in range(4)],
            )
        )

    def row():
        o = b""
        for m, b, car, st, points, wheels in where:
            o += g.rd(b + 0x580, 12) + g.rd(b + 0x5D0, 12) + g.rd(b + 0x530, 12)
            o += b"".join(g.rd(points + 0x10C * k + 4, 4) for k in range(4))
            o += b"".join(g.rd(w + 0xC4, 4) for w in wheels)
            o += (
                g.rd(m + 0xCC, 4)
                + g.rd(m + 0x8C, 4)
                + g.rd(wheels[2] + 0xB0, 4)
                + g.rd(wheels[0] + 0xB0, 4)
            )
            o += bytes(g.rd(st + 0x210 + 4 * k, 1)[0] for k in range(4)) + g.rd(
                car + 0x64, 4
            )
        return o

    d.state(f"{track} start", rd)
    seen = set()
    for i in range(ticks):
        controls = b""
        for c, way in zip(human, drivers, strict=True):
            g.controls(c, **way(i))
            controls += b"".join(g.rd(c[0] + o, 4) for o in CONTROLS)
        g.step()
        data = controls + row() + b"".join(vibrations(g, p) for p in range(len(human)))
        assert len(data) == width
        at = len(head) + width * i
        table[at : at + width] = data
        seen |= {
            g.rd(where[c][4] + 0x10C * k + 0x106, 1)[0]
            for c in range(len(cars))
            for k in range(4)
        }
    d.state("end", rd)
    d.save(f"{out}/{name}.bin")
    print(
        name,
        "state",
        g.race_state,
        "surfaces",
        sorted(seen),
        "progress",
        [round(g._f(c[2] + 0x64), 3) for c in cars],
        flush=True,
    )
    for o, v in zip((0x1AC, 0x1A0, 0x168, 0x16C), old, strict=True):
        g.w32(profile + o, v)


def main():
    n, out, *which = sys.argv[1:]
    os.makedirs(out, exist_ok=True)
    with Game(int(n)) as g:
        g.unlock_all()
        for word in which or RACES:
            name, _, ticks = word.partition(":")
            try:
                race(g, name, out, int(ticks or 500))
            except (
                RuntimeError,
                TimeoutError,
                ValueError,
                subprocess.CalledProcessError,
            ) as x:
                print(name, "FAILED", repr(x), flush=True)


if __name__ == "__main__":
    main()
