#!/usr/bin/env python3
"""Races of the RUNNING original for rust/crates/fr3-sim/tests/sim-drivetrain_race.rs: countdown and start with the engine at a chosen speed, manual gears, boost,
handbrake, reverse, rev limiter, split screen, the change of cars in RELAY.
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/sim-drivetrain_live.py INSTANCE OUT_DIR [NAME ...]
One file OUT_DIR/NAME.bin per race: states "TRACK start" and "end" (whole worlds), in "end" also the table at TABLE: u32 ticks, humans, cars, 1 when the countdown has just begun
at the start; then per tick for each human the grid index of his car and the words CONTROLS of its model before the tick, for each car the words ROW after it, and for each human
his vibrations (0x8d8c60, 0x8d8c28: bit 0 rev limiter, bits 1..4 skid) and the field of view of his camera."""

import os
import shutil
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
import world_dump  # noqa: E402
from navigate import Game  # noqa: E402

TABLE = 0x7FE00000
PROFILE = 0x8D9960  # + 0x1dc * profile
CONTROLS = (0x04, 0x14, 0x18, 0x1C, 0x20, 0x24, 0x44, 0xB4)
# words of the model: gear and hold, pedals, clutch, start, pressure, load, engine, gearbox, drive, speed, flags
ROW = (
    0x04,
    0x10,
    0x30,
    0x34,
    0x38,
    0x3C,
    0x50,
    0x60,
    0x74,
    0x80,
    0x88,
    0x8C,
    0x94,
    0x98,
    0xA0,
    0xA8,
    0xAC,
    0xB0,
    0xB4,
    0xBC,
    0xC4,
    0xD0,
    0xD4,
    0xDC,
    0xE4,
    0xFC,
)
# start: engine speed in the countdown for each human, as a part of the speed of the greatest power
RACES = dict(
    manual=dict(
        track="FLORB",
        car="RS500",
        mode="RACING_BOOST",
        laps=1,
        ai=3,
        difficulty=3,
        manual=True,
        start=(1.0,),
        ticks=1100,
    ),
    reverse=dict(
        track="JAPBF",
        car="COBRA",
        mode="RACING",
        ai=3,
        difficulty=2,
        start=(0.88,),
        ticks=1100,
    ),
    front=dict(
        track="ENGAF",
        car="FOCUS_FR200",
        mode="RACING_BOOST",
        ai=2,
        difficulty=1,
        manual=True,
        start=(1.4,),
        ticks=1300,
        index=1,
    ),
    split=dict(
        track="OVAL1F",
        car="TICKFORD_TS50",
        p2="VISOS",
        flow=3,
        mode="RACING_BOOST",
        ai=2,
        difficulty=3,
        start=(1.0, 0.6),
        ticks=900,
    ),
    slow=dict(
        track="ALASBF",
        car="ESCORT_RS2000_73",
        mode="RACING_BOOST",
        ai=2,
        difficulty=2,
        manual=True,
        start=(1.1,),
        ticks=700,
        index=23,
    ),
    # the change comes by itself after 3 s, with the engine at its limiter
    relay=dict(challenge="OLD_2", place=0.95, ticks=700),
)


class Driver:
    """Phases of the race after GO, in seconds; the car is held near the middle of the track."""

    def __init__(s, g, player, start, dt):
        s.g, s.player, s.start, s.dt = g, player, start, dt
        s.n = 0
        s.last = 0.0
        s.wait = 0

    def __call__(s, c):
        g, m = s.g, c[0]
        engine = g._u(c[3] + 0x2A4)
        rpm, peak, most = g._f(m + 0x8C), g._f(engine + 0x2C), g._f(engine + 0x30)
        gear = struct.unpack("<b", g.rd(m + 0x11, 1))[0]
        if g.rd(m + 0x12, 1)[0]:
            return dict(throttle=float(rpm < s.start * peak))
        g._f(c[3] + 0x234)
        side = g._f(c[2] + 0x100) + g._f(c[2] + 0x104)
        slope, s.last = (side - s.last) / s.dt, side
        steer = max(-1.0, min(1.0, -0.03 * side - 0.05 * slope))
        t = s.n * s.dt
        s.n += 1
        s.wait -= 1
        out = dict(throttle=1.0, steer=round(steer * 127) / 127)
        if s.start is None:  # RELAY: too low a gear just before the change
            if 0 < g._f(0x8E1340) < 0.8 and gear > 1 and s.wait < 0:
                out["gear_down"] = 1
                s.wait = 20
            return out
        out["boost"] = int(1.5 < t < 1.8 or 2 < t < 2.2)
        shift = 0
        if t < 5:
            shift = gear < 1 or rpm > 0.93 * most
        elif t < 5.6:
            out.update(handbrake=1, steer=0.8)
        elif t < 6.5:
            pass
        elif t < 11:  # to a stop, then backwards
            out.update(throttle=0.0, brake=1.0)
            shift = -(gear > -1 and rpm < 3000)
            if not g.is_auto(c) and gear == -1:
                out.update(throttle=1.0, brake=0.0)
        else:  # forwards again, in first gear up to the limiter
            shift = gear < 1
        if shift and s.wait < 0 and not g.is_auto(c):
            out["gear_up" if shift > 0 else "gear_down"] = 1
            s.wait = 12
        return out


def view(g, director):
    """field of view of the camera of a director"""
    return g.rd(g._u(g._u(director + 8) + 4) + 0x10C, 4)


def race(g, name, out):
    s = dict(RACES[name])
    ticks, start, place = s.pop("ticks"), s.pop("start", (None,)), s.pop("place", None)
    g.index = s.pop("index", 13)
    g.leave_race()
    profile = PROFILE + 0x1DC * g.profile
    old = [g._u(profile + o) for o in (0x168, 0x16C, 0xE0)]
    g.challenge(s["challenge"]) if "challenge" in s else g.race(**s)
    g.w32(0x8FDC34, g.index)
    g.scripted()
    g.w32(profile + 0x168, 1, 1)
    track = "".join(chr(b) for b in g.rd(g._u(0x5917B4), 16)).split("\0")[0]
    if place is None:
        g.skip_intro()
        g.freeze()
        while not any(g.rd(c[0] + 0x12, 1)[0] for c in g.cars()):
            g.step()
    else:
        g.wait_go()
        g.w32(profile + 0xE0, 0)
        g.wf(0x8E1330, 3.0)
        for c in g.cars():
            team = g._u(c[2] + 0x11C)
            if team in (1, 5):
                g.place(c, place, -2.0 if team == 5 else 2.0, 35.0)
        g.step(5)
    folder = f"{out}/snapshot_{name}"
    g.snapshot(folder)
    try:
        d = world_dump.Dump(folder, fresh=True)
    finally:
        shutil.rmtree(folder)
    cars = g.cars()
    session = g._u(0x592278)

    def car_of(player):
        entity = g._u(g._u(session + 4) + 0x1B4 + 4 * player)
        return next(c for c in cars if c[2] == g._u(entity + 4))

    humans = len(start)
    dt = g._f(0x8E3550)
    directors = [g._u(g.call(0x4EBBB0, session, p)[0] + 4) for p in range(humans)]
    drivers = [Driver(g, p, start[p], dt) for p in range(humans)]
    head = struct.pack("<4I", ticks, humans, len(cars), place is None)
    width = 4 * (humans * (1 + len(CONTROLS)) + len(cars) * len(ROW) + 2 * humans)
    size = len(head) + width * ticks
    d.ranges.append((TABLE, size))
    table = bytearray(head.ljust(size, b"\0"))

    def rd(a, n):
        return (
            bytes(table[a - TABLE : a - TABLE + n])
            if TABLE <= a < TABLE + size
            else g.rd(a, n)
        )

    d.state(f"{track} start", rd)
    seen = dict(gears=set(), starts=set(), loops=set(), changes=0, state=set())
    first = car_of(0)
    for i in range(ticks):
        data = b""
        for p, drive in enumerate(drivers):
            c = car_of(p)
            if g._u(c[2] + 0x11C) == 5:
                g.controls(c, **drive(c))
            data += struct.pack("<I", cars.index(c)) + b"".join(
                g.rd(c[0] + o, 4) for o in CONTROLS
            )
        g.step()
        for c in cars:
            data += b"".join(g.rd(c[0] + o, 4) for o in ROW)
        for p in range(humans):
            loops = (
                g._u(0x8D8C60 + 4 * p),
                *struct.unpack("<4I", g.rd(0x8D8C28 + 16 * p, 16)),
            )
            loops = sum(1 << k for k, x in enumerate(loops) if x)
            data += struct.pack("<I", loops) + view(g, directors[p])
            seen["loops"].add(loops)
        assert len(data) == width
        table[len(head) + width * i : len(head) + width * (i + 1)] = data
        me = car_of(0)
        seen["gears"].add(struct.unpack("<b", g.rd(me[0] + 0x11, 1))[0])
        seen["starts"].add(tuple(g._u(car_of(p)[0] + 0x50) for p in range(humans)))
        seen["changes"] += me != first
        seen["state"].add(g.race_state)
        first = me
    d.state("end", rd)
    d.save(f"{out}/{name}.bin")
    print(name, track, seen, flush=True)
    for o, v in zip((0x168, 0x16C, 0xE0), old, strict=True):
        g.w32(profile + o, v)


def main():
    n, out, *which = sys.argv[1:]
    os.makedirs(out, exist_ok=True)
    with Game(int(n)) as g:
        g.unlock_all()
        for name in which or RACES:
            try:
                race(g, name, out)
            except (RuntimeError, TimeoutError, ValueError, StopIteration) as x:
                print(name, "FAILED", repr(x), flush=True)


if __name__ == "__main__":
    main()
