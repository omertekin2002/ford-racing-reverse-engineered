#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-track*.rs, made by the original's functions in the emulator.
  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-track_vectors.py tracks DIR     DIR from sim-track_tracks.py: every line as loaded, its grid, and calls of the line and progress functions on it -> sim-track_tracks.txt
  $PY sim-track_vectors.py calls          triggers, positions, distances, wrong way on random states of the race snapA -> sim-track_calls.txt
  $PY sim-track_vectors.py ghost SNAP     a TIMEATTACK snapshot at GO: laps with real ticks, the ghost after every tick -> sim-track_ghost.bin
  $PY sim-track_vectors.py states SNAP    single calls of the ghost's tick 0x4e26d0 and line crossing 0x4dcf40 on random states, any TIMEATTACK snapshot -> sim-track_states.txt
Numbers are the bits of f32 in hex. A digest is FNV-1a, 64 bits, over 32-bit words."""

import math
import os
import pickle
import random
import struct
import sys
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
from navigate import names  # noqa: E402
from trace import Sim, script  # noqa: E402

SNAP = R + "/artifacts/reference/work/numeric-oracle/snapA"
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-track_"
TRACK = 0x8F9E30


def bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


class Digest:
    def __init__(d):
        d.h = 0xCBF29CE484222325

    def add(d, *words):
        for w in words:
            d.h = ((d.h ^ (w & 0xFFFFFFFF)) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF

    def __str__(d):
        return f"{d.h:016x}"


def lap_fractions(us):
    """What the test looks at on a track: 40 places spread over the lap, some nodes exactly, and both ends."""
    n = len(us)
    spread = [((k * 2654435761) % 2**32 >> 8) / 2**24 for k in range(40)]
    nodes = [us[k] for k in range(0, n, max(n // 12, 1))] + [us[n - 1], us[n - 2]]
    last = struct.unpack("<f", struct.pack("<I", 0x3F7FFFFF))[0]
    return spread + nodes + [last, 1.0]


class Race:
    def __init__(s, snap=SNAP):
        s.sim = Sim(snap)
        s.e = s.sim.e
        # entity and data of each car, by grid index
        s.cars = [(s.sim._u(phys + 0xC), data) for _, phys, data, _ in s.sim.cars()]
        s.out = s.e.alloc(64)

    def u(s, a, n=1):
        return s.e.ru32(a, n)

    def use(s, line):
        """Makes a dumped track line the current one."""
        e = s.e
        t = e.alloc(0xAC)
        e.w(t, line["struct"])
        for o, b in line["rows"].items():
            p = e.alloc(len(b) + 16)
            for i in range(0, len(b), 4096):
                e.w(p + i, b[i : i + 4096])
            e.wu32(t + o, p)
        e.wu32(TRACK, t)

    def vector(s, fn, *stack):
        s.e.call(fn, stack=[*stack, s.out])
        return s.u(s.out, 3)

    def node(s, u):
        return s.e.call(0x5284D0, stack=[bits(u), 0]).eax

    def store(s, fn, *stack):
        """An f32 store of the result."""
        x = s.e.call(fn, stack=stack).st0
        y = struct.unpack("<f", struct.pack("<f", x))[0]
        b = bits(y)
        return b - 1 if abs(y) > abs(x) else b


def samples(r, us, d):
    for u in us:
        n = r.node(u)
        a = (bits(u), n)
        d["node"].add(n)
        for name, fn in (
            ("centre", 0x5293A0),
            ("side", 0x529640),
            ("forward", 0x5296E0),
            ("racing", 0x5286D0),
            ("across", 0x529350),
        ):
            d[name].add(*r.vector(fn, *a))
        for x in (2.5, -7.25):
            d["at_offset"].add(*r.vector(0x529440, *a, bits(x)))
        d["line_offset"].add(r.store(0x529AE0, *a))
        for x, limited in ((0.0, 1), (3.0, 1), (-10.0, 1), (60.0, 0), (-4.5, 0)):
            r.e.call(0x528950, stack=[*a, bits(x), r.out, limited])
            d["line_plus"].add(*r.u(r.out, 3))
    for m, w in ((-110.0, 0), (-450.0, 1), (12345.0, 1), (0.0001, 0)):
        d["to_u"].add(r.store(0x529D10, bits(m), w))


def follow(r, us, n, rng):
    """Cars at random places near and far from the line, from random stored positions: 0x4d2770, 0x4e0350."""
    e, (c, v) = r.e, r.cars[0]
    cases = []
    for _ in range(20):
        u = rng.choice(
            [
                rng.random(),
                us[rng.randrange(n)],
                rng.uniform(0.997, 1.0),
                rng.uniform(0, 0.003),
            ]
        )
        u = struct.unpack("<f", struct.pack("<f", min(u, 0.99999)))[0]
        laps = rng.choice([-1, 0, 0, 1, 7])
        total = struct.unpack("<f", struct.pack("<f", laps + u))[0]
        move = rng.choice([0.0, rng.uniform(-3, 3), rng.uniform(-60, 60)])
        side = rng.choice([0.0, rng.uniform(-5, 5), rng.uniform(-80, 80)])
        there = (u + move / (n * 13.0)) % 1.0
        x, y, z = struct.unpack(
            "<3f",
            struct.pack(
                "<3I", *r.vector(0x529440, bits(there), r.node(there), bits(side))
            ),
        )
        y += rng.uniform(-1, 3)
        node = r.node(u)
        e.wf32(v + 0x64, total, u, 0.0, 0.0)
        e.w(v + 0x12, struct.pack("<h", node))
        e.wf32(v + 0x44, x, y, z, 0.0)
        e.call(0x4D2770, eax=c)
        e.call(0x4E0350, eax=c)
        before = (bits(total), bits(u), node, bits(x), bits(y), bits(z))
        after = (*r.u(v + 0x64, 4), r.u(v + 0x10) >> 16, *r.u(v + 0x100, 2))
        cases.append(" ".join(f"{q:x}" for q in before + after))
    return cases


def tracks(folder):
    r = Race()
    on_grid = pickle.load(open(f"{folder}/../grid.pkl", "rb"))
    kinds = "node centre side forward racing across at_offset line_offset line_plus to_u put".split()
    lines = []
    for name in names("tracks"):
        t = pickle.load(open(f"{folder}/{name}.pkl", "rb"))
        line = t["line"]
        r.use(line)
        us = struct.unpack(f"<{line['n']}f", line["rows"][0x24])
        d = {k: Digest() for k in kinds}
        # the rows as loaded; the fourth numbers of the cells are not data
        rows = []
        for o in (0x00, 0x04, 0x08, 0x24, 0x28, 0x2C, 0x30, 0x34):
            q = Digest()
            w = struct.unpack(f"<{len(line['rows'][o]) // 4}I", line["rows"][o])
            q.add(*([x for i, x in enumerate(w) if i % 4 != 3] if o < 0x24 else w))
            rows.append(str(q))
        samples(r, lap_fractions(us), d)
        cases = follow(r, us, line["n"], random.Random(name))
        grid = []
        for k, (start, lateral, *found) in enumerate(on_grid[name]):
            d["put"].add(*found)
            grid.append(f"{start:x},{lateral:g}")
            if t["cars"]:  # the race that had been loaded on this track
                assert struct.unpack_from("<4I", t["cars"][k], 0x64) == tuple(
                    found[:4]
                ), (name, k)
                assert struct.unpack_from("<2I", t["cars"][k], 0x100) == tuple(
                    found[5:7]
                ), (name, k)
        head = struct.unpack_from("<4I", line["struct"], 0x40)
        lines.append(
            f"track {name} {t.get('ground', name)} {line['n']} "
            + " ".join(f"{x:08x}" for x in head)
        )
        lines.append("rows " + " ".join(rows))
        lines.append("grid " + " ".join(grid))
        lines += [f"{k} {d[k]}" for k in kinds]
        lines += ["case " + q for q in cases]
        print(name, flush=True)
    write("tracks.txt", lines)


def write(name, lines):
    with open(DATA + name, "w") as f:
        f.write("\n".join(lines) + "\n")
    print(DATA + name, os.path.getsize(DATA + name))


def single(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def words(*xs):
    return " ".join(f"{x & 0xFFFFFFFF:x}" for x in xs)


class Calls(Race):
    """Random states of the six cars of snapA. Every line: name, words in, "=", words out."""

    def __init__(s):
        super().__init__()
        s.rng = random.Random(7)
        s.lines = []
        s.index = {ent: i for i, (ent, _) in enumerate(s.cars)}
        s.queue = s.u(s.u(0x5924DC) + 4)

    def line(s, name, before, after):
        s.lines.append(f"{name} {words(*before)} = {words(*after)}")

    def order(s):
        """Car list 0x13 of the session."""
        out, e = [], s.u(s.u(s.u(0x592278) + 4) + 8)
        while e:
            out.append(s.index[e])
            e = s.u(s.u(e + 4) + 0xAC)
        return out

    def triggers(s):
        """(address, data) in list order."""
        out, e = [], s.u(s.u(s.u(0x8E1070) + 4))
        while e:
            out.append((e, s.u(e + 4)))
            e = s.u(s.u(e + 4) + 4)
        return out

    def events(s):
        n = s.u(s.queue + 0x18)
        out = []
        for i in range(n):
            kind, a, b = s.u(s.queue + 0x1C + 16 * i, 3)
            out += [kind, s.index[a], b if kind == 13 else 0]
        s.e.wu32(s.queue + 0x18, 0)
        return out

    def positions(s):
        e, rng = s.e, s.rng
        for k in range(250):
            few = [single(rng.random()) for _ in range(3)]
            before = s.order()
            for _, v in s.cars:
                u = rng.choice([single(rng.random()), rng.choice(few)])
                total = single(
                    rng.choice([-1, 0, 0, 1, 1, 2]) + rng.choice([u, rng.choice(few)])
                )
                state = rng.choice(
                    [[-1], [0], [0, 0, 0, 1], [0, 0, 1, -2], [-1, 0, 1, -2]][k % 5]
                )
                place = rng.randrange(1, 7)
                e.wf32(v + 0x64, total, u)
                e.wu32(v + 0x1F4, state)
                e.w(v + 0x1D8, bytes([place]))
                before += [bits(total), bits(u), state, place]
            e.call(0x4DD2C0)
            s.line(
                "positions",
                before,
                s.order() + [e.r(v + 0x1D8, 1)[0] for _, v in s.cars],
            )

    def distances(s):
        (a, v), (b, w) = s.cars[:2]
        for _ in range(150):
            x = single(s.rng.uniform(-1, 4))
            y = single(
                s.rng.choice([x, x + s.rng.uniform(-0.01, 0.01), s.rng.uniform(-1, 9)])
            )
            s.e.wf32(v + 0x64, x)
            s.e.wf32(w + 0x64, y)
            r = []
            for fn in (0x4E8A70, 0x4E8B10):
                r.append(bits(s.e.call(fn, eax=a, edx=b).st0))
            s.line("distances", (bits(x), bits(y)), r)

    def crossings(s):
        a, v = s.cars[0]
        for _ in range(300):
            old, total, before = s.step()
            at = s.rng.choice(
                [
                    0.0,
                    1.0,
                    old[1],
                    before[1],
                    single(s.rng.random()),
                    single((old[1] + before[1]) / 2),
                ]
            )
            s.e.wf32(v + 0x64, *old, *before)
            r = [
                s.e.call(fn, eax=a, stack=[bits(at)]).eax for fn in (0x4EF940, 0x4DF590)
            ]
            s.line("crossings", [bits(x) for x in (*old, *before, at)], r)

    def step(s):
        """Progress now, its laps, progress before: a small move, often over the line, forwards or backwards."""
        rng = s.rng
        total = rng.choice([0, 1, 1, 3]) + rng.choice(
            [rng.random(), rng.uniform(-0.002, 0.002)]
        )
        before = total - rng.choice([0, 0.001, 0.001, 0.001, -0.001, 0.0001, 0.3])
        now, then = (
            (single(total), single(total % 1.0)),
            (single(before), single(before % 1.0)),
        )
        return now, total, then

    def gates(s):
        """Lists of triggers without cones, and cars that meet them."""
        e, rng = s.e, s.rng
        for _ in range(24):
            e.call(0x4EF610)
            few = [single(rng.random()) for _ in range(2)] + [0.0, 1.0]
            made, count = [], rng.choice([1, 2, 6])
            for _ in range(count):
                kind = rng.choice([3, 4, 4, 5])
                u = rng.choice([single(rng.random()), rng.choice(few)])
                offset, radius = single(rng.uniform(-4, 4)), single(rng.uniform(0, 30))
                e.call(
                    0x4EF490, eax=kind, stack=[bits(u), bits(offset), bits(radius), 0]
                )
                made += [kind, bits(u), bits(offset), bits(radius)]
            found = s.triggers()
            rows = []
            for _, d in found:
                rows += [*s.u(d + 0x1C, 7), s.u(d + 0x3C)]
            s.line("triggers", made, rows)
            place = {t: i for i, (t, _) in enumerate(found)}
            e.call(0x4EF710)
            assert all(s.u(v + 0x1FC) == found[0][0] for _, v in s.cars)
            for _ in range(25):
                i = rng.randrange(6)
                a, v = s.cars[i]
                (now, _, then), t = s.step(), rng.randrange(count)
                d = found[t][1]
                if rng.random() < 0.7:  # around the trigger
                    u = struct.unpack("<f", struct.pack("<I", s.u(d + 0x28)))[0]
                    laps, x = (
                        rng.choice([0, 1, 2]),
                        rng.choice([0.0005, 0.0005, 0.0, -0.0004]),
                    )
                    now = (single(laps + u + x), single((u + x) % 1.0))
                    then = (single(laps + u + x - 0.001), single((u + x - 0.001) % 1.0))
                last = single(
                    now[0] - rng.choice([0.05, 0.0999, 0.1, 0.1001, 1.0, 5.0])
                )
                at = struct.unpack("<3f", struct.pack("<3I", *s.u(d + 0x2C, 3)))
                at = [single(x + rng.uniform(-12, 12)) for x in at]
                forced = int(rng.random() < 0.15)
                for _, w in s.cars:
                    e.wu32(w + 0x1FC, found[t][0])
                e.wf32(v + 0x64, *now, *then)
                e.wf32(v + 0x110, last)
                e.wf32(v + 0x44, *at)
                e.wu32(s.queue + 0x18, 0)
                e.call(0x4EF7A0, eax=a, edx=forced)
                events = s.events()
                events = [
                    place[x] if j % 3 == 2 and events[j - 2] == 13 else x
                    for j, x in enumerate(events)
                ]
                after = [place[s.u(w + 0x1FC)] for _, w in s.cars]
                s.line(
                    "check",
                    [i, t, forced, *(bits(x) for x in (*now, *then, last, *at))],
                    [s.u(v + 0x110), *after, *events],
                )

    def wrong_way(s):
        e, rng, (a, v) = s.e, s.rng, s.cars[0]
        n = s.u(s.u(TRACK) + 0x94)
        e.hook(0x52DF60, lambda e: None, pop=0x28)
        for _ in range(250):
            u = single(rng.random())
            old = single(rng.choice([u, (u - 0.0005) % 1.0, rng.random(), 0.9999]))
            node = rng.choice([s.node(u), rng.randrange(n)])
            side = single(rng.choice([rng.uniform(-10, 10), rng.uniform(-45, 45)]))
            offset = single(rng.uniform(-3, 3))
            heading = [
                struct.unpack("<f", struct.pack("<I", x))[0]
                for x in s.vector(0x5296E0, bits(u), s.node(u))
            ]
            k = rng.choice([-1, 1, -0.3, -0.21, -0.19])
            across = (1 - k * k) ** 0.5
            f = [
                single(heading[0] * k + heading[2] * across),
                single(rng.uniform(-0.1, 0.1)),
                single(heading[2] * k - heading[0] * across),
            ]
            e.wf32(v + 0x68, u, 0.0, old)
            e.w(v + 0x12, struct.pack("<h", node))
            e.wf32(v + 0x100, side, offset)
            e.wf32(v + 0x34, *f)
            shown = e.call(0x52E390, stack=[bits(320.0), bits(160.0), a, 0x8FC0C8]).eax
            s.line(
                "wrong_way",
                [bits(u), bits(old), node, *(bits(x) for x in (side, offset, *f))],
                [shown],
            )

    def updates(s):
        """0x4dfe50 without the functions of other areas: 0x4dcee0, 0x4e06b0, 0x4e0cd0, 0x517930, 0x4dd3e0. No ghost in this race."""
        e, rng = s.e, s.rng
        called = []
        for i, fn in enumerate((0x4DCEE0, 0x4E06B0, 0x4E0CD0, 0x517930, 0x4DD3E0)):
            e.hook(fn, lambda e, i=i: called.append(i))
        state = s.u(0x5917B4) + 0xC10
        e.call(0x4EF610)
        for u in (1.0, 0.4):
            e.call(0x4EF490, eax=3 if u < 1 else 4, stack=[bits(u), 0, 0, 0])
        found = s.triggers()
        place = {t: i for i, (t, _) in enumerate(found)}
        for _ in range(400):
            i = rng.randrange(6)
            a, v = s.cars[i]
            slot = 0x8ECF88 + 0x31C * i
            model = s.u(v + 0xC0)
            node = rng.choice([0, 1, 130, 200, 326, 325])
            us = s.u(s.u(TRACK) + 0x24)
            u = struct.unpack("<f", e.r(us + 4 * node, 4))[0]
            u = single(u + rng.random() / 330)
            total = single(rng.choice([-1, 0, 1]) + u)
            there = single((u + rng.uniform(-0.002, 0.003)) % 1.0)
            at = struct.unpack(
                "<3f",
                struct.pack(
                    "<3I",
                    *s.vector(
                        0x529440, bits(there), s.node(there), bits(rng.uniform(-6, 6))
                    ),
                ),
            )
            race_state, finish = (
                rng.choice([3, 3, 3, 1, 6]),
                rng.choice([-1, 0, 0, 0, 1, -2]),
            )
            control = rng.choice([1, 2, 4, 5, 6])
            hidden, dt = int(rng.random() < 0.1), rng.choice([0.0166, 0.0083])
            times = [single(rng.uniform(0, 200)) for _ in range(2)]
            speed, flame = (
                rng.uniform(5, 40),
                rng.choice([0, 0, 1.0, rng.random(), 0.01]),
            )
            boost = rng.choice([0, 0, 0.005, rng.uniform(0, 7)])
            t = rng.randrange(2)
            last = single(rng.uniform(-2, 1))
            e.wf32(v + 0x64, total, u, 9.0, 9.0)
            e.w(v + 0x12, struct.pack("<h", s.node(u)))
            e.wf32(v + 0x44, *at)
            e.wu32(state, race_state)
            e.wu32(v + 0x1F4, finish)
            e.wu32(v + 0x11C, control)
            e.wf32(0x5948C8, dt)
            e.wf32(v + 0x1E0, times[0])
            e.wf32(v + 0x1EC, times[1])
            e.wf32(v + 0xD4, speed)
            e.wf32(v + 0x220, flame)
            e.wf32(v + 0x1E4, boost)
            e.wf32(model + 0x74, 2.0)
            e.wf32(v + 0x100, 3.0, 4.0)
            e.wf32(v + 0x110, last)
            e.wu32(v + 0xCC, 0)
            e.wu32(v + 0x1FC, found[t][0])
            e.wf32(v + 0x23C, 0.5, 0.5)
            flags = s.u(v + 0xC4) + 0x70
            e.wu32(flags, s.u(flags) & ~1 | (1 - hidden))
            e.wu32(s.queue + 0x18, 0)
            called.clear()
            before = [i, race_state, finish, control, hidden, t, s.node(u)]
            before += [
                bits(x) for x in (dt, total, u, *at, *times, speed, flame, boost, last)
            ]
            e.call(0x4DFE50, eax=a)
            events = s.events()
            events = [
                place[x] if j % 3 == 2 and events[j - 2] == 13 else x
                for j, x in enumerate(events)
            ]
            after = [
                *s.u(v + 0x64, 4),
                s.u(v + 0x10) >> 16,
                *s.u(v + 0x100, 2),
                s.u(v + 0x10C),
                s.u(v + 0x110),
            ]
            after += [
                s.u(v + 0x1E0),
                s.u(v + 0x1EC),
                s.u(v + 0x1F4),
                s.u(v + 0x1E4),
                s.u(v + 0x220),
                s.u(model + 0x74),
            ]
            after += [
                *s.u(v + 0x23C, 2),
                place[s.u(v + 0x1FC)],
                s.u(slot + 0x208),
                *s.u(slot + 0x224, 2),
            ]
            s.line("update", before, [*after, sum(1 << c for c in called), *events])


def ghost(snap, out=None):
    """Five laps of a time attack by whole ticks. The car is put before the line four times, so that a lap takes 5 to 12 s."""
    s = Sim(snap)
    e, car = s.e, s.cars()[0]
    v = car[2]
    g = s._u(s._u(v + 0x88) + 4)
    wheel = s._u(s._u(g + 0xB8))
    hub = s._u(s._u(g + 0xB4))
    moving = s._u(s._u(g + 0xC0))
    drawn = s._u(g + 0xAC) + 0x70
    view = next(
        a
        for a in range(0x8F4688, 0x8F4688 + 7 * 0x13C, 0x13C)
        if s._u(a) == s._u(v + 0x88)
    )
    held = script("0:t=1,200:s=0.2,300:s=-0.3,420:s=0,900:t=0.8;s=0.1,1300:s=0;t=1")
    # tick: (progress, metres to the right, speed)
    places = {
        2: (-0.003, 0.0, 45.0),
        700: (0.996, 1.0, 50.0),
        760: (1.03, 8.0, 20.0),
        1500: (1.997, 0.0, 50.0),
        1900: (2.996, -2.0, 55.0),
        2300: (3.997, 0.0, 40.0),
        2330: (4.3, 0.0, 30.0),
    }
    e.wf32(0x8E1620, 0.0)  # no target time: beating it would end the race
    rows, full = [], []
    s._held = {}

    def cells(at, count):
        return [x for k in range(count) for x in e.ru32(at + 16 * k, 3)]

    for i in range(2650):
        s.controls(car, **held(i))
        if i in places:
            s.place(car, *places[i])
        s.tick()
        before = [*cells(v + 0x14, 4), *e.ru32(v + 0x64, 4), s._u(v + 0x1F4)]
        after = [
            *e.ru32(g + 0x120, 11),
            *cells(g + 0x14C, 4),
            *cells(g + 0x14, 4),
            s._u(drawn) & 1,
        ]
        after += [
            s._u(view + 0x12C),
            s._u(view + 0x130),
            s._u(hub + 0x20),
            s._u(wheel + 0x24),
            s._u(moving + 8) & 1,
        ]
        d = Digest()
        d.add(*after)
        if i % 100 == 99:  # and the samples
            for count, places_, rotations, times in (
                (after[2], 0x20C, 0x214C, 0x408C),
                (after[3] + 1, 0x485C, 0x679C, 0x86DC),
            ):
                d.add(
                    *cells(g + places_, count),
                    *(e.ru32(g + rotations, 4 * count) if count else ()),
                )
                d.add(*(e.ru32(g + times + 4 * k) for k in range(count)))
        rows.append(struct.pack("<17IQ", *before, d.h))
        full.append(" ".join(f"{x:x}" for x in after))
    raw = struct.pack("<I", s._u(0x8E3550)) + b"".join(rows)
    with open(out or DATA + "ghost.bin", "wb") as f:
        f.write(struct.pack("<I", len(raw)) + zlib.compress(raw, 9))
    with open(R + "/artifacts/reference/work/sim-track/ghost_full.txt", "w") as f:
        f.write("\n".join(full))
    print(len(rows), "ticks", os.path.getsize(out or DATA + "ghost.bin"), "bytes")


def states(snap, count=240):
    """Rows: op, tick, ghost numbers, spline, pose, spin, car progress and pose, first index and rows of the best samples = what they became, digest of the samples."""
    s = Sim(snap)
    e, rng = s.e, random.Random(11)
    v = s.cars()[0][2]
    car = next(a for a in chain(s._u) if s._u(a + 4) == v)
    ghost = s._u(v + 0x88)
    g = s._u(ghost + 4)
    wheels = [s._u(s._u(g + 0xB8 + 0x1C * w)) for w in range(4)]
    hubs = [s._u(s._u(g + 0xB4 + 0x1C * w)) for w in range(4)]
    moving = s._u(s._u(g + 0xC0))
    drawn = s._u(g + 0xAC) + 0x70
    view = next(
        a for a in range(0x8F4688, 0x8F4688 + 7 * 0x13C, 0x13C) if s._u(a) == ghost
    )
    # every sample of both laps holds numbers of its own; the test makes the same
    plain = [
        [x for i in range(500) for x in (i, -0.5 * i, 0.25 * i, 0.0)],
        [x for i in range(500) for x in (i / 512, 0.0, -i / 1024, 1.0)],
        [0.5 * i for i in range(500)],
    ]
    vector = lambda size: [single(rng.uniform(-size, size)) for _ in range(3)]  # noqa: E731
    lines = []

    def cells(at, n):
        return [x for k in range(n) for x in e.ru32(at + 16 * k, 3)]

    def put(at, vectors):
        for k, x in enumerate(vectors):
            e.wf32(at + 16 * k, *x)

    for row in range(count):
        for lap in ((0x20C, 0x214C, 0x408C), (0x485C, 0x679C, 0x86DC)):
            for at, x in zip(lap, plain, strict=True):
                e.wf32(g + at, *x)
        n = rng.choice([1, 2, 3, 4, 7, 7])
        first = rng.choice([0, 0, 0, 200, 500 - n])
        dt = single(rng.choice([0.0166, 0.0083, 0.1, 0.7]))
        t = first * 0.5 + rng.random() * 0.1
        best = []
        for k in range(n):
            p, q = (
                [x + 12 * k for x in vector(3)],
                [rng.uniform(-1, 1) for _ in range(4)],
            )
            size = sum(x * x for x in q) ** 0.5
            if k and rng.random() < 0.3:
                q, size = (
                    best[-1][3:7],
                    1.0,
                )  # the same rotation, sometimes with the other sign
                q = (
                    [x * rng.choice([1, -1]) for x in q]
                    if rng.random() < 0.2
                    else [-x for x in q]
                )
            best.append([single(x) for x in (*p, *(x / size for x in q), t)])
            t += rng.choice([0.5, 0.5146, rng.uniform(0.01, 0.6)])
        for k, b in enumerate(best):
            i = first + k
            e.wf32(g + 0x485C + 16 * i, *b[:3], 0.0)
            e.wf32(g + 0x679C + 16 * i, *b[3:7])
            e.wf32(g + 0x86DC + 4 * i, b[7])
        last = first + n - 1
        index = rng.randrange(max(first, 1), max(last - 1, first + 1, 2))
        if last < 2 or (not first and rng.random() < 0.3):
            index = 0
        index = min(index, max(last - 2, 0))  # the game stops at the last but one
        have = rng.choice([0, 1, 1, 1])
        lap_time = single(rng.uniform(0, 90))
        record_time = single(rng.choice([lap_time, 0.0, rng.uniform(0, 3)]))
        numbers = [
            rng.choice([0, 1, 1, 1, 1]),
            have,
            rng.choice([0, 1, 5, 499, 500]),
            last,
            index,
        ]
        play = best[min(max(index - first, 0), n - 1)][7] + rng.choice(
            [-dt, 0.0, rng.uniform(0, 0.5)]
        )
        crossed = rng.choice([-1.0, 0.0, 1.0])
        times = [
            single(x)
            for x in (
                rng.choice([lap_time, rng.uniform(0, 90)]),
                lap_time,
                play,
                record_time,
                crossed,
                rng.choice([record_time, 0.0, record_time + 0.4]),
            )
        ]
        e.wu32(g + 0x120, *numbers)
        e.wf32(g + 0x134, *times)
        near = best[min(max(index - first, 0), n - 1)][:3]
        spline = [
            [single(x + y) for x, y in zip(near, vector(4), strict=True)]
            for _ in range(2)
        ] + [vector(12), vector(12)]
        put(g + 0x14C, spline)
        turned = [
            [single(math.cos(a := rng.uniform(-3.2, 3.2))), 0.0, single(math.sin(a))]
        ]
        turned += [[0.0, 1.0, 0.0], [-turned[0][2], 0.0, turned[0][0]]]
        old = [
            *turned,
            rng.choice(
                [
                    spline[0],
                    [single(x + y) for x, y in zip(near, vector(1), strict=True)],
                    [0.0] * 3,
                ]
            ),
        ]
        put(g + 0x14, old)
        spin = single(rng.uniform(-3.14159, 3.14159))
        for x in wheels:
            e.wf32(x + 0x24, spin)
        a, b = rng.uniform(-3.2, 3.2), rng.uniform(-1.5, 1.5)
        ca, sa, cb, sb = math.cos(a), math.sin(a), math.cos(b), math.sin(b)
        pose = [[ca, sa * sb, -sa * cb], [0.0, cb, sb], [sa, -ca * sb, ca * cb]]
        pose = [[single(x) for x in w] for w in pose]
        pose.append(
            [
                single(x + y)
                for x, y in zip(near, vector(rng.choice([3, 15, 40])), strict=True)
            ]
        )
        put(v + 0x14, pose)
        total = single(
            rng.choice(
                [
                    crossed + 0.5,
                    crossed + 1,
                    crossed + 1.0001,
                    -0.0001,
                    0.0,
                    0.5,
                    0.50001,
                ]
            )
        )
        e.wf32(v + 0x64, total)
        e.wf32(0x8E3550, dt)
        e.wu32(drawn, s._u(drawn) & ~1)
        e.wf32(view + 0x12C, 0.25, 0.25)
        e.wu32(moving + 8, s._u(moving + 8) | 1)
        for x in hubs:
            e.wf32(x + 0x20, 0.125)
        op = row % 3 == 2
        s.call(0x4DCF40 if op else 0x4E26D0, eax=car if op else ghost)
        before = [int(op), bits(dt), *numbers]
        flat = lambda vs: [bits(x) for w in vs for x in w]  # noqa: E731
        before += [
            *map(bits, times),
            *flat(spline),
            *flat(old),
            bits(spin),
            bits(total),
            *flat(pose),
            first,
            *flat(best),
        ]
        after = [
            *e.ru32(g + 0x120, 11),
            *cells(g + 0x14C, 4),
            *cells(g + 0x14, 4),
            s._u(drawn) & 1,
        ]
        after += [s._u(view + 0x12C), s._u(view + 0x130), s._u(moving + 8) & 1]
        after += [s._u(x + 0x20) for x in hubs] + [s._u(x + 0x24) for x in wheels]
        d = Digest()
        for lap in ((0x20C, 0x214C, 0x408C), (0x485C, 0x679C, 0x86DC)):
            d.add(
                *cells(g + lap[0], 500),
                *e.ru32(g + lap[1], 2000),
                *e.ru32(g + lap[2], 500),
            )
        lines.append(f"{words(*before)} = {words(*after)} {d}")
    write("states.txt", lines)


def chain(u):
    """The cars of update list 3."""
    a = u(u(u(0x8DB740 + 12) + 4))
    while a:
        yield a
        a = u(u(a + 4) + 4)


def calls():
    s = Calls()
    for part in (
        s.positions,
        s.distances,
        s.crossings,
        s.wrong_way,
        s.gates,
        s.updates,
    ):
        part()
    write("calls.txt", s.lines)


if __name__ == "__main__":
    globals()[sys.argv[1]](*sys.argv[2:])
