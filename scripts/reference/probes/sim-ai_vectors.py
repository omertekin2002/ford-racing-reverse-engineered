#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-ai.rs: the original's AI functions on random situations and inside whole races.
  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY scripts/reference/probes/sim-ai_vectors.py calls OUT.bin SNAPSHOT [ROUNDS] [SEED] [wide]    states "N before", "N FUNCTION [CAR]" of round N: all cars scrambled, in a
                                                                                           random mode (1..8), level, tuning value and race state; every function starts from "before";
                                                                                           wide: also what the game's files never have (other widths, radii, difficulty
                                                                                           rows, grips), two humans or none, all modes, the end of the race, speeds to 130 m/s
  $PY scripts/reference/probes/sim-ai_vectors.py race OUT.bin SNAPSHOT FIRST,LAST,STEP [SCRIPT] [FLAGS]   the same functions as they are called in every STEP-th tick of a race (script of
                                                                                           trace.py); FLAGS: h = the player's car is handed to the AI first
  $PY scripts/reference/probes/sim-ai_vectors.py recover OUT.bin SNAPSHOT YAW LATERAL SPEED SECONDS EVERY [LAPS]   the first rival is put on the track turned by YAW degrees, LATERAL m from the
                                                                                           centre, and driven by the whole tick; prints every change of behaviour and keeps every EVERY-th call
  $PY scripts/reference/probes/sim-ai_vectors.py loop OUT.bin SNAPSHOT TICK,TICK,.. [SCRIPT] [INDEX]   states "0", "TICK".. of a race that the original's tick runs alone, for
                                                                                           a race that the port runs alone. Without a script the player's car is handed to the AI;
                                                                                           "YAW,LATERAL,SPEED,LAPS/..;;[SCRIPT]" first puts the first cars there; with a script
                                                                                           behind it the race has one lap only.
                                                                                           INDEX: row of the frame table (13), another tick length and number of substeps
FUNCTION: skill 0x4df860, limits 0x4e0cd0, catchup 0x4e10e0, drivers 0x4e66f0 of all drivers, handover 0x4e6210, corner 0x4e8660 (arguments and result in extra memory)."""

import importlib
import math
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from world_dump import Dump

P = importlib.import_module("ai-driver_port")
S = P.S
ARGS = (
    0x7FF10000  # memory that the game does not have: arguments and result of 0x4e8660
)


class Rig:
    def __init__(s, e):
        s.e = e
        s.args = [0.0] * 4
        s.session = e.ru32(e.ru32(0x592278) + 4)
        s.flow = e.ru32(0x5917B4)
        s.cars = P.cars_in_order(e)
        s.T = P.Track(e)
        s.track = s.T.w, s.T.rad
        s.rows = e.rf32(s.session + 0xC8, 54)
        s.drivers = []
        a = e.ru32(e.ru32(e.ru32(0x8DB740 + 4 * 5) + 4))
        while a:
            s.drivers.append(a)
            a = e.ru32(e.ru32(a + 4) + 0x18)

    def rd(s, a, n):
        return struct.pack("<4f", *s.args) if a == ARGS else s.e.r(a, n)


def scramble_race(s, rnd):
    """wide: the track, the tables and the humans. Returns the mode, the laps and whether the race is at its end."""
    e, T, U, pick = s.e, s.T, rnd.uniform, rnd.choice
    t = e.ru32(0x8F9E30)
    few = pick([1, 1, 1, 0.35, 0.15, 2.5])
    T.w = [S(w * few * U(0.9, 1.1)) for w in s.track[0]]
    tight = pick([1, 1, 0.3, 4])
    T.rad = [S(x * tight) for x in s.track[1]]
    camber = [S(U(-0.3, 0.3)) for _ in range(T.n)]
    for o, x in ((0x28, T.w), (0x30, T.rad), (0x34, camber)):
        for k in range(0, T.n, 500):
            e.wf32(e.ru32(t + o) + 4 * k, *x[k : k + 500])
    rows = s.session + 0xC8
    for k in range(3):
        row = [x * U(0.3, 3) + U(-0.05, 0.05) for x in s.rows[18 * k : 18 * k + 18]]
        row[4:8] = [U(5, 300), U(5, 300), U(100, 3000), U(3000, 6000)]
        row[11:13] = [U(0, 5), pick([0, U(0, 3)])]
        e.wf32(rows + 0x48 * k, *(S(x) for x in row))
    for k in range(45):
        e.wf32(0x8F9574 + 0x24 * k + 0x1C, S(U(0, 1)))
    e.wf32(s.session + 0x64, pick([200, 200, 40, 0]))
    humans = pick([0, 1, 1, 2]) if len(s.cars) > 1 else 1
    others = rnd.sample(s.cars, min(2, len(s.cars)))
    e.wu32(s.session + 0x4C, humans)
    e.wu32(s.session + 0x1B4, *(others + [0])[:2])
    e.wf32(0x8E3544, pick([1] * 15 + [0]))
    e.w(0x8E1080, bytes(0x700))  # the memory of the modes belongs to another one
    return humans, others


def scramble_car(s, rnd, a, humans, players):
    e, U, pick = s.e, rnd.uniform, rnd.choice
    d = e.ru32(a + 4)
    human = a in players[:humans]
    e.wu32(d + 0x11C, pick([5, 5, 5, 1, 6]) if human else pick([1] * 12 + [2, 3, 6]))
    e.wf32(d + 0x108, pick([U(0.1, 2), U(5, 40), U(5, 40)]))
    e.wf32(d + 0x200, U(-1.5, 1.2))
    e.w(d + 0x1D9, bytes([pick([0, 1, 1, 2, 5])]))
    e.wf32(e.ru32(d + 0x208) + 0x168, U(0.5, 2.5))
    points = e.ru32(e.ru32(e.ru32(d + 0xC0)) + 0x9C)
    for k in range(4):
        x = [rnd.gauss(0, 1) for _ in range(3)]
        n = math.hypot(*x)
        e.wf32(e.ru32(points + 0x100 + k * 0x10C) + 0x20, *(S(c / n) for c in x))


def scramble(s, rnd, wide=False):
    e, T, U, pick = s.e, s.T, rnd.uniform, rnd.choice
    humans, players = scramble_race(s, rnd) if wide else (1, [])
    mode = pick([1, 1, 2, 2, 2, 3, 4, 4, 5, 6, 7] + [8, 8, 8] * (len(s.cars) >= 4))
    if wide:
        mode = pick([mode, mode, mode, 2, 4, rnd.randint(9, 11)])
    e.wu32(s.flow + 0x30, mode)
    e.wu32(s.flow + 0x10, rnd.randint(1, 3))
    e.wu32(s.session + 0x7C, rnd.randint(1, 3))
    e.wf32(s.session + 0x6C, S(pick([0, 0.1, 0.55, 0.92, -0.16, 0.5, 1.2])))
    e.wu32(s.flow + 0xC10, pick([3] * 30 + [6, 1, 2]))
    e.wf32(0x8E3550, S(pick([0.0166, 0.0333])))
    human = rnd.random() < 0.8
    base = rnd.random()
    spread = pick([6, 15, 60, 200, 1500])
    lanes = [U(-3, 3) for _ in range(3)]
    length = T.len
    if wide and rnd.random() < 0.3:
        base = e.ru32(s.flow + 0x10) - U(-20, 400) / length
    convoy = wide and rnd.random() < 0.25
    for a in s.cars:
        d = e.ru32(a + 4)
        b, m = e.ru32(d + 0x78), e.ru32(d + 0xC0)
        player = e.ru32(s.session + 0x1B4) == a
        e.wu32(
            d + 0x11C, 5 if player and human else 1 if player else pick([1] * 9 + [2])
        )
        lost = rnd.random() < 0.12
        progress = S(pick([0, 0, 0, 1]) + base + U(-spread, spread) / length)
        if wide and rnd.random() < 0.2:
            progress = S(base + pick([-150, -75, -50, 0, 50, 80, 100, 200]) / length)
        if convoy:
            progress = S(base + (s.cars.index(a) * U(8, 14)) / length)
        u = S(T.wrap(progress))
        i = T.node(u)
        half = T.w[i] * 0.5
        lateral = U(-half, half) * (1.7 if lost else pick([1, 1, 1, 1.4]))
        if rnd.random() < 0.3:  # nearly the same place: ties in the sorted list
            lateral = pick(lanes) + U(-0.006, 0.006)
        rl = S(T.raceline(u, i))
        v = pick([0, 3, 12, 25, 40, 60]) + rnd.random() * 5
        if wide:
            v = pick([v, v, v, v, 0.0, U(80, 130), 5.0, 25.0, 7.0])
        t, side = T.tan[i], T.lat[i]
        an = (
            U(-3.1, 3.1)
            if lost or rnd.random() < 0.12
            else rnd.gauss(0, pick([0.03, 0.15]))
        )
        fw = [t[k] * math.cos(an) + side[k] * math.sin(an) for k in range(3)]
        rt = [side[k] * math.cos(an) - t[k] * math.sin(an) for k in range(3)]
        sl = rnd.gauss(0, pick([0.03, 0.3]))
        way = pick([1] * 6 + [-1])
        vel = [
            (fw[k] * math.cos(sl) + rt[k] * math.sin(sl)) * v * way for k in range(3)
        ]
        pos = [
            T.pos[i][k] + side[k] * lateral + t[k] * (u - T.u[i]) * length
            for k in range(3)
        ]
        for o, x in ((0x14, rt), (0x34, fw), (0x44, pos), (0x54, vel)):
            e.wf32(d + o, *x)
        e.wf32(d + 0x64, progress, u)
        e.w(d + 0x12, struct.pack("<h", i))
        e.wf32(d + 0xD4, v)
        e.wf32(d + 0xE4, pick([U(6, 25), U(6, 25), 0.0]) if lost else U(6, 25))
        e.wf32(d + 0xEC, pick([0, 1, -1, U(-1, 1)]))
        e.wf32(d + 0x100, lateral - rl, rl, U(0.5, 30))
        e.wu32(d + 0x1DC, pick([0, 1]))
        e.wu32(d + 0x1F8, pick([8, 8, 1, 7, 4, 11, 14, 10]))
        e.wf32(d + 0x204, pick([U(0, 1), 0.92]))
        e.wf32(d + 0x200, U(-1, 1.02))
        e.w(d + 0x1D9, bytes([rnd.randint(0, 3)]))
        e.wf32(d + 0x1E4, pick([0, 0, 0, 3.5]))
        if wide:
            scramble_car(s, rnd, a, humans, players)
            if convoy:
                e.wf32(d + 0xD4, S(20 + U(-4, 4)))
                e.wf32(d + 0x100, S(U(-0.5, 0.5) - rl))
        # body and wheels
        e.wu32(b + 0x20, pick([1, 1, 1, 1, 3, 3, 5, 0x41, 0x47, 0x21]))
        e.wf32(b + 0x24, U(-1, 1))
        e.wf32(
            e.ru32(e.ru32(m) + 0x2C) + 0x530,
            *(U(-1, 1) * pick([0.1, 3]) for _ in "xyz"),
        )
        points = e.ru32(e.ru32(m) + 0x9C)
        e.w(points + 0x106, bytes([pick([rnd.randrange(1, 45), 18, 18, 31, 32])]))
        lose = rnd.random() < 0.15
        for k in range(4):
            wheel = e.ru32(points + 0x100 + k * 0x10C)
            e.wf32(wheel + 0xA0, U(3000, 12000), U(3000, 12000))
            e.wf32(wheel + 0xD4, U(0, 2 if lose else 0.3), U(0, 160 if lose else 30))
        # model and driver
        e.wu32(m + 4, 1 | pick([0, 0x20, 0x60]))
        e.wf32(m + 0x30, *pick([(1, 0), (0, 1), (U(0, 1), 0), (0, U(0, 1)), (0, 0)]))
        e.wf32(m + 0x38, pick([0, 0, 0.5]))
        e.wf32(m + 0x74, pick([0, 0, 0, 2]))
        e.wf32(m + 0x90, U(0, 6.28))
        if wide:
            e.wf32(m + 0x90, U(-1000, 1000))
    for a in s.drivers:
        r = e.ru32(a + 4)
        e.wf32(r + 0x20, pick([0, 5, 0.001, 0.0166]))
        e.wu32(r + 0x34, rnd.randint(1, 4))
        e.w(r + 0x38, struct.pack("<2i", pick([-1, 0, 2]), pick([-1, 0, 2])))
    if mode == 8:
        who = rnd.sample(s.cars, 4)
        e.wu32(0x8E1354, who[0], pick([0, who[1]]), who[2], pick([0, who[3]]))
    # half of the time in the order that the game would have, else in the order of the snapshot
    if wide:
        for a in s.drivers:
            e.wu32(e.ru32(a + 4) + 0x28, pick([-1, -1, 0, 1]))
    if rnd.random() < 0.5:
        e.call(0x4DD2C0)


def calls(out, snapshot, rounds=20, seed=1, wide=""):
    rnd = random.Random(int(seed))
    e = Emu(snapshot, fpcw=0x1E7F)
    e.w(0x534E31, b"\x83\xc4\x0c\x90\x90")  # the end of qsort loads segment registers
    e.save()
    s = Rig(e)
    e.hook(0x4A1520, lambda e: e.ru32(s.session + 0x7C))
    d = Dump(snapshot, extra=[(ARGS, 16)])
    for n in range(int(rounds)):
        scramble(s, rnd, bool(wide))
        s.args = [0.0] * 4
        d.state(f"{n} before", s.rd)
        base = e.dirty

        def skill():
            for a in s.cars:
                e.call(0x4DF860, eax=a)

        def limits():
            for a in s.cars:
                if e.ru32(e.ru32(a + 4) + 0x11C) in (1, 2):
                    e.call(0x4E0CD0, eax=a)

        def drivers():
            for a in s.drivers:
                e.call(0x4E66F0, eax=a)

        def corner():
            car = rnd.randrange(len(s.cars))
            node = rnd.randrange(s.T.n)
            radius = S(rnd.choice([-1, 1]) * 10 ** rnd.uniform(0.5, 3.5))
            slot = e.ru32(0x8ECF88 + 0x31C * car + 0x1F0)
            v = e.call(0x4E8660, eax=e.ru32(slot + 0xC), stack=[e.f(radius), node])
            s.args = [float(car), float(node), radius, S(v.st0)]

        def handover():
            for a in (0x477C80, 0x4792E0, 0x4791E0):
                e.hook(a, lambda e: None, pop=4 if a == 0x4792E0 else 0)
            e.call(0x4E6210)

        for f in (skill, limits, drivers, corner, handover) + (
            (lambda: e.call(0x4E10E0),)
        ):
            name = f.__name__ if f.__name__ != "<lambda>" else "catchup"
            e.dirty = {}
            s.args = [0.0] * 4
            f()
            d.state(f"{n} {name}", s.rd)
            for p, x in e.dirty.items():
                e.u.mem_write(p, x)
        e.dirty = base
        e.restore()
        e.heap = e.base + 0x1000
    d.save(out)


# (function, its address, the address after the call): the message dispatcher, the car update, the tick
SITES = [
    ("drivers", 0x4E66F0, 0x4D2140),
    ("limits", 0x4E0CD0, 0x4DFFA8),
    ("catchup", 0x4E10E0, 0x49A82A),
]


def race(out, snapshot, ticks, script="", flags=""):
    from trace import Sim, script as parse

    x = Sim(snapshot)
    e = x.e
    s = Rig(e)
    if "h" in flags:
        x.handover()
    first, last, step = (int(v) for v in ticks.split(","))
    d = Dump(snapshot)
    ctl = parse(script)
    now = dict(on=False, n=0, tick=0, inside=None)

    def number(name, a):  # grid index of the car that a call is about
        if name == "catchup":
            return ""
        if name == "drivers":
            a = e.ru32(e.ru32(a + 4))
        return e.r(e.ru32(e.ru32(a + 4) + 0x78), 1)[0]

    def enter(e, name):
        car = number(name, e.reg("eax")) if now["on"] else None
        if (
            car is None
            or name != "catchup"
            and car != (now["tick"] // 3 + 1) % len(s.cars)
        ):
            return
        now["n"] += 1
        now["inside"] = f"{now['n']} {name} {car}"
        d.state(f"{now['n']} before", s.rd)

    def leave(e, name):
        if now["inside"] and name in now["inside"]:
            d.state(now["inside"], s.rd)
            now["inside"] = None

    for (
        name,
        start,
        end,
    ) in SITES:  # hooks must exist before the code runs for the first time
        e.watch(start, lambda e, name=name: enter(e, name))
        e.watch(end, lambda e, name=name: leave(e, name))
    seen = {}
    for i in range(last + 1):
        now["on"] = i >= first and (i - first) % step == 0
        now["tick"] += now["on"]
        human = [c for c in x.cars() if x._u(c[2] + 0x11C) == 5]
        if human and script:
            x.controls(human[0], **ctl(i))
        x.tick()
        for a in s.cars:
            b = e.ru32(e.ru32(a + 4) + 0x1F8)
            seen[b] = seen.get(b, 0) + 1
    print("behaviours per tick and car", dict(sorted(seen.items())))
    d.save(out)


def place(s, d, yaw, lateral, speed, laps=""):
    """Arguments of 0x50b1f0 that put a car on the track, turned by YAW degrees, LATERAL m from the centre."""
    e, T = s.e, s.T
    laps = S(float(laps or e.rf32(d + 0x64)))
    i = T.node(S(T.wrap(laps)))
    c, k = math.cos(math.radians(float(yaw))), math.sin(math.radians(float(yaw)))
    f = [T.tan[i][n] * c + T.lat[i][n] * k for n in range(3)]
    w = e.alloc(32)
    e.wf32(w, *f, 0, *(v * float(speed) for v in f), 0)
    return [e.f(laps), e.f(float(lateral)), w, w + 16 if float(speed) else 0]


def loop(out, snapshot, ticks, script="", index=0):
    from trace import Sim, script as parse

    x = Sim(snapshot, index=int(index))
    where, _, script = script.rpartition(";;")
    if not script:
        x.handover()
    if where:
        s = Rig(x.e)
        if script:  # one lap to go
            x.e.wu32(s.flow + 0x10, 1)
            x.e.wu32(0x8E12D4, 1)
        # by grid index, the player's car first
        cars = sorted(s.cars, key=lambda a: x.e.r(x.e.ru32(x.e.ru32(a + 4) + 0x78), 1))
        for a, one in zip(cars, where.split("/"), strict=False):
            data = x.e.ru32(a + 4)
            back = place(s, data, *one.split(","))
            x.e.call(0x50B1F0, eax=x.e.ru32(data + 0xC0), stack=back)
    ctl = parse(script)
    d = Dump(snapshot)
    d.state("0", x.e.r)
    seen = {}
    for n in map(int, ticks.split(",")):
        while x.n < n:
            human = [c for c in x.cars() if x._u(c[2] + 0x11C) == 5]
            for c in human if script else ():
                x.controls(c, **ctl(x.n))
            x.tick()
            for c in x.cars():
                b = x._u(c[2] + 0x1F8)
                seen[b] = seen.get(b, 0) + 1
        d.state(str(n), x.e.r)
    print("behaviours per tick and car", dict(sorted(seen.items())))
    print("control of the cars", [x._u(c[2] + 0x11C) for c in x.cars()])
    d.save(out)


def recover(out, snapshot, yaw, lateral, speed, seconds, every, laps=""):
    from trace import Sim

    x = Sim(snapshot)
    e = x.e
    s = Rig(e)
    T = s.T
    a = next(a for a in s.cars if e.ru32(e.ru32(a + 4) + 0x11C) == 1)
    d, dump = e.ru32(a + 4), Dump(snapshot)
    body, model = e.ru32(d + 0x78), e.ru32(d + 0xC0)
    back = place(s, d, yaw, lateral, speed, laps)
    now = dict(n=0, inside=False, id=None)

    def enter(e):
        if e.ru32(e.ru32(e.reg("eax") + 4)) != a:
            return
        now["n"] += 1
        behaviour = e.ru32(d + 0x1F8)
        if now["n"] % int(every) == 0 and behaviour in (11, 14, 10, 0, 13):
            now["inside"] = True
            dump.state(f"{now['n']} before", s.rd)

    def leave(e):
        if now["inside"]:
            now["inside"] = False
            dump.state(f"{now['n']} drivers {e.r(body, 1)[0]}", s.rd)

    e.watch(0x4E66F0, enter)
    e.watch(0x4D2140, leave)
    e.call(0x50B1F0, eax=model, stack=back)
    dt = e.rf32(0x8E3550)
    for n in range(int(float(seconds) / dt)):
        x.tick()
        b = e.ru32(d + 0x1F8)
        if b != now["id"] or n % 60 == 0:
            now["id"] = b
            node = struct.unpack("<h", e.r(d + 0x12, 2))[0]
            fw = e.rf32(d + 0x34, 3)
            h = sum(p * q for p, q in zip(fw, T.tan[node], strict=True))
            at = e.rf32(d + 0x100) + e.rf32(d + 0x104)
            print(
                f"t {n * dt:6.2f} id {b:2d} heading {h:6.3f} speed {e.rf32(d + 0xD4):5.2f} lateral {at:6.2f} of {T.w[node] / 2:.2f} throttle"
                f" {e.rf32(d + 0xFC):.2f} brake {e.rf32(d + 0xE0):.2f} steer {e.rf32(d + 0xF8):5.2f} handbrake {e.rf32(model + 0x38):.1f}"
                f" contact {e.ru32(body + 0x20):#x}"
            )
    dump.save(out) if dump.states else None


if __name__ == "__main__":
    {"calls": calls, "race": race, "loop": loop, "recover": recover}[sys.argv[1]](
        *sys.argv[2:]
    )
