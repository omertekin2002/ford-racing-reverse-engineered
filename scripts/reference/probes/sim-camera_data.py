#!/usr/bin/env python3
"""Test data of the cameras for the Rust port: the original's directors (0x4e5780, once per tick) on arranged and on driven races.
  PY sim-camera_data.py SNAPSHOT NAME [SCENARIO..] [--out DIR]     PY sim-camera_data.py --poses SNAPSHOT OUT     adds the poses of the stored cameras (0x4380e0) to OUT

The files of fr3-sim: sim-camera_one from the race snapshot numeric-oracle/snapA with the scenarios chase intro tv every demo replay outro elimination relay race;
sim-camera_two from a split-screen race on JAPCF at 3 cars, taken like any other (navigate.py N race JAPCF --p2 CAR --ai 1 --snapshot DIR), with two two_end;
sim-camera_storm and sim-camera_storm_two from ELIMINATION races (ENGCF, 66_GT40, 5 others; PACAF, F150, --p2 MODEL_T, 4 others) with storm-31 storm-35 and storm-14 storm-17.
`FR3_SCENES=DIR cargo test --release -p fr3-sim --test sim-camera many` runs all files of a folder (--out DIR): any storm-N, and relay_storm-N outside of ELIMINATION.

Writes NAME.bin (memory images: "start" and the state after each scenario) and NAME_steps.bin (one image with a single range at 0x1000: for each scenario the
words below, each XORed with the same word of the step before) and NAME.json (scenarios with their events).
A step: dt, generator; per car: matrix (12), velocity, lap fraction, speed, opacity, finish, behaviour, body active, body position; order of the cars. Then what the
original made of it: generator, per director the words of `director_words`, camera settings, the views, per car the opacity by view, set and published."""

import json
import math
import os
import random
import struct
import sys
from fractions import Fraction

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
sys.path.insert(0, R + "/scripts/reference/probes")
from camera_lib import Cam  # noqa: E402
from emu import Emu  # noqa: E402
from trace import Sim, script  # noqa: E402
from world_dump import Dump  # noqa: E402

NONE = 0xFFFFFFFF


def chop(x):
    """The nearest f32 not farther from zero than the fraction x."""
    v = struct.unpack("<f", struct.pack("<f", float(x)))[0]
    return (
        struct.unpack(
            "<f", struct.pack("<I", struct.unpack("<I", struct.pack("<f", v))[0] - 1)
        )[0]
        if abs(Fraction(v)) > abs(x)
        else v
    )


def hardware_sines(e):
    """0x42cf90 with the results of a real x87. The emulator takes sine and cosine from the C library, which gives cos(1e-9) = 1; the processor, rounding
    toward zero, 0.99999994 (tried here with FCOS under the game's control word)."""

    def sin_cos(e):
        sp = e.reg("esp")
        a = e.rf32(sp + 4)
        s, c = Fraction(math.sin(a)), Fraction(math.cos(a))
        if abs(a) < 2.0**-68:  # below that the processor gives the angle and exactly 1
            s, c = Fraction(a), Fraction(1)
        elif abs(a) < 1e-3:
            x = Fraction(a)
            s, c = x - x**3 / 6 + x**5 / 120, 1 - x**2 / 2 + x**4 / 24
        e.wf32(e.ru32(sp + 8), chop(s) if a else a)  # a fraction has no -0
        e.wf32(e.ru32(sp + 12), chop(c))

    e.hook(0x42CF90, sin_cos, 12)


class Rig:
    def __init__(s, snap):
        s.s = Sim(snap)
        s.e = e = s.s.e
        for a in (0x477AB0, 0x477A90):
            e.hook(a, lambda e: None)  # key sets
        hardware_sines(e)
        s.published = {}

        def opacity(e):
            (o,) = struct.unpack("<f", e.r(e.reg("esp") + 4, 4))
            s.published[(e.reg("eax"), e.reg("edx"))] = o

        e.watch(0x515290, opacity)
        s.places = {}

        def place(e):
            s.places[e.reg("eax")] = e.ru32(e.reg("esp") + 4, 4)

        e.watch(0x516C90, place)
        s.c = c = Cam(e)
        s.session = c.session()
        s.cars = []
        for _m, p, _d, _st in s.s.cars():
            s.cars.append(e.ru32(p + 0xC))
        s.data = [c.d(x) for x in s.cars]
        s.bodies = [p for _m, p, _d, _st in s.s.cars()]
        s.dirs = sorted(c.walk(s.session, 5), key=lambda d: e.ru32(c.d(d) + 0x104))
        s.cams = {}
        for d in s.dirs:
            for o in c.walk(d, 7):
                s.cams[o] = len(s.cams)
        s.words = []
        s.last = []
        s.events = []
        s.steps = 0
        s.placed = 0  # the cars already stand where they are in the coming step
        s.arg = e.alloc(64)
        s.length = e.rf32(e.ru32(0x8F9E30) + 0x48)

    def car_id(s, p):
        return s.cars.index(p) if p else NONE

    def order(s):
        o, p = [], s.c.first(s.session, 0x13)
        while p:
            o.append(s.cars.index(p))
            p = s.c.next(p, 0x13)
        return o

    # ---- what a step begins with
    def inputs(s):
        e = s.e
        w = [e.ru32(0x8E3550), e.ru32(0x592620)]
        for d, b in zip(s.data, s.bodies, strict=True):
            for row in range(4):
                w += e.ru32(d + 0x14 + 16 * row, 3)
            w += e.ru32(d + 0x54, 3)
            w += [e.ru32(d + o) for o in (0x68, 0xD4, 0x74, 0x1F4, 0x1F8)]
            w.append(e.r(b + 2, 1)[0])
            w += e.ru32(e.ru32(b + 0x34), 3)
            for v in (0x23C, 0x240):  # the car's own update does this
                e.wf32(d + v, 1.0)
        return w + s.order()

    def outputs(s):
        e = s.e
        w = [e.ru32(0x592620)]
        for d in s.dirs:
            w += s.director_words(d)
        w += [e.call(0x4A1FB0, eax=p).eax for p in range(len(s.dirs))]
        for p, d in enumerate(
            s.dirs
        ):  # what the renderer sees: on, field of view, place, own car shown, depth of field
            view, cam, car = 0x8F3600 + 0x840 * p, s.c.first(d, 8), s.c.first(d, 6)
            on = e.ru32(view + 0x29C)
            w += [on]
            if on:
                w += [e.ru32(view + 0x2B4), *s.places[p]]
                w += [
                    e.call(0x4D4F00, eax=cam, edx=car).eax,
                    e.call(0x4E3A00, eax=d, edx=s.arg, ebx=s.arg + 4).eax,
                ]
            else:
                w += [0] * 7
        for d, c in zip(s.data, s.cars, strict=True):
            w += e.ru32(d + 0x23C, 2)
            w += [e.f(s.published.get((c, v), -1.0)) for v in range(2)]
        return w

    def director_words(s, d):
        e, a = s.e, s.c.d(d)
        first = s.c.first
        cam = first(d, 8)
        w = [
            s.car_id(first(d, 6)),
            s.cams.get(cam, NONE),
            s.cams.get(first(d, 9), NONE),
        ]
        w += [e.ru32(a + o) for o in (0x44, 0x6C, 0x88, 0xEC, 0xF0, 0xF4, 0x108)]
        c = s.c.d(cam)
        m = s.c.d(s.c.mounting(cam))
        for row in range(4):
            w += e.ru32(c + 0x14 + 16 * row, 3)
        w += e.ru32(c + 0x54, 3)
        w += e.ru32(c + 0x114, 3)
        w += [e.ru32(c + 0x10C), e.ru32(c + 0xD4)]
        w += e.ru32(m + 0x44, 3)
        w += e.ru32(m + 0x54, 3)
        shake, chase, reverse = e.ru32(c + 0xB8), e.ru32(m + 0xAC), e.ru32(m + 0xC4)
        w += e.ru32(shake + 0x28, 3) if shake else [0] * 3
        w += [e.ru32(chase), e.ru32(chase + 0xC)] if chase else [0] * 2
        w += e.ru32(reverse + 8, 3) if reverse else [0] * 3
        return w

    def record(s, words):
        s.words += (
            [x ^ y for x, y in zip(words, s.last, strict=True)] if s.last else words
        )
        s.last = words

    def step(s, dt=None):
        """The directors alone."""
        e = s.e
        if dt is not None:
            e.wf32(0x8E3550, dt)
        w = s.inputs()
        o = s.c.first(s.session, 5)
        while o:
            e.call(0x4E5780, eax=o)
            o = s.c.next(o, 5)
        e.call(0x4DDFD0)
        s.record(w + s.outputs())
        s.steps += 1
        s.placed = 0

    # ---- events: name as in the Rust test
    def event(s, name, *args):
        s.events.append([s.steps, name, s.placed, *args])
        getattr(s, "do_" + name)(*args)

    def do_next_view(s, player):
        s.e.wu32(s.arg, player)
        s.e.call(0x4EBA00, eax=s.arg)

    def do_look_behind(s, player, held):
        s.e.wu32(s.arg, player, 0, 0, 0, 0, s.e.f(1.0 if held else 0.0))
        s.e.call(0x4EB970, eax=s.arg)

    def do_intro(s):
        s.e.call(0x4EB700, eax=s.session)

    def do_outro(s):
        s.e.call(0x4EB7A0, eax=s.session)

    def do_end_sequence(s, player):
        s.e.call(0x4E4A70, eax=s.dirs[player])

    def do_tv(s, on, auto):
        s.e.call(0x4EBC00, eax=s.session, edx=on, ebx=auto)

    def do_single_view(s, player):
        s.e.call(0x4EBC60, eax=s.session, edx=player)

    def do_other_player(s):
        s.e.call(0x4EBB00)

    def do_subject(s, player, car, transition):
        s.e.call(0x4E4E40, eax=s.dirs[player], edx=s.cars[car])
        if transition:
            s.e.call(0x4E3390, eax=s.dirs[player])

    def do_setting(s, player, group):
        s.e.call(0x4A1F70, eax=player, edx=group)

    def do_mode(s, mode):
        s.e.wu32(s.e.ru32(0x5917B4) + 0x30, mode)
        if mode == 3:
            for d in s.dirs:
                s.e.call(0x4E41D0, eax=d)

    def do_replay_mode(s, mode):
        s.e.wu32(s.e.ru32(0x595260) + 0xC, mode)

    def do_control(s, car, control):
        s.e.wu32(s.data[car] + 0x11C, control)

    def do_only_camera(s, camera):
        for o, i in s.cams.items():
            s.e.wf32(s.c.d(o) + 0xD8, 0.0, 1.0 if i == camera else 0.0)
        for d in s.dirs:
            s.e.wu32(s.c.d(d) + 0xEC, 0)

    def do_attract(s, on):
        s.e.wu32(0x8D9780, on)

    def do_seed(s, seed):
        s.e.wu32(0x592620, seed)

    # ---- arranged cars
    def centre(s, u):
        out = s.arg + 32
        node = s.e.call(0x5284D0, stack=[s.e.f(u), 0]).eax
        s.e.call(0x5293A0, edx=NONE, stack=[s.e.f(u), node, out])
        return s.e.rf32(out, 3)

    def pose(s, car, u, side, height, turn, pitch, roll, speed):
        a, b = s.centre(u % 1.0), s.centre((u + 2 / s.length) % 1.0)
        yaw = math.atan2(b[0] - a[0], b[2] - a[2])
        x = a[0] + math.cos(yaw) * side
        z = a[2] - math.sin(yaw) * side
        s.put(car, u % 1.0, (x, a[1] + height, z), yaw + turn, pitch, roll, speed)

    def put(s, car, u, at, yaw, pitch, roll, speed):
        cy, sy, cp, sp = math.cos(yaw), math.sin(yaw), math.cos(pitch), math.sin(pitch)
        cr, sr = math.cos(roll), math.sin(roll)
        f = [sy * cp, sp, cy * cp]
        r0, u0 = [cy, 0, -sy], [-sy * sp, cp, -cy * sp]
        r = [cr * p + sr * q for p, q in zip(r0, u0, strict=True)]
        q = [cr * p - sr * v for v, p in zip(r0, u0, strict=True)]
        d, e = s.data[car], s.e
        for i, row in enumerate((r, q, f, at)):
            e.wf32(d + 0x14 + 16 * i, *row)
        e.wf32(d + 0x54, *(speed * v for v in f))
        e.wf32(d + 0x68, u)
        e.wf32(d + 0xD4, speed)
        e.wf32(e.ru32(s.bodies[car] + 0x34), *at)


def fly(g, rng, steps, u, speed, dts, wild=1.0):
    """Moves the subject (car 0) along the road with swinging side, height and angles, and the next two cars around it."""
    f = [rng.uniform(0.2, 2.5) for _ in range(8)]
    t = 0.0
    for i in range(steps):
        dt = dts[i % len(dts)]
        t += dt
        u += speed * dt / g.length
        w = [math.sin(k * t + j) * wild for j, k in enumerate(f)]
        drop = -1.5 if (i // 25) % 5 == 4 else 0.0
        g.pose(
            0,
            u,
            9 * w[0],
            0.4 + 0.6 * w[1] + drop,
            0.8 * w[2],
            0.35 * w[3],
            0.5 * w[4],
            speed * (1 + 0.2 * w[5]),
        )
        for c in range(1, min(3, len(g.cars))):
            g.pose(
                c,
                u - (2 + 3 * c + 3 * w[5 + c]) / g.length,
                9 * w[0] + 2 * w[6],
                1.0 + w[c],
                w[c],
                0,
                0,
                speed,
            )
        g.placed = 1
        yield i, dt


STEPS = (0.0083, 0.0166, 0.0166, 0.0333, 0.0166, 0.0249)


def chase(g, rng):
    look = {55: 1, 71: 0, 150: 1, 158: 0, 214: 1, 226: 0}
    for i, dt in fly(g, rng, 330, 0.03, 38.0, STEPS):
        if i % 50 == 40:
            g.event("next_view", 0)
        if i in look:
            g.event("look_behind", 0, look[i])
        g.step((0.0, 0.1999)[i // 100 % 2] if i % 100 == 99 else dt)


def intro(g, rng):
    g.event("setting", 0, 1)
    g.event("intro")
    for _ in range(96):
        g.step(0.0333)
    g.event("setting", 0, 2)
    g.event("intro")
    for _ in range(24):
        g.step(0.0166)
    g.event("end_sequence", 0)
    for _ in range(8):
        g.step(0.0166)


def tv(g, rng):
    g.event("tv", 1, 0)
    for _i, _dt in fly(g, rng, 420, 0.0, 95.0, (0.1,), 0.4):
        g.step(0.1)


def every(g, rng):
    """Each stored camera for a few steps."""
    g.event("tv", 1, 0)
    n = 0
    for o, k in g.cams.items():
        if g.e.ru32(g.c.d(o) + 0xAC) in (0xE, 0xF):
            g.event("only_camera", k)
            for _i, dt in fly(g, rng, 6, 0.013 * n, 40.0, (0.0333, 0.4, 0.0166), 0.7):
                g.step(dt)
            n += 1


def demo(g, rng):
    g.event("tv", 1, 1)
    for i, _dt in fly(g, rng, 300, 0.2, 60.0, (0.1,), 0.4):
        if i % 20 == 0:
            for d in g.data:
                g.e.wu32(d + 0x1F8, rng.randrange(15))
        g.step(0.1)
    g.event("tv", 0, 1)
    for _i, _dt in fly(g, rng, 100, 0.5, 60.0, (0.1,), 0.4):
        g.step(0.1)
    g.event("tv", 0, 0)
    g.step(0.1)


def replay(g, rng):
    g.event("replay_mode", 3)
    g.event("tv", 1, 0)
    for i, dt in fly(g, rng, 150, 0.4, 40.0, STEPS, 0.6):
        if i % 12 == 8:
            g.event("next_view", 0)
        g.step(dt)


def outro(g, rng):
    g.event("outro")
    g.event("tv", 1, 0)
    g.event("control", 0, 1)
    for i, _dt in fly(g, rng, 60, 0.9, 50.0, (0.0333,), 0.5):
        if i == 30:
            g.event("next_view", 0)
        g.step(0.0333)


def elimination(g, rng):
    g.event("mode", 3)
    for i, _dt in fly(g, rng, 200, 0.6, 50.0, (0.0333,), 0.5):
        if i == 5:
            g.e.wu32(g.data[0] + 0x1F4, -2)
        if i == 140:
            g.e.wu32(g.data[3] + 0x1F4, -2)
        if i > 100 and i % 9 == 0:
            for c in range(3, len(g.cars)):
                g.pose(c, rng.random(), 0, 1, 0, 0, 0, 30)
        g.step(0.0333)


def relay(g, rng):
    g.event("mode", 8)
    for i, dt in fly(g, rng, 260, 0.7, 40.0, (0.0166,), 0.5):
        if i == 5:
            g.event("subject", 0, 1, 1)
        if i == 90:
            g.event("next_view", 0)
        if i in (92, 97):
            g.event("look_behind", 0, int(i == 92))
        if i == 100:
            g.event("look_behind", 0, 1)
        if i == 104:
            g.event("subject", 0, 2, 1)
        if i == 180:
            g.event("subject", 0, len(g.cars) - 1, 1)
        if i == 190:
            g.event("subject", 0, 0, 0)
        if i == 200:
            g.event("replay_mode", 3)
            g.event("subject", 0, 1, 1)
        g.step(dt)


def race(g, rng, ticks=240, players=1):
    """The whole original tick with a driver who also meets walls. The directors run inside it."""
    e = g.e
    ctl = script("0:t=1,60:s=0.7,100:s=-1,140:s=0;b=1;t=0,170:t=1;b=0;s=1,200:s=0.2")
    views = {
        30: ("next_view",),
        75: ("look_behind", 1),
        95: ("look_behind", 0),
        120: ("next_view",),
        150: ("next_view",),
        185: ("next_view",),
    }
    w = []
    e.watch(0x4E57A0, lambda e: w or w.extend(inside()))

    def inside():  # not `inputs`: calls are not possible here, and the opacities were reset by the car
        v = [e.ru32(0x8E3550), e.ru32(0x592620)]
        for d, b in zip(g.data, g.bodies, strict=True):
            for row in range(4):
                v += e.ru32(d + 0x14 + 16 * row, 3)
            v += e.ru32(d + 0x54, 3)
            v += [e.ru32(d + o) for o in (0x68, 0xD4, 0x74, 0x1F4, 0x1F8)]
            v.append(e.r(b + 2, 1)[0])
            v += e.ru32(e.ru32(b + 0x34), 3)
            assert e.rf32(d + 0x23C, 2) == (1.0, 1.0)
        return v

    for i in range(ticks):
        for p in range(players):
            if i in views:
                name, *a = views[i]
                g.event(name, p, *a)
            human = [c for c in g.s.cars() if e.ru32(c[2] + 0x11C) == 5]
            g.s.controls(human[p], **ctl(i + 20 * p))
        w.clear()
        g.s.tick()
        g.record(w + g.order() + g.outputs())
        g.steps += 1


def storm(g, rng, steps=500):
    """Everything that can happen to the cameras, at random moments and places. Not in a mode: hand-overs outside of RELAY."""
    e, n = g.e, len(g.cars)
    players = len(g.dirs)
    mode = e.ru32(e.ru32(0x5917B4) + 0x30)
    replaying = 0
    wild = rng.random()
    for p in range(players):
        g.event("setting", p, rng.randint(1, 3))
    if rng.random() < 0.3:
        g.event("replay_mode", 3)
        replaying = 1
    demo = rng.random() < 0.3 and mode != 3
    if demo:
        g.event("attract", 1)
    if players == 2 and rng.random() < 0.4:
        g.event("single_view", rng.randrange(2))
    at = [[rng.random(), rng.uniform(5, 70)] for _ in range(n)]
    walk = [[rng.uniform(0.1, 3) for _ in range(6)] for _ in range(n)]
    close = rng.random() < 0.7
    dts = [e.rf32(0x592C1C + 16 * i + 4) for i in rng.sample(range(1, 30), 3)]
    t = 0.0
    for i in range(steps):
        dt = rng.choice(dts)
        t += dt
        if rng.random() < 0.02:
            at[rng.randrange(n)][0] = rng.random()
        for c in range(n):
            at[c][1] = min(max(at[c][1] + rng.uniform(-2, 2), 0), 130)
            at[c][0] = (at[c][0] + at[c][1] * dt / g.length) % 1.0
            if close and c:
                at[c][0] = (at[0][0] - (c * 2.5 - 6) / g.length) % 1.0
            w = [math.sin(k * t + j) * wild for j, k in enumerate(walk[c])]
            height = 0.2 + 0.8 * w[1] - (2.0 if (i // 40 + c) % 9 == 8 else 0)
            g.pose(c, at[c][0], 8 * w[0], height, w[2], w[3], 1.5 * w[4], at[c][1])
        e.call(0x4DD2C0)  # sorts the cars
        g.placed = 1
        k = rng.random()
        p = rng.randrange(players)
        on = [e.ru32(g.c.d(d) + 0x108) for d in g.dirs]
        out = [e.ru32(a + 0x1F4) == 0xFFFFFFFE for a in g.data]
        if k < 0.04:
            g.event("next_view", p)
        elif k < 0.10 and on[p]:  # with the view off the original reads address 4
            g.event("look_behind", p, rng.randrange(2))
        elif k < 0.11:
            g.event("tv", 1, rng.randrange(2) if players == 1 else 0)
        elif k < 0.115:
            g.event("tv", 0, rng.randrange(2) if players == 1 else 0)
        elif k < 0.12 and not replaying and not demo:
            g.event("intro")
        elif k < 0.13:
            for q in range(players):
                if e.ru32(g.c.d(g.dirs[q]) + 0x6C) == 1:
                    g.event("end_sequence", q)
        elif k < 0.133 and not demo:
            g.event("outro")
        elif k < 0.137 and sum(on) == 1 and players == 2:
            g.event("other_player")
        elif k < 0.14:
            g.event("control", rng.randrange(n), rng.choice((1, 5, 5)))
        elif k < 0.16 and mode == 3:
            free = [c for c in range(n) if not out[c]]
            if len(free) > 2:
                e.wu32(g.data[rng.choice(free)] + 0x1F4, -2)
        elif k < 0.18 and mode != 3:
            subject = [g.car_id(g.c.first(d, 6)) for d in g.dirs]
            others = [c for c in range(n) if c not in subject]
            if on[p] and others:
                g.event("subject", p, rng.choice(others), int(mode == 8))
        elif k < 0.2:
            e.wu32(g.data[rng.randrange(n)] + 0x1F8, rng.randrange(15))
        elif k < 0.21:
            e.wf32(g.data[rng.randrange(n)] + 0x74, rng.choice((0.0, 0.3, 1.0, 1.0)))
        elif k < 0.215:
            g.bodies[c := rng.randrange(n)]
            e.w(g.bodies[c] + 2, bytes([rng.randrange(2)]))
        elif k < 0.216:
            g.event("setting", p, rng.randint(1, 3))
        g.step(dt)


def two(g, rng):
    race(g, rng, 200, 2)


def two_end(g, rng):
    g.event("intro")
    for _ in range(12):
        g.step(0.0333)
    for p in (1, 0):
        g.event("end_sequence", p)
    g.event("outro")
    g.event("single_view", 1)
    g.event("tv", 1, 0)
    for i, dt in fly(g, rng, 60, 0.3, 40.0, (0.0333,), 0.5):
        if i % 20 == 15:
            g.event("other_player")
        if i in (30, 40, 50):
            g.event("next_view", 0)
        g.step(dt)
    g.event("single_view", 0)
    g.step(0.0166)


def main():
    a = sys.argv[1:]
    if a[0] == "--poses":
        return poses(*a[1:])
    out = R + "/rust/crates/fr3-sim/tests/data"
    if "--out" in a:
        i = a.index("--out")
        out = a[i + 1]
        del a[i : i + 2]
    snap, name, *which = a
    dump = Dump(snap, fresh="--fresh" in which)
    which = [w for w in which if w[0] != "-"]
    g = Rig(snap)
    dump.state("start", g.s.rd)
    words, scenarios = [], []
    for k, scenario in enumerate(which):
        g = Rig(snap)
        g.event("seed", 1000 + k)
        kind, *number = scenario.split("-")
        if kind == "relay_storm":
            g.event("mode", 8)
        storm_of = kind.endswith("storm")
        globals()["storm" if storm_of else kind](g, random.Random(scenario))
        dump.state(scenario, g.s.rd)
        scenarios.append(
            dict(
                name=scenario,
                at=len(words),
                step=len(g.last),
                steps=g.steps,
                events=g.events,
            )
        )
        words += g.words
        print(scenario, g.steps, "steps")
    blob = struct.pack(f"<{len(words)}I", *words)
    d = Dump.__new__(Dump)
    d.ranges, d.states = [(0x1000, len(blob))], [("steps", [blob])]
    d.save(f"{out}/{name}_steps.bin")
    dump.save(f"{out}/{name}.bin")
    head = dict(track=track(g.e), surface=surface(g.e), scenarios=scenarios)
    with open(f"{out}/{name}.json", "w") as f:
        json.dump(head, f)


def track(e):
    t = e.ru32(e.ru32(0x5917B4) + 0xC30)
    return e.r(t + 0x21, 32).split(b"\0")[0].decode()


def surface(e):
    return e.r(e.ru32(e.ru32(0x5917B4) + 0xC30) + 0x64, 1)[0]


def poses(snap, out):
    """Cameras in the original's list order: duration, then per time: the time, the 12 numbers of the pose and the field of view."""
    e = Emu(snap)
    hardware_sines(e)
    c = Cam(e)
    rows = []
    m = e.alloc(64)
    for o in c.walk(c.director(), 7):
        r = e.ru32(c.d(o) + 0x110)
        if not r:
            continue
        row = [e.ru32(r + 0x5C)]
        for t in (0.0, 0.0166, 0.37, 1.1, 1.93, 2.9, 5.03, 7.7, 21.0):
            f = e.call(0x4380E0, eax=r, stack=[e.f(t), m]).st0
            row.append(e.f(t))
            for i in range(4):
                row += e.ru32(m + 16 * i, 3)
            row.append(e.f(f))
        rows.append(" ".join(f"{x:x}" for x in row))
    with open(out, "a") as f:
        f.write(track(e) + "\n" + "\n".join(rows) + "\n")
    print(out, len(rows), "cameras")


if __name__ == "__main__":
    main()
