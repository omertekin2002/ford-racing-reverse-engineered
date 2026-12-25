#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-tyres.rs: calls of the original's tyre, suspension, steering and aero functions on random states.
  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY scripts/reference/probes/sim-tyres_vectors.py calls OUT.bin [ROUNDS] [SEED] [RANGES] [wild]    (wild: also states that a race hardly has) states "N before", "N FUNCTION ARG.." of round N (one car per round)
  $PY scripts/reference/probes/sim-tyres_vectors.py race OUT.bin SNAPSHOT TICK,TICK.. CAR,CAR.. "SCRIPT" [RANGES]    the same calls inside whole ticks of a race (script of trace.py)
  $PY scripts/reference/probes/sim-tyres_vectors.py runs OUT.bin [RANGES] [TICKS]             whole runs of car-tyres-suspension_sim.py on a plane: states "NAME start", "NAME end" and a table by tick
  $PY scripts/reference/probes/sim-tyres_vectors.py rumble OUT.json                           surface vibration 0x498010 over changing surfaces
RANGES: output of the example world_ranges for snap_race0 (default: snap_race0/world_ranges.txt, made by world_dump.py)."""

import importlib
import json
import os
import random
import struct
import sys

from unicorn import UC_HOOK_CODE

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path[:0] = [R + "/scripts/reference", R + "/scripts/reference/probes"]
M = importlib.import_module("car-tyres-suspension_model")
W = importlib.import_module("world_dump")

SNAP = R + "/artifacts/reference/snap_race0"
ARGS = 0x7FF10000  # memory that the game does not have: result of the call, step length of an integrator stage (0: the substep)
PROFILE = 0x8D9960


def S(x):
    """Store to an f32: truncates."""
    return float(M.S(x))


def dump(e, snapshot, ranges):
    """A Dump of what World::load reads, with the arguments, the track record and an event queue that is not yet filled."""
    d = W.Dump.__new__(W.Dump)
    d.states = []
    track = e.ru32(e.ru32(0x5917B4) + 0xC30)
    gameplay = e.ru32(e.ru32(0x5924DC) + 4)
    r = (
        [tuple(int(x, 16) for x in line.split()) for line in open(ranges)]
        if ranges
        else W.ranges(snapshot)
    )
    d.ranges = []
    for a, n in sorted(
        r + [(track + 0x60, 0x20), (gameplay, 0x330), (e.ru32(0x595260), 0x470)]
    ):
        if d.ranges and a <= d.ranges[-1][0] + d.ranges[-1][1]:
            b, m = d.ranges[-1]
            d.ranges[-1] = (b, max(m, a + n - b))
        else:
            d.ranges.append((a, n))
    d.ranges.append((ARGS, 16))
    return d


class Calls:
    def __init__(s, seed, ranges=None, wild=False):
        s.wild = wild
        s.e = e = M.V.E()
        s.rnd = random.Random(seed)
        s.args = [0.0] * 4
        s.d = dump(e, SNAP, ranges)
        s.track = e.ru32(e.ru32(0x5917B4) + 0xC30)
        s.profile = PROFILE + 0x1DC * max(e.ru32(0x8D9830), 0)
        s.marks = {}
        e.u.hook_add(
            UC_HOOK_CODE, lambda u, a, n, _: s.mark(a), None, 0x4FF479, 0x4FF479
        )
        e.u.hook_add(
            UC_HOOK_CODE, lambda u, a, n, _: s.mark(a), None, 0x4FF658, 0x4FF658
        )
        for a in (0x40A860, 0x40A4E0, 0x4984C0):
            e.hook(a, lambda e: None)

    def mark(s, a):
        if a in s.marks:
            s.marks[a]()

    def rd(s, a, n):
        return struct.pack("<4f", *s.args) if a == ARGS else s.e.r(a, n)

    def state(s, name):
        s.d.state(name, s.rd)

    def scramble(s, c):
        e, U, pick = s.e, s.rnd.uniform, s.rnd.choice
        M.scramble(c, U, pick)
        T = S(pick([0.0166, 0.0166, 0.0083, 0.0333]))
        sub = pick([T, T, S(T / 2)])
        for a, x in (
            (0x594A7C, T),
            (0x8E3550, T),
            (0x5948C8, sub),
            (0x5948D0, S(1 / M.X(sub))),
        ):
            e.wf32(a, x)
        for i in range(
            14
        ):  # flowing water: 0x4fdbf0 then adds forces that its caller clears
            while e.r(c.p[i] + 0x106, 1)[0] in (29, 30, 31, 32):
                e.w(c.p[i] + 0x106, bytes([s.rnd.randrange(1, 45)]))
        e.wu32(s.track + 0x6C, pick([1, 6, 1, 4]))
        e.wu32(s.track + 0x74, pick([1, 2, 3]))
        human = c.kind == M.HUMAN
        e.wu32(s.profile + 0x1AC, pick([1, 2, 3, 3]) if human else 1)
        e.wf32(s.profile + 0x198, U(0, 1))
        e.wf32(s.profile + 0x1A0, U(0, 1.5))
        e.wf32(c.st + 0x2F4, pick([0, 0, 0.3]))
        e.wf32(c.m + 0xE4, pick([U(-3, 3), U(-5, 60)]))
        e.wf32(c.m + 0x8C, U(500, 9000))
        e.wf32(c.m + 0x90, U(0, 6.2))
        e.w(c.m + 0x11, bytes([pick([0, 0, 1, 2])]))
        e.wf32(c.m + 0x100, 0.0)
        e.wu32(c.m + 0x50, 0)  # no super start and no boost force in 0x50cef0
        for i in range(4):
            e.wf32(c.W[i] + 0xEC, pick([U(-0.002, 0.002), U(-0.05, 0.05)]))
            e.wf32(c.p[i] + 0xF0, pick([0, U(-0.03, 0.03)]))
            if s.rnd.random() < 0.15:  # a wheel far up in its travel
                for j in range(5):
                    e.wf32(c.p[i] + 4 + 16 * j, U(0.1, 0.4))
        # the other cars around this one for the slipstream
        me = e.rf32(c.ent + 0x64)
        length = e.rf32(e.ru32(0x8F9E30) + 0x48)
        for k in range(6):
            m = M.V.models(e)[k]
            ent = e.ru32(e.ru32(e.ru32(m) + 0xC) + 4)
            if ent != c.ent:
                e.wf32(
                    ent + 0x64,
                    me
                    + pick([U(-60, 60), U(0, 50), U(0, 50)]) / length
                    + pick([0, 0, 0, 1]),
                )
            e.wf32(ent + 0x100, U(-2, 2))
            e.wf32(ent + 0x104, U(-0.5, 0.5))
        gameplay = e.ru32(e.ru32(0x5924DC) + 4)
        e.wu32(gameplay + 0x18, 0)
        if s.wild:
            s.extremes(c)
        M.zero_acc(c)

    def extremes(s, c):
        """Edges and rare states: all control types, standing cars, any attitude and slope, speeds beyond the tables, replays."""
        e, U, pick = s.e, s.rnd.uniform, s.rnd.choice
        if c.kind == M.HUMAN:
            e.wu32(c.ent + 0x11C, pick([5, 5, 5, 3, 2]))
        else:
            e.wu32(c.ent + 0x11C, pick([1, 1, 2, 3]))
        c.kind = e.ru32(c.ent + 0x11C)
        speed = pick([0.0, U(-0.01, 0.01), U(8.8, 9.1), U(60, 160), U(-30, 30)])
        yaw, slide = (
            U(-3.14, 3.14),
            pick([0.0, U(-3.14, 3.14), U(0.17, 0.18), U(-0.18, -0.17)]),
        )
        up = pick([0.02, 0.4, 1.5])
        rows = M.P.ortho(
            [
                [M.math.cos(yaw), U(-up, up), -M.math.sin(yaw)],
                [U(-up, up), 1, U(-up, up)],
                [M.math.sin(yaw), U(-up, up), M.math.cos(yaw)],
            ]
        )
        for i in range(3):
            e.wf32(c.b + 16 * i, *rows[i])
        v = [
            S(speed * (M.math.cos(slide) * float(f) + M.math.sin(slide) * float(r)))
            for f, r in zip(rows[2], rows[0], strict=True)
        ]
        e.wf32(c.b + 0x5D0, *v)
        for a in (0x8F256C, c.st + 0x234, c.ent + 0xD4):
            e.wf32(a, abs(speed))
        for a in (c.ph + 0x8C, c.b + 0x530):
            e.wf32(a, *pick([(0, 0, 0), (U(-6, 6), U(-6, 6), U(-6, 6))]))
        e.wf32(c.m + 0x44, pick([0, 1, -1, S(4 / 127), S(-7 / 127), S(0.9), U(-1, 1)]))
        e.wf32(c.m + 0x30, pick([0, 1, U(0, 1)]))
        e.wf32(c.m + 0xCC, pick([0, U(-1.7, 1.7), U(-1e-3, 1e-3), 1.6, -1.6]))
        flow = e.ru32(
            0x595260
        )  # replay: request +8, mode +0xc, controller of the record +0xb4
        e.wu32(flow + 8, pick([0, 0, 1, 2]))
        e.wu32(flow + 0xC, pick([1, 2, 2, 3]))
        for i in range(6):
            e.wu32(flow + 0x10 + 0xB8 * i + 0xB4, pick([1, 2, 3, 3]))
        for i in range(4):
            W, p = c.W[i], c.p[i]
            e.wf32(W + 0xC4, pick([0, 60, -60, 300, U(-61, 61), U(-3000, 3000)]))
            e.wf32(W + 0xC0, pick([0, 1, U(-1, 1)]))
            e.wf32(W + 0xF0, pick([0, U(-2000, 60000), U(-300, 300)]))
            e.wf32(W + 0xD8, pick([0, 25, 50, S(50.00001), 100]))
            e.wf32(W + 0xD4, pick([0, U(0.75, 0.9), 1.5707963]))
            e.wf32(W + 0xB0, pick([0, 1, U(20, 90)]))
            e.wf32(p + 0xF0, pick([0, S(0.0001), S(-0.0001), U(-0.0002, 0.0002)]))
            e.wf32(W + 0xEC, pick([0, U(-0.01, 0.01)]))
            n = [U(-1, 1) * up, 1.0, U(-1, 1) * up]
            size = sum(x * x for x in n) ** 0.5
            e.wf32(p + 0x74, *[S(x / size) for x in n])
            e.w(p + 0x106, bytes([pick(range(0, 45))]))

    def round(s, n):
        e, rnd = s.e, s.rnd
        ci = n % 6
        e.save()
        c = M.Car(e, ci)
        s.scramble(c)
        c = M.Car(e, ci)  # the per-car globals of 0x50c910 again
        e.wf32(0x8F256C, e.rf32(c.st + 0x234))
        e.wu32(0x8F2530, 0 if c.kind == M.HUMAN else 0xFFFFFFFF)  # player index
        s.args = [0.0] * 4
        s.state(f"{n} before {ci}")
        h = S(e.rf32(0x5948C8))
        w = rnd.randrange(4)
        stage = rnd.randrange(4)

        def call(name, fn, **k):
            def f():
                e.call(fn, **{"eax": c.m, **k})

            return name, f

        def bump():
            s.args[0] = S(e.call(0x5077F0, eax=c.p[w]).st0)

        def contact():
            for p in c.p[4:]:
                e.w(p + 0x105, b"\0")
            e.call(0x502760, eax=c.ph, stack=[e.ru32(0x5948C8)])

        def limits():
            s.marks = {
                0x4FF479: lambda: s.state(f"{n} limits_before"),
                0x4FF658: lambda: s.state(f"{n} limits"),
            }
            e.wu32(e.ru32(0x5917B4) + 0xC10, 3)
            e.call(0x4FF090, eax=c.ph, stack=[e.f(h)])
            s.marks = {}

        def force():
            e.hook(
                0x479210,
                lambda e: s.args.__setitem__(0, e.rf32(e.reg("esp") + 4)),
                pop=4,
            )
            for fn in (0x512D80, 0x5133E0):
                e.call(fn, eax=c.m)

        F = [
            ("contact", contact),
            (f"bump {w}", bump),
            (
                f"spring {stage}",
                lambda: e.call(
                    0x500990, eax=c.ph, edx=0, ebx=stage, ecx=stage + 1, stack=[e.f(h)]
                ),
            ),
            (
                f"wheel {stage}",
                lambda: e.call(
                    0x4FED90, eax=c.ph, edx=0, ebx=stage, ecx=stage + 1, stack=[e.f(h)]
                ),
            ),
            ("limits", limits),
            call("damping", 0x4FDBF0, eax=c.ph),
            call("grip", 0x511D30),
            call("ai_grip", 0x4DE8B0, eax=e.ru32(c.ph + 0xC)),
            call("flags", 0x50CEF0),
            call("camber", 0x50E940, stack=[e.ru32(c.m + 0x44), c.m + 0x44]),
            call("antiroll", 0x50F100),
            call("angle", 0x50F320, stack=[e.ru32(c.m + 0x44), c.m + 0xCC]),
            call("ackermann", 0x50F870, stack=[0, c.m + 0xCC]),
            call("offsets", 0x5101D0),
            call("skid", 0x510B50),
            call("aero", 0x511290, eax=0, edx=c.m, ebx=0x8F2580, ecx=1),
            ("force", force),
        ]
        base = e.dirty
        for name, f in F:
            e.dirty = {}
            s.args = [0.0] * 4
            if name == "flags":  # its second part burns the boost
                e.wf32(c.m + 0x74, 0.0)
            f()
            if name != "limits":
                s.state(f"{n} {name}")
            for p, d in e.dirty.items():
                e.u.mem_write(p, d)
        e.dirty = base
        e.restore()


def calls(out, rounds=12, seed=7, ranges=None, wild=""):
    s = Calls(int(seed), ranges or None, wild == "wild")
    for n in range(int(rounds)):
        s.round(n)
    s.d.save(out)


# (name, first address, address after the call): the call sites in 0x50c910, 0x4ff090, 0x4fd5e0
SITES = [
    ("contact", 0x50296E, 0x5030E2),
    ("spring 0", 0x4FF0E8, 0x4FF0ED),
    ("wheel 0", 0x4FF173, 0x4FF178),
    ("wheel 2", 0x4FF235, 0x4FF23A),
    ("limits", 0x4FF479, 0x4FF658),
    ("damping", 0x4FD714, 0x4FD719),
    ("flags", 0x50CB2A, 0x50CB2F),
    ("grip", 0x50CB42, 0x50CB47),
    ("camber", 0x50CCA8, 0x50CCAD),
    ("antiroll", 0x50CCB5, 0x50CCBA),
    ("angle", 0x50CCC0, 0x50CCC5),
    ("ackermann", 0x50CCCB, 0x50CCD0),
    ("offsets", 0x50CD17, 0x50CD1C),
    ("skid", 0x50CD66, 0x50CD6B),
    ("aero", 0x50CD76, 0x50CD7B),
    ("force", 0x50C973, 0x50C981),
]


def race(out, snapshot, ticks, cars, script="", ranges=None):
    from trace import Sim, script as parse

    s = Sim(snapshot)
    e = s.e
    d = dump(e, snapshot, ranges)
    ticks, cars = ([int(x) for x in v.split(",")] for v in (ticks, cars))
    ctl = parse(script)
    result = [0.0] * 4

    def rd(a, n):
        return struct.pack("<4f", *result) if a == ARGS else e.r(a, n)

    now = dict(on=False, n=0, car=None)
    slot = {e.ru32(0x8ECF88 + 0x31C * i + 0x1F0): i for i in range(6)}
    model = {e.ru32(e.ru32(e.ru32(b + 0xC) + 4) + 0xC0): i for b, i in slot.items()}

    def enter(name, reg):
        if not now["on"]:
            return
        a = e.reg(reg)
        car = slot.get(a, model.get(a))
        now["car"] = None
        if (
            car not in cars or name == "contact" and e.r(a + 6, 1)[0]
        ):  # body points on the ground: forces in between
            return
        now["car"] = car
        now["n"] += 1
        h = M.X(e.rf32(0x5948C8))
        result[1] = S(h * 0.5) if name in ("spring 0", "wheel 0") else 0.0
        d.state(f"{now['n']} before {car}", rd)
        if name == "limits":
            d.state(f"{now['n']} limits_before", rd)

    def leave(name):
        if now["on"] and now["car"] is not None:
            d.state(f"{now['n']} {name}", rd)
        now["car"] = None

    R_ = {
        "contact": "ecx",
        "limits": "edi",
        "aero": "esi",
        "force": "esi",
        "damping": "eax",
    }
    for name, a, b in SITES:
        e.watch(a, lambda e, name=name: enter(name, R_.get(name, "eax")))
        e.watch(b, lambda e, name=name: leave(name))
    for i in range(max(ticks) + 1):
        now["on"] = i in ticks
        human = [c for c in s.cars() if s._u(c[2] + 0x11C) == 5]
        if human and script:
            s.controls(human[0], **ctl(i))
        s.tick()
    d.save(out)


# name, car, scenario of car-tyres-suspension_sim.py, surface, changes of its arguments
RUNS = [
    ("launch", 3, "launch", 18, {}),
    ("corner", 0, "corner", 18, {}),
    ("corner_ai", 1, "corner", 18, {}),
    ("slalom", 0, "slalom", 18, {}),
    ("brake", 5, "brake", 18, {}),
    ("handbrake", 0, "handbrake", 18, {}),
    ("grass", 0, "slalom", 17, {}),
    ("gravel", 4, "corner", 37, {}),
    ("half_steps", 2, "slalom", 24, dict(dt=0.0083)),
    ("prewarm", 1, "prewarm", 18, {}),
]
TABLE = 0x7FE00000
COLUMNS = 42
YAW = 0.7  # the emulator rounds sine and cosine of angles near 0 differently from the hardware


def run(d, ranges, ticks, name, ci, scenario, surface, more):
    """One run, added to the dump `d` (None: a new one). Returns the dump."""
    sim = importlib.import_module("car-tyres-suspension_sim")
    make = M.V.E
    steer, args = sim.SC[scenario]
    args = {**args, **more, "n": min(args["n"], ticks), "every": 1, "surf": surface}
    table = bytearray(4 * COLUMNS * ticks)
    e = make()
    force = b""

    def rd(a, n):
        return bytes(table[a - TABLE : a - TABLE + n]) if a >= TABLE else e.r(a, n)

    def start():
        """The car as the rig made it, but turned by YAW."""
        nonlocal d
        c = M.Car(e, 0)  # the only one that is left in the list
        k, q = S(M.math.cos(YAW)), S(M.math.sin(YAW))
        speed = e.rf32(c.b + 0x5D8)
        for j in range(5):
            e.wf32(c.b + 0x40 * j, k, 0, -q, 0, 0, 1, 0, 0, q, 0, k, 0)
            e.wf32(c.b + 0x5D0 + 16 * j, S(speed * q), 0, S(speed * k), 0)
        e.call(0x4FF910, eax=c.ph, edx=0, ebx=0, ecx=c.b)
        if d is None:
            d = dump(e, SNAP, ranges)
            d.ranges[-1] = (TABLE, len(table))

        def spun(u, a, n, _):
            nonlocal force
            force = e.r(c.b + 0x490, 12) + e.r(c.b + 0x440, 12)

        e.u.hook_add(UC_HOOK_CODE, spun, None, 0x50CD47, 0x50CD47)
        d.state(f"{name} start {ci} {args['n']}", rd)

    def controls(i, t):
        if i == 0:
            start()
        return steer(i, t)

    def words(*a):
        return b"".join(e.r(x, 4) for x in a)

    def after(c, i, t):
        row = words(c.m + 0x44, c.m + 0x30)
        for o in (0xC4, 0xC8, 0xCC):
            row += words(*(w + o for w in c.W))
        row += (
            force + e.r(c.b + 0x580, 12) + e.r(c.b + 0x5D0, 12) + e.r(c.b + 0x530, 12)
        )
        row += words(*(p + 4 for p in c.p[:4])) + words(*(w + 0xF0 for w in c.W))
        row += words(c.m + 0xCC, c.st + 0x234, c.W[2] + 0xB0, c.W[0] + 0xB0)
        row += struct.pack(
            "<I", sum(e.ru32(c.st + 0x210 + 4 * k) << 8 * k for k in range(4))
        )
        assert len(row) == 4 * COLUMNS
        table[4 * COLUMNS * i : 4 * COLUMNS * (i + 1)] = row

    M.V.E = lambda: e
    try:
        sim.sim(ci, controls, out=after, **args)
    finally:
        M.V.E = make
    d.state(f"{name} end", rd)
    return d


def runs(out, ranges=None, ticks=180):
    """Columns per tick. Taken from the drivetrain: 0 steering input, 1 throttle, 2..5 rpm, 6..9 angle step, 10..13 angle of the wheels, 14..19 force and torque
    accumulators after the wheel spin (0x50cd47). Results: 20..28 position, velocity, angular velocity, 29..32 wheel height, 33..36 spring, 37 steering angle, 38 speed,
    39 rear grip, 40 front grip, 41 skid states as one number."""
    d = None
    for spec in RUNS:
        d = run(d, ranges, int(ticks), *spec)
    d.save(out)


def rumble(out, steps=400):
    e = M.V.E()
    rnd = random.Random(3)
    c = M.Car(e, 0)
    e.wu32(e.ru32(0x5917B4) + 0xC10, 3)
    log = []
    now = [0, 0]
    e.hook(
        0x466ED0, lambda e: 0xFFFFFFFF if now[(i := s_wheel(e))] is None else i << 16
    )
    seen = [0]

    def s_wheel(e):
        i = seen[0] % 2
        seen[0] += 1
        return i

    def watch(a, fn):
        e.u.hook_add(UC_HOOK_CODE, lambda u, x, n, _: fn(), None, a, a)

    def effect(rec):
        return e.ru32(e.ru32(rec + 0x14))

    started = []
    watch(0x497E50, lambda: e.reg("eax") and log.append(["stop", effect(e.reg("eax"))]))
    watch(0x497DB0, lambda: started.append(e.reg("edx")))
    watch(0x498195, lambda: e.reg("eax") and log.append(["start", started[-1]]))
    watch(
        0x497EB0,
        lambda: log.append(["scale", effect(e.reg("eax")), e.ru32(e.reg("esp") + 4)]),
    )
    profile = PROFILE + 0x1DC * max(e.ru32(0x8D9830), 0)
    track = e.ru32(0x8F9E30)
    node = struct.unpack("<h", e.r(c.ent + 0x12, 2))[0]
    width = e.rf32(e.ru32(track + 0x28) + 4 * node)
    for i in range(2):  # ends what runs in the snapshot
        e.w(c.p[i] + 0xFC, b"\0")
    e.call(0x498010, eax=1)
    rows = []
    ids = [1, 1, 2, 3, 5, 5, 7, 9, 9, 12, 16, 17, 18, 20, 21, 21, 22, 23]
    vib = 1
    for _ in range(steps):
        for i in range(2):
            if rnd.random() < 0.3:
                now[i] = rnd.choice(ids + [None])
        if rnd.random() < 0.05:
            vib ^= 1
        ground = [int(rnd.random() < 0.85) for _ in range(2)]
        ve4, lat, off = (
            S(rnd.uniform(-5, 40)),
            S(rnd.uniform(-8, 8)),
            S(rnd.uniform(-1, 1)),
        )
        e.wu32(profile + 0x168, vib)
        for i in range(2):
            e.wu32(0x8F2070 + 4 * i, now[i] or 0)
            e.w(c.p[i] + 0xFC, bytes([ground[i]]))
        e.wf32(c.m + 0xE4, ve4)
        e.wf32(c.ent + 0x100, lat)
        e.wf32(c.ent + 0x104, off)
        log.clear()
        seen[0] = 0
        e.call(0x498010, eax=1)
        rows.append(
            dict(
                vibration=vib,
                surface=list(now),
                ground=ground,
                numbers=[e.f(ve4), e.f(lat), e.f(off)],
                events=[list(x) for x in log],
            )
        )
    json.dump(dict(width=e.f(width), steps=rows), open(out, "w"), separators=(",", ":"))
    print(
        out,
        len(rows),
        "steps",
        sum(len(r["events"]) for r in rows),
        "events",
        os.path.getsize(out),
        "bytes",
    )


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) < 2:
        sys.exit(__doc__)
    dict(calls=calls, race=race, runs=runs, rumble=rumble)[a[0]](*a[1:])
