#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-drivetrain.rs: the car model 0x50c910 of the original, function by function.
  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY scripts/reference/probes/sim-drivetrain_vectors.py calls OUT.bin [ROUNDS] [SEED] [RANGES]       random states of 6 cars with the records of all cars; 200 MB of memory per round
  $PY scripts/reference/probes/sim-drivetrain_vectors.py race OUT.bin SNAPSHOT TICK,TICK.. "SCRIPT" [grid] [rev=RPM] [manual] [index=N]   whole ticks of a race (script of trace.py)
     grid: the snapshot is from before the countdown: the intro is skipped, ticks and script count from GO (negative ticks before it); rev: until then the key is held below RPM
States: "N CAR before", then "N CAR FUNCTION" after each function; "N K start" and "N K end" around a whole 0x50c910(K). Memory at ARGS holds what the functions said to the
outside since the last state: u32 count, then (kind, a, b, value): 1 start message, 2 sound, 3 vibration on, 4 off, 5 scale."""

import importlib
import math
import os
import random
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path[:0] = [R + "/scripts/reference", R + "/scripts/reference/probes"]
M = importlib.import_module("car-tyres-suspension_model")
T = importlib.import_module("sim-tyres_vectors")
from trace import Sim, script as parse  # noqa: E402

SNAP = R + "/artifacts/reference/snap_race0"
ARGS = T.ARGS
ARGS_SIZE = 4 + 16 * 40
PROFILE = 0x8D9960
S = T.S

# name, first address, address after it; the register with the model is ESI
# values at which the code branches, by field of the model
EDGES = {
    0x1C: (-1.0, 1.0, -0.0),
    0x20: (0.0, 1.0),
    0x24: (0.0, 1.0),
    0x30: (0.0, 0.2, 0.25, 0.2500001, 1.0),
    0x34: (0.0, 0.1, 0.1000001, 0.25, 1.0),
    0x38: (0.0, 1e-30, 1.0),
    0x3C: (0.0, 0.25, 0.5, 0.99, 0.9900001, 0.9999999, 1.0),
    0x44: (-1.0, 1.0, 0.0, -0.0, 0.003937, -0.003937),
    0x60: (0.0, 1e-30),
    0x68: (0.0, 1e-30),
    0x70: (0.0, 1.0, 1e-20),
    0x78: (-0.15, 0.25),
    0x80: (0.0, 0.0166, 0.0083, 4.0, 5.0),
    0x8C: (0.0, 100.0, 100.00001, 0.001, 20000.0, 25000.0, 9999.0),
    0x94: (-1.0, 1.0, 0.25, 0.2499999),
    0x98: (0.0, 5000.0),
    0xA0: (0.0, 60000.0),
    0xA4: (0.0, 5000.0),
    0xAC: (0.0, -0.0, 1e-20, -1e-20, 3000.0, -3000.0),
    0xB0: (0.0, 1.0),
    0xE4: (2.5, -2.5, 2.4999998, 0.0, 100.0, 99.0),
    0x154: (0.0, 2.0),
}

SITES = [
    ("pedals", 0x50CB1C, 0x50CB21),
    ("launch", 0x50CB2A, 0x50CB2F),
    ("mean", 0x50CB47, 0x50CB8E),
    ("stall", 0x50CBAB, 0x50CBB0),
    ("air", 0x50CBCA, 0x50CBCF),
    ("fuel", 0x50CC01, 0x50CC06),
    ("torque", 0x50CC1F, 0x50CC24),
    ("clutch", 0x50CC46, 0x50CC4B),
    ("gearbox", 0x50CC9A, 0x50CC9F),
    ("differential", 0x50CCDB, 0x50CCE0),
    ("brakes", 0x50CD01, 0x50CD06),
    ("spin", 0x50CD42, 0x50CD47),
    ("traction", 0x50CD6F, 0x50CD74),
    ("publish", 0x50C94C, 0x50C951),
    ("rumble", 0x50C96E, 0x50C973),
]


class Log:
    """A Dump with the outputs of the functions."""

    def __init__(s, e, snapshot, extra=(), ranges=None):
        s.e = e
        s.d = T.dump(e, snapshot, ranges)
        s.d.ranges[-1:] = []
        more = [(0x8D8C00, 0xC0), *extra]
        merged = []
        for a, n in sorted(s.d.ranges + more):
            if merged and a <= merged[-1][0] + merged[-1][1]:
                b, m = merged[-1]
                merged[-1] = (b, max(m, a + n - b))
            else:
                merged.append((a, n))
        s.d.ranges = merged + [(ARGS, ARGS_SIZE)]
        s.events = []
        s.step = []  # of the whole model step
        s.asked = None
        s.on = False
        w = e.watch
        w(0x52D970, lambda e: s.say(1, e.reg("eax"), e.reg("edx")))
        w(0x493F80, lambda e: s.say(2, 0, e.reg("eax"), e.ru32(e.reg("esp") + 4)))
        w(0x497DB0, lambda e: setattr(s, "asked", (e.reg("eax"), e.reg("edx"))))
        w(0x497E45, s.started)
        w(0x497E50, s.stopped)
        w(0x497EB0, s.scaled)

    def say(s, *a):
        if s.on:
            s.events.append(tuple(x & 0xFFFFFFFF for x in (*a, 0, 0)[:4]))
            s.step.append(s.events[-1])

    def started(s, e):
        s.say(3, *s.asked)

    def effect(s, rec):
        return s.e.ru32(rec + 4), s.e.ru32(s.e.ru32(rec + 0x14))

    def stopped(s, e):
        if e.reg("eax"):
            s.say(4, *s.effect(e.reg("eax")))

    def scaled(s, e):
        s.say(5, *s.effect(e.reg("eax")), e.ru32(e.reg("esp") + 4))

    def state(s, name):
        b = struct.pack("<I", len(s.events)) + b"".join(
            struct.pack("<4I", *x) for x in s.events
        )
        b = b.ljust(ARGS_SIZE, b"\0")
        assert len(b) == ARGS_SIZE
        s.d.state(name, lambda a, n: b if a == ARGS else s.e.r(a, n))
        s.events = []

    def sites(s, prefix):
        """prefix() -> "N" or None when nothing is recorded"""

        def car():
            e = s.e
            return e.r(e.ru32(e.reg("esi")), 1)[0]

        def enter(e):
            n = prefix()
            if n is not None:
                s.events = []
                s.state(f"{n} {car()} before")
                last = s.d.states[-2][1] if len(s.d.states) > 1 else None
                if last and last[:-1] == s.d.states[-1][1][:-1]:
                    s.d.states.pop()  # nothing happened since the last function

        def leave(name):
            n = prefix()
            if n is not None:
                s.state(f"{n} {car()} {name}")

        for name, a, b in SITES:
            s.e.watch(a, enter)
            s.e.watch(b, lambda e, name=name: leave(name))


def quiet(e):
    for a in (0x40A580, 0x4984C0, 0x498510):  # Sim hooks the logs
        e.hook(a, lambda e: None)


class Lenient(Sim):
    """goes on after an assertion of the exe, as the game does: a rear axle with a QUAIFE differential"""

    def _assertion(s, e):
        return None


class Calls:
    def __init__(s, seed, ranges=None):
        sim = Lenient(SNAP)
        s.e = e = sim.e
        quiet(e)
        s.rnd = random.Random(seed)
        s.n = None
        s.pools()
        extra = [
            (a, n)
            for k, n in (("e", 0xB0), ("g", 0x34), ("s", 0x130), ("b", 0x34))
            for a in s.pool[k]
        ]
        s.log = Log(e, SNAP, extra, ranges)
        s.log.sites(lambda: s.n)
        s.directors = []
        e.watch(0x4EBBD9, lambda e: s.directors.append(e.ru32(e.reg("eax") + 4)))
        e.call(0x4EBBB0, eax=e.ru32(0x592278), edx=0)
        s.profile = PROFILE + 0x1DC * max(e.ru32(0x8D9830), 0)

    def pools(s):
        """the records of all cars of CARDATA"""
        e = s.e
        s.pool = dict(e=[], g=[], s=[], b=[])
        node = e.ru32(e.ru32(0x594C90) + 0x10)
        i = 0
        while node:
            for k, o in (("e", 0x1A8), ("g", 0x1AC), ("s", 0x19C), ("b", 0x198)):
                a = e.ru32(node + 0x20 + o)
                if a and a not in s.pool[k]:
                    s.pool[k].append(a)
            node = e.ru32(node + 0x10)
            i += 1
        print(i, "cars", {k: len(v) for k, v in s.pool.items()})

    def scramble(s, i, race):
        e, U, pick, rnd = s.e, s.rnd.uniform, s.rnd.choice, s.rnd
        c = M.Car(e, i)
        M.scramble(c, U, pick)
        M.zero_acc(c)
        m, st, ent = c.m, c.st, c.ent
        rec = e.ru32(ent + 0x208)
        if rnd.random() < 0.8:
            for k, o, so in (
                ("e", 0x1A8, 0x2A4),
                ("g", 0x1AC, 0x2A8),
                ("s", 0x19C, 0x294),
                ("b", 0x198, 0x29C),
            ):
                a = pick(s.pool[k])
                e.wu32(rec + o, a)
                e.wu32(st + so, a)
        en, gb, su = (e.ru32(st + o) for o in (0x2A4, 0x2A8, 0x294))
        e.w(gb + 0x30, bytes([pick([0, 1]), pick([0, 1])]))
        if rnd.random() < 0.4:
            e.wu32(gb + 0x28, pick([1, 2, 3, 2, 1, 0]))
            e.wu32(gb + 0x2C, pick([1, 2, 3]))
        if rnd.random() < 0.2:  # any slope, fast enough not to count as overturned
            a, b = U(-1.5, 1.5), U(-3, 3)
            sa, ca, sb, cb = math.sin(a), math.cos(a), math.sin(b), math.cos(b)
            for k, row in enumerate(
                ((cb, 0, -sb), (sa * sb, ca, sa * cb), (ca * sb, -sa, ca * cb))
            ):
                e.wf32(c.b + 16 * k, *(S(x) for x in row))
            v = [S(U(-40, 40)) for _ in range(3)]
            v[0] = S(U(10, 60))
            e.wf32(c.b + 0x5D0, *v)
            for a in (0x8F256C, st + 0x234, ent + 0xD4):
                e.wf32(a, S(math.hypot(*v)))
        drive = e.ru32(gb + 0x2C)
        for w in range(4):
            e.w(c.W[w] + 0x154, bytes([drive == 3 or (drive == 1) == (w < 2)]))
            e.wf32(c.W[w] + 0x98, U(-9000, 9000))
            e.w(c.p[w] + 0x108, bytes([pick([0, 0, 0, 1, 2, 3])]))
            if rnd.random() < 0.3:
                e.wf32(c.W[w] + 0xD8, U(0, 6))
            if rnd.random() < 0.3:  # backwards, standing
                e.wf32(c.W[w] + 0xC4, U(-900, 900) * pick([1, 0.01]))
        maximum, peak = e.rf32(en + 0x30), e.rf32(en + 0x2C)
        top = e.r(su + 0x14, 1)[0] - 2
        human = rnd.random() < 0.4 if i else True
        kind = pick([5, 5, 5, 3, 6]) if human else pick([1, 1, 1, 2])
        if i == 0:
            kind = 5
        e.wu32(ent + 0x11C, kind)
        entity = e.ru32(c.ph + 0xC)  # every car of a human is player 1's
        driver = e.call(e.ru32(0x8DE8D0 + e.ru32(entity) * 0x68), eax=entity, edx=4).eax
        e.wu32(e.ru32(driver + 4) + 0x28, s.player if kind == 5 else 0xFFFFFFFF)
        if kind == 5:
            e.wu32(st + 0x200, s.player)
        word = 1
        for bit, p in (
            (8, 0.6),
            (0x10, 0.4),
            (0x20, 0.15),
            (0x40, 0.15),
            (0x80, 0.1),
            (0x100, 0.1),
            (0x400, 0.1),
            (0x800, 0.1),
        ):
            word |= bit * (rnd.random() < p)
        e.wu32(m + 4, word)
        gear = pick([-1, 0, 1, 1, *range(1, top + 1)])
        e.w(m + 0x11, bytes([gear & 255, race != 3 and pick([0, 1])]))
        clutch = pick([0.0, 1.0, 1.0, U(0, 1)])
        ratio = pick([1, U(-14, 14), e.rf32(su + 0x20) * U(0.5, 4)])
        rpm = pick([U(0, 9000), U(0, 200), peak * U(0.8, 1.2), maximum * U(0.95, 1.1)])
        for o, v in (
            (0x14, pick([1.0, U(0, 1)])),
            (0x18, pick([1.0, U(0, 1)])),
            (0x1C, pick([0.0, 0.0, U(-1, 1)])),
            (0x20, U(0, 1)),
            (0x24, U(0, 1)),
            (0x28, pick([0.0, 0.0, U(0, 1.2)])),
            (0x2C, pick([0.0, 0.0, U(0, 1.2)])),
            (0x30, pick([0.0, 1.0, U(0, 1)])),
            (0x34, pick([0.0, 0.0, 1.0, U(0, 1)])),
            (0x38, pick([0.0, 0.0, U(0, 1)])),
            (0x3C, clutch),
            (0x54, 5.0),
            (0x58, U(0, 1e5)),
            (0x5C, U(-10, 1)),
            (0x60, U(0, 6)),
            (0x68, U(0, 4e-5)),
            (0x6C, U(0, 0.7)),
            (0x70, pick([0.0, 1.0, U(0, 1)])),
            (0x74, pick([0.0, 0.0, 0.0, 2.0, -0.5])),
            (0x78, pick([0.0, 0.0, U(-0.15, 0.25)])),
            (0x7C, pick([8.0, 4.0])),
            (0x80, pick([U(0, 5), 0.001])),
            (0x84, rpm + U(-90, 90)),
            (0x88, U(-900, 1800)),
            (0x8C, rpm),
            (0x90, pick([0, U(0, 7), U(0, 4e6)])),
            (0x94, U(-1, 1)),
            (0x98, U(0, 900)),
            (0x9C, U(-300, 1800)),
            (0xA0, pick([rpm, U(0, 9000)])),
            (0xA4, U(0, 900)),
            (0xAC, pick([rpm / ratio, U(-1000, 1500)])),
            (0xB0, ratio),
            (0xB4, pick([U(0, 0.4), U(0, 5)])),
            (0xD0, U(0, 900)),
            (0xE4, pick([U(-3, 3), U(-10, 70)])),
            (0x154, pick([1.0, U(0.7, 1.3)])),
            (0x158, U(0, 50)),
        ):
            e.wf32(m + o, S(v))
        for o, values in EDGES.items():
            if rnd.random() < 0.12:
                e.wf32(m + o, S(pick(values)))
        for w in range(4):
            if rnd.random() < 0.08:
                e.wf32(
                    c.W[w] + 0xC4,
                    S(pick([0.0, -0.0, 1e-20, -1e-20, 5000.0, -5000.0, 6000.0])),
                )
            if rnd.random() < 0.08:
                e.wf32(c.W[w] + 0xD8, S(pick([4.0, 45.0, 45.00001, 1000.0])))
        e.wu32(m + 0x50, pick([0, 1, 4, 5, 5, 2, 3]))
        e.wu32(m + 0x15C, rnd.randrange(5000))
        e.w(m + 0xFC, bytes([pick([1, 1, 1, 0])]))
        for o in (0x2F0, 0x2F4, 0x2F8):
            e.wf32(st + o, S(pick([0.0, 0.0, 0.005, U(0, 1)])))
        for o in (0x2E0, 0x2E4):
            e.wu32(st + o, pick([0, 1]))
        e.w(ent + 0x213, bytes([pick([0, 2])]))
        e.wf32(ent + 0x220, U(0, 1))
        if rnd.random() < 0.3:  # slow, for reverse
            slow = S(U(-2.5, 2.5))
            e.wf32(c.b + 0x5D0, *(S(x * slow) for x in c.v(c.b + 0x20)))
            for a in (0x8F256C, st + 0x234, ent + 0xD4):
                e.wf32(a, abs(slow))
        if e.rf32(st + 0x234) < 5:  # or 0x50cd90 takes it for overturned
            for w in range(3):
                e.w(c.p[w] + 0xFC, b"\1")

    def setup(s, race):
        """clock, profile, race state"""
        e, pick = s.e, s.rnd.choice
        # a row of the frame table: 13 at 60 Hz, 1 at 120 Hz
        row = 0x592C18 + 16 * pick([13, 13, 1, s.rnd.randrange(1, 35)])
        tick, sub = e.rf32(row + 8), e.rf32(row + 12)
        # one human player in a round, the first or the second one
        s.player = pick([0, 0, 1])
        for d in s.directors:
            e.wu32(d + 0x104, s.player)
        for a, x in (
            (0x594A7C, tick),
            (0x8E3550, tick),
            (0x5948C8, sub),
            (0x5948D0, S(1 / M.X(sub))),
        ):
            e.wf32(a, x)
        e.wu32(s.profile + 0xE0, pick([0, 1, 1]))
        e.w(s.profile + 5, bytes([pick([0, 1])]))
        for p in range(2):
            e.wu32(s.profile + 0x168 + 4 * p, pick([0, 1, 1, 1]))
            e.wu32(s.profile + 0x1AC + 4 * p, pick([1, 2, 3]))
        e.wu32(e.ru32(0x5917B4) + 0xC10, race)
        e.wu32(e.ru32(e.ru32(0x5924DC) + 4) + 0x18, 0)  # no events
        e.wu32(
            e.ru32(0x595260) + 0xC, 1
        )  # neither recording nor playing: the bits are the replay's test

    def round(s, n):
        e, rnd, log = s.e, s.rnd, s.log
        race = rnd.choice([3, 3, 3, 6, 1])
        s.setup(race)
        for i in range(6):
            s.scramble(i, race)
        log.on = True
        for k in (0, 1):
            log.events = []
            log.state(f"{n} {k} start")
            s.n = f"{n}" if k == 0 else None
            log.step = []
            e.call(0x50C910, eax=k)
            s.n = None
            log.events = log.step
            log.state(f"{n} {k} end")
        # a playing replay
        e.wu32(e.ru32(0x595260) + 0xC, 3)
        for i in range(6):
            M.Car(e, i)
            c = M.Car(e, i)
            e.w(c.m + 0xD, bytes(rnd.randrange(256) for _ in range(2)))
            e.w(c.m + 0x13, bytes([rnd.randrange(1, 256)]))
        for i in range(6):
            c = M.Car(e, i)
            rec = e.ru32(0x595260) + 0x10 + 0xB8 * i
            e.w(0x8F2590, e.r(c.b, 64))
            log.state(f"{n} {i} before")
            e.call(
                0x50D530,
                eax=c.m,
                edx=rec,
                ebx=c.m + 0x30,
                ecx=c.m + 0x3C,
                stack=[c.m + 0x11, c.m + 0x34, c.m + 0x38, c.m + 0x44],
            )
            log.state(f"{n} {i} pedals")
            g = struct.unpack("<b", e.r(c.m + 0x11, 1))[0]
            v = e.ru32
            e.call(
                0x50E510,
                eax=c.m,
                edx=c.m + 0x9C,
                ebx=c.m + 0xA0,
                ecx=g,
                stack=[
                    v(c.m + 0xB8),
                    v(c.m + 0xD0),
                    c.m + 0xA8,
                    c.m + 0xAC,
                    c.m + 0xA4,
                ],
            )
            log.state(f"{n} {i} gearbox")
        e.wu32(e.ru32(0x595260) + 0xC, 1)
        # what others call
        for i in range(6):
            c = M.Car(e, i)
            log.state(f"{n} {i} before")
            e.call(0x4DD3E0, eax=e.ru32(c.ph + 0xC))
            log.state(f"{n} {i} sounds")
            kind = rnd.choice([1, 2, 3, 4])
            e.call(0x512CE0, eax=c.m, edx=kind)
            log.state(f"{n} {i} super_start {kind}")
            e.call(0x50B8D0, eax=c.m)
            log.state(f"{n} {i} reset")
            v = e.alloc(16)
            f = c.v(c.b + 0x20)
            sp = rnd.choice([0.0, rnd.uniform(-10, 10), rnd.uniform(5, 90)])
            e.wf32(v, *(S(x * sp + rnd.uniform(-1, 1)) for x in f), 0.0)
            log.events = [(9, *e.ru32(v, 3))]
            log.state(f"{n} {i} before")
            log.events = [(9, *e.ru32(v, 3))]
            e.call(0x50C270, eax=c.m, edx=v)
            log.state(f"{n} {i} match_speed")
        session = e.ru32(0x592278)
        for i in range(6):
            c = M.Car(e, i)
            e.wu32(c.m + 4, rnd.choice([1, 0x61, 0x21, 0x41]))
            e.w(c.m + 0x11, bytes([rnd.choice([0, 0, 1])]))
        log.state(f"{n} 0 before")
        for name, fn in (("hold", 0x4ECAB0), ("release", 0x4ECB60)):
            e.call(fn, eax=session)
            log.state(f"{n} 0 {name}")
        flow = e.ru32(0x5917B4)
        mode, level = e.ru32(flow + 0x30), e.ru32(e.ru32(session + 4) + 0x7C)
        e.wu32(flow + 0x30, rnd.choice([1, 2, 3, 5, 6, 7, 8]))
        e.wu32(e.ru32(session + 4) + 0x7C, rnd.choice([1, 2, 3]))
        log.state(f"{n} 0 before")
        e.call(0x527010)
        log.state(f"{n} 0 assign")
        e.wu32(flow + 0x30, mode)
        e.wu32(e.ru32(session + 4) + 0x7C, level)
        log.on = False


def calls(out, rounds=4, seed=5, ranges=None):
    s = Calls(int(seed), ranges)
    for n in range(int(rounds)):
        s.round(n)
    s.log.d.save(out)


def race(out, snapshot, ticks, ctl="", *options):
    options = dict((o + "=").split("=")[:2] for o in options)
    s = Sim(snapshot, int(options.get("index", 0)))
    e = s.e
    quiet(e)
    if "manual" in options:
        e.wu32(PROFILE + 0x1DC * max(e.ru32(0x8D9830), 0) + 0xE0, 0)
    log = Log(e, snapshot)
    log.on = True
    ticks = {int(x) for x in ticks.split(",")}
    ctl = parse(ctl)
    now = dict(on=None, k=0)

    def enter(e):
        if now["on"] is not None:
            log.events = []
            log.state(f"{now['on']} {e.reg('eax')} start")
            now["k"] = e.reg("eax")

    def leave(e):
        if now["on"] is not None:
            log.state(f"{now['on']} {now['k']} end")

    e.watch(0x50C910, enter)
    e.watch(0x50C98E, leave)
    kept = {}
    i = 0
    if "grid" in options:  # a first run finds GO
        t = Sim(snapshot, int(options.get("index", 0)))
        for x in (t, s):
            x.call(0x49EE70, eax=x.e.ru32(0x592278))
        while t.world()["race_state"] == 6:
            t.tick()
            i -= 1
        print("GO after", -i, "ticks")
    while i <= max(ticks):
        now["on"] = i if i in ticks else None
        human = [c for c in s.cars() if s._u(c[2] + 0x11C) == 5]
        if human:
            c = human[0]
            if i >= 0:
                s.controls(c, **ctl(i))
            elif "rev" in options:
                s.controls(c, throttle=float(s.state(c)["rpm"] < float(options["rev"])))
        s.tick()
        if i in ticks:
            kept[i] = s.state(human[0]) if human else {}
        i += 1
    log.d.save(out)
    for i, x in sorted(kept.items()):
        keys = ("gear", "rpm", "speed", "thr", "brk", "hb", "clutch", "ss", "boost")
        print(
            i,
            {
                k: round(v, 3) if isinstance(v, float) else v
                for k, v in x.items()
                if k in keys
            },
        )


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) < 2:
        sys.exit(__doc__)
    dict(calls=calls, race=race)[a[0]](*a[1:])
