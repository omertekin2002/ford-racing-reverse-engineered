#!/usr/bin/env python3
"""Test data for the effects of fr3-sim (tests/sim-effects.rs): the effect code of the original on six cars that are thrown around on a track.

venv python sim-effects_vectors.py SNAPSHOT OUT.bin [EPISODES] [SEED] [FIRST] [no_particles]    episodes; as after a start with that argument
venv python sim-effects_vectors.py race SNAPSHOT OUT.bin TICKS EVERY SCRIPT [N]        calls that the game makes itself while it races (trace.py's scripts)
venv python sim-effects_vectors.py colours SNAPSHOT OUT.json                           colours of particles as 0x46faa0 draws them
venv python sim-effects_vectors.py areas OUT.bin TRACK=SNAPSHOT ...                    which light area holds a place (0x465550), 2000 places a track
An episode: cars, wheels, pedals, surfaces, cameras and the tick get random values (state "N before"), then K ticks run (state "N after"). In each tick
  for every car in the order of its update list: 0x517930 wheel effects, 0x4e06b0 boost flame; 0x46bd50 for some contacts; 0x514f60; 0x4df0d0 for every car (parts and
  exhaust smoke); 0x514ac0 light; then cars move by velocity * tick and the active cameras by a fixed step.
Behind ARGS: K, the camera's step, and the contacts. In the state "marks": the table of skid marks 0x8b0990 (45 pairs: sliding, rolling), and behind COLOURS
the average colour of each texture of the track (0x4181b0). Behind PARTS: before, the opacity of each car; after, what it shows (Scene.shown).
Race: every EVERYth tick the states around the calls ("N wheels CAR", "N flame CAR", "N off CAR", "N update", "N sparks" and "N after"); sparks always, their arguments behind ARGS.
With N at most so many calls of a kind, and only of the car 0."""

import json
import math
import os
import random
import struct
import sys
from fractions import Fraction

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from trace import Sim
from world_dump import Dump

ARGS = 0x7FF10000
CONTACTS = 24
ARGS_SIZE = 4 * (8 + 11 * CONTACTS)
COLOURS = 0x7FF20000
PARTICLES = 0x58FEEC  # 0 after a start with no_particles
COLOURS_SIZE = 4 * 1024
PARTS = 0x7FF30000
PARTS_SIZE = 6 * 32
EFFECTS = 22  # EFFECT_TYPEs of SURFACE.DAT


def store(x):
    """A store to a f32 variable: truncated."""
    y = np.float32(float(x))
    if abs(Fraction(float(y))) > abs(Fraction(x)):
        y = np.nextafter(y, np.float32(0))
    return float(y)


class Scene:
    def __init__(s, snapshot, seed):
        s.sim = Sim(snapshot)
        s.e = s.sim.e
        s.rnd = random.Random(seed)
        shape = s.sim.call(
            0x438810, eax=s.e.ru32(0x894DB4)
        ).eax  # its lights: a car points to that of its area
        lights = (s.e.ru32(shape + 0x38), (s.e.r(shape + 0x17, 1)[0] & 0x3F) * 0x5C)
        s.d = Dump(snapshot, extra=[(0x8B0990, 4), (PARTICLES, 4), lights])
        # nobody in these races has a moving spoiler: all get one
        s.spoilers = [(s.e.alloc(4), s.e.alloc(0x30)) for _ in range(6)]
        for a, b in s.spoilers:
            s.d.ranges += [(a, 4), (b, 0x30)]
            s.e.wu32(a, b)
        s.table = s.e.ru32(0x8B0990)
        s.d.ranges += [
            (s.table, 45 * 8),
            (ARGS, ARGS_SIZE),
            (COLOURS, COLOURS_SIZE),
            (PARTS, PARTS_SIZE),
        ]
        s.args = s.parts = b""
        s.colours = s.texture_colours()
        u = s.e.ru32
        s.cars = []
        a = u(u(u(0x8DB740 + 12) + 4))
        while a:
            s.cars.append((a, u(a + 4)))
            a = u(u(a + 4) + 4)
        s.cameras = []
        a = u(u(u(0x8DB740 + 16) + 4))
        while a:
            director = u(a + 4)
            s.cameras.append(u(u(director + 8) + 4))
            a = u(director + 0x38)
        line = u(0x8F9E30)
        n = int(s.e.rf32(line + 0x44))
        s.line = [s.e.rf32(u(line) + 16 * i, 3) for i in range(n)]
        s.boxes = [s.e.rf32(0x89B300 + 0x80 * i, 3) for i in range(u(0x590680))]
        group = u(0x590684)  # fires and the like, which only burn near the camera
        while group:
            emitter = u(group)
            if u(group + 0x20) == 1 and u(emitter + 4) >> 1 in (8, 9, 14):
                s.boxes.append(s.e.rf32(emitter + 8, 3))
            group = u(group + 0x2C)
        s.surfaces = s.e.r(0x8F9574, 45 * 0x24)

    def texture_colours(s):
        """+0x34 of every texture of the track's table; what stands behind its end is of no use."""
        models = s.sim.call(0x4387E0, eax=s.sim.call(0x45E5D0).eax).eax
        table = s.e.ru32(models + 0xF8)
        out = []
        for i in range(COLOURS_SIZE // 4):
            try:
                out.append(s.e.ru32(s.e.ru32(table + 4 * i) + 0x34))
            except Exception:
                out.append(0)
        return struct.pack(f"<{len(out)}I", *out)

    def rd(s, a, n):
        if a == PARTS:
            return s.parts.ljust(PARTS_SIZE, b"\0")
        if a == COLOURS:
            return s.colours
        return s.args.ljust(ARGS_SIZE, b"\0") if a == ARGS else s.sim.rd(a, n)

    def shown(s):
        """What the drawn cars show, by grid index: brake lights, reverse lights, number of the flame mesh, blurred wheels; -1 without such a part."""
        out = b""
        u, byte = s.e.ru32, lambda a: s.e.r(a, 1)[0]

        def visible(count, nodes):
            return u(u(u(nodes)) + 8) & 1 if byte(count) else -1

        for _, data in sorted(s.cars, key=lambda c: s.index(c[1])):
            flames = [visible(data + 0x213 + i, data + 0x32C + 4 * i) for i in range(4)]
            wheels = [
                u(u(u(data + 0x294 + 0x1C * w)) + 8) & 1
                if u(u(data + 0x294 + 0x1C * w))
                else -1
                for w in range(4)
            ]
            flame = (
                -1
                if flames[0] < 0
                else max((i + 1 for i in range(4) if flames[i] > 0), default=0)
            )
            out += struct.pack(
                "<8i",
                visible(data + 0x20E, data + 0x31C),
                visible(data + 0x211, data + 0x324),
                flame,
                *wheels,
                0,
            )
        return out

    def index(s, data):
        return struct.unpack("<b", s.e.r(s.e.ru32(data + 0x78), 1))[0]

    def scramble(s):
        e, rnd = s.e, s.rnd
        opacities = [1.0] * 8
        dt = rnd.choice([0.0166, 0.0166, 0.0083, 0.0333])
        e.wf32(0x8E3550, store(dt))
        for i in range(45):  # some surfaces throw up something else
            own = s.surfaces[i * 0x24 + 8]
            e.w(
                0x8F9574 + i * 0x24 + 8,
                bytes([rnd.randrange(EFFECTS) if rnd.random() < 0.6 else own]),
            )
        for _, data in s.cars:
            model = e.ru32(data + 0xC0)
            body = e.ru32(model)
            state, points = e.ru32(body + 0x2C), e.ru32(body + 0x9C)
            at = rnd.choice(s.line)
            place = [
                store(at[0] + rnd.uniform(-25, 25)),
                store(at[1] + rnd.uniform(0, 1)),
                store(at[2] + rnd.uniform(-25, 25)),
            ]
            speed = rnd.choice(
                [0, 0.2, rnd.uniform(0, 9), rnd.uniform(0, 60), rnd.uniform(10, 60)]
            )
            way = rnd.uniform(-math.pi, math.pi)
            v = [
                store(speed * math.sin(way)),
                store(rnd.uniform(-1, 1)),
                store(speed * math.cos(way)),
            ]
            e.wf32(data + 0x44, *place)
            e.wf32(data + 0x54, *v)
            e.wf32(state + 0x580, *place)
            e.wf32(state + 0x5D0, *v)
            e.wf32(data + 0xD4, store(speed))
            e.wf32(data + 0xDC, store(rnd.uniform(500, 8000)))
            e.wf32(data + 0x220, rnd.choice([0.0, store(rnd.random()), 1.0]))
            e.wu32(data + 0x80, int(rnd.random() < 0.9))
            e.w(body + 2, bytes([rnd.random() < 0.93]))
            e.w(data + 0x210, bytes([rnd.random() < 0.5]))
            e.w(model + 0x11, bytes([rnd.choice([255, 0, 1, 1, 2, 3, 4])]))
            e.wf32(
                model + 0x34,
                rnd.choice([0.0, 1.0, store(rnd.random())]),
                rnd.choice([0.0, 0.0, 1.0]),
            )
            e.wf32(model + 0x44, store(rnd.uniform(-1, 1)))
            e.wf32(model + 0x80, rnd.choice([0.0, 0.0, 0.5]))
            e.wf32(model + 0x8C, store(rnd.uniform(1000, 8000)))
            e.wf32(model + 0x94, store(rnd.random()))
            i = s.index(data)
            e.w(data + 0x20C, b"\1")
            e.wu32(data + 0x318, s.spoilers[i][0])
            e.wf32(
                s.spoilers[i][1] + 0x24,
                rnd.choice([0.0, 0.5, store(rnd.uniform(0, 0.5))]),
            )
            opacity = rnd.choice([1.0, 1.0, 1.0, 0.5, store(rnd.random())])
            shown = e.ru32(data + 0xC4) + 0x70
            seen = 255 if opacity == 1 else int(opacity * 255)
            e.wu32(
                shown, e.ru32(shown) & 0xFF00FFFE | seen << 16 | (rnd.random() < 0.93)
            )
            opacities[i] = opacity
            e.wf32(
                0x8ECF88 + 0x31C * s.index(data) + 0x2F8,
                rnd.choice([0.0, store(rnd.uniform(0, 0.17))]),
            )
            slot = 0x8ECF88 + 0x31C * max(0, struct.unpack("<b", e.r(body, 1))[0])
            for w in range(4):
                point = points + 0x10C * w
                wheel = e.ru32(point + 0x100)
                e.w(point + 0xFC, bytes([rnd.random() < 0.9]))
                e.wf32(point + 0x98, place[1])
                e.wf32(
                    wheel + 0xC4,
                    store(
                        rnd.choice([0, rnd.uniform(-40, 40), rnd.uniform(-2500, 2500)])
                    ),
                )
                e.wf32(wheel + 0xD4, store(rnd.choice([0, rnd.uniform(0, 1.6)])))
                e.wf32(wheel + 0xD8, store(rnd.choice([0, rnd.uniform(0, 120)])))
                e.wf32(slot + 0x240 + 4 * w, store(rnd.uniform(-0.1, 0.1)))
                e.wf32(slot + 0x270 + 4 * w, store(rnd.uniform(-2500, 2500)))
        for camera in s.cameras:
            at = (
                rnd.choice(s.boxes)
                if s.boxes and rnd.random() < 0.7
                else s.e.rf32(rnd.choice(s.cars)[1] + 0x44, 3)
            )
            e.wf32(camera + 0x44, *(store(x + rnd.uniform(-9, 9)) for x in at))
        s.parts = struct.pack("<8f", *opacities)

    def episode(s, name, ticks):
        e, rnd = s.e, s.rnd
        f = struct.pack
        s.scramble()
        step = [
            store(rnd.uniform(-0.6, 0.6)),
            store(rnd.uniform(-0.05, 0.05)),
            store(rnd.uniform(-0.6, 0.6)),
        ]
        contacts = sorted(
            rnd.randrange(ticks) for _ in range(rnd.choice([0, 3, CONTACTS]))
        )
        rows = []
        for t in contacts:
            at = [store(rnd.uniform(-900, 900)) for _ in range(3)]
            up = [
                store(rnd.uniform(-0.1, 0.1)),
                store(0.99),
                store(rnd.uniform(-0.1, 0.1)),
            ]
            v = [
                store(rnd.uniform(-40, 40)),
                store(rnd.uniform(-2, 2)),
                store(rnd.uniform(-40, 40)),
            ]
            rows.append((t, *at, *up, *v, store(at[1] - 0.4)))
        s.args = f("<I3fI3I", ticks, *step, len(rows), 0, 0, 0) + b"".join(
            f("<I10f", *r) for r in rows
        )
        s.d.state(name + " before", s.rd)
        cells = e.alloc(64)
        dt = e.rf32(0x8E3550)
        for t in range(ticks):
            for car, _ in s.cars:
                s.sim.call(0x517930, eax=car)
                s.sim.call(0x4E06B0, eax=car)
            for r in rows:
                if r[0] == t:
                    for i, v in enumerate((r[1:4], r[4:7], r[7:10], (0.0, r[10], 0.0))):
                        e.wf32(cells + 16 * i, *v, 0.0)
                    s.sim.call(
                        0x46BD50,
                        eax=cells,
                        edx=cells + 16,
                        ebx=cells + 32,
                        ecx=cells + 48,
                        stack=[e.f(dt)],
                    )
            s.sim.call(0x514F60, stack=[e.f(dt)])
            for car, _ in s.cars:
                s.sim.call(0x4DF0D0, eax=car)
            s.sim.call(0x514AC0, stack=[e.f(dt)])
            for _, data in s.cars:
                p, v = e.rf32(data + 0x44, 3), e.rf32(data + 0x54, 3)
                e.wf32(
                    data + 0x44,
                    *(
                        store(Fraction(b) * Fraction(dt) + Fraction(a))
                        for a, b in zip(p, v, strict=True)
                    ),
                )
            for camera in s.cameras:
                p = e.rf32(camera + 0x44, 3)
                e.wf32(
                    camera + 0x44,
                    *(
                        store(Fraction(a) + Fraction(b))
                        for a, b in zip(p, step, strict=True)
                    ),
                )
        s.parts = s.shown()
        s.args = b""
        s.d.state(name + " after", s.rd)


# calls of the game's own tick: entry, the places to which it returns
CALLS = {
    "wheels": (0x517930, [0x4E005E]),
    "flame": (0x4E06B0, [0x4E0660]),
    "off": (0x4DCEE0, [0x4E007F]),
    "update": (0x514F60, [0x49A776]),
    "sparks": (0x46BD50, [0x50429A, 0x508183]),
}


def race(snapshot, out, ticks, every, script, most):
    from trace import script as controls

    s = Scene(snapshot, 0)
    e = s.e
    grid = {
        car: struct.unpack("<b", e.r(e.ru32(data + 0x78), 1))[0] for car, data in s.cars
    }
    now = {"tick": 0, "n": 0, "open": False, "on": False}

    def enter(name):
        def f(e):
            wanted = now["tick"] % every == every - 1 or (
                name == "sparks" and now["n"] < 400
            )
            if not now["on"] or not wanted or now["open"]:
                return
            car = f" {grid[e.reg('eax')]}" if name in ("wheels", "flame", "off") else ""
            if most and (now.get(name, 0) >= most or car not in ("", " 0")):
                return
            if name == "sparks":
                a = [e.rf32(e.reg(r), 3) for r in ("eax", "edx", "ebx", "ecx")]
                s.args = struct.pack("<10f", *a[0], *a[1], *a[2], a[3][1])
            now["n"] += 1
            now["open"] = True
            now[name] = now.get(name, 0) + 1
            s.d.state(f"{now['n']} {name}{car}", s.rd)
            s.args = b""

        return f

    def leave(e):
        if now["open"]:
            now["open"] = False
            s.d.state(f"{now['n']} after", s.rd)

    for name, (entry, back) in CALLS.items():
        e.watch(entry, enter(name))
        for a in back:
            e.watch(a, leave)
    now["on"] = True
    s.d.state("marks", s.rd)
    ctl = controls(script)
    human = [c for c in s.sim.cars() if s.sim._u(c[2] + 0x11C) == 5]
    for i in range(ticks):
        now["tick"] = i
        s.sim.controls(human[0], **ctl(i))
        s.sim.tick()
    print(now["n"], "calls")
    s.d.save(out)


def colours(snapshot, out):
    """0x46faa0 with one group that holds one particle 30 m in front of the camera."""
    s = Scene(snapshot, 5)
    e, rnd = s.e, s.rnd
    group, emitter, particle = e.alloc(0x60), e.alloc(0xB0), e.alloc(0x50)
    camera = e.ru32(0x751884)
    rows = [e.rf32(camera + 16 * i, 3) for i in range(4)]
    place = [rows[3][i] + 30 * rows[2][i] for i in range(3)]
    e.wu32(0x590684, group)
    vectors = []
    while len(vectors) < 600:
        for a, n in ((group, 0x60), (emitter, 0xB0), (particle, 0x50)):
            e.w(a, bytes(n))
        e.wu32(group, emitter, particle)
        e.wf32(group + 8, *place, 1.0, 9.0)
        e.wu32(emitter + 4, 1, emitter)
        start, end = rnd.getrandbits(32), rnd.getrandbits(32)
        curves = [0, rnd.randrange(11), rnd.randrange(11), 0]
        t = store(rnd.choice([rnd.random(), rnd.random(), 0.0, 1.0, 0.2, 0.5]))
        e.wf32(particle, *place, 1.0)
        e.wu32(particle + 0x20, start, end, emitter, 0x30000)
        e.wf32(particle + 0x30, t, 1.0, 1.0, 0.0, 0.5)
        e.w(particle + 0x48, bytes(curves))
        s.sim.call(0x46FAA0)
        if e.ru32(0x5906A8) == 1:  # the invisible ones are left out
            vectors.append(
                [
                    start,
                    end,
                    curves[1],
                    curves[2],
                    struct.unpack("<I", struct.pack("<f", t))[0],
                    e.ru32(e.ru32(0x5906AC) + 0x10),
                ]
            )
    with open(out, "w") as f:
        f.write("[\n" + ",\n".join(json.dumps(v) for v in vectors) + "\n]\n")


def areas(out, tracks):
    """Text: a line TRACK, then lines X Z AREA; X and Z are the bits of f32, AREA counts the lights that name triangles, -1 none."""
    lines = []
    for item in tracks:
        name, snapshot = item.split("=")
        s = Sim(snapshot)
        e, u, rnd = s.e, s.e.ru32, random.Random(name)
        shape = s.call(0x438810, eax=u(0x894DB4)).eax
        groups = u(s.call(0x4387E0, eax=u(0x894DB4)).eax + 0x28)
        lights = [
            u(shape + 0x38) + 0x5C * i for i in range(e.r(shape + 0x17, 1)[0] & 0x3F)
        ]
        lights = [a for a in lights if u(a + 0x58) != 0xFFFFFFFF]
        triangles = []
        for light in lights:
            n, first = e.ru32(groups + 8 * u(light + 0x58), 2)
            triangles += [e.rf32(first + 0x18 * i, 6) for i in range(n)]
        place = e.alloc(64)
        lines.append(name)
        for i in range(2000):
            t = rnd.choice(triangles)
            a, b = sorted((rnd.random(), rnd.random()))
            w = (a, b - a, 1 - b)
            x = sum(k * t[2 * j] for j, k in enumerate(w)) + (i % 2) * rnd.gauss(0, 9)
            z = sum(k * t[2 * j + 1] for j, k in enumerate(w))
            x, z = store(x), store(z)
            e.wf32(place, x, 0.0, z, 1.0)
            light = s.call(0x465550, eax=place).eax
            bits = struct.unpack("<2I", struct.pack("<2f", x, z))
            lines.append(
                f"{bits[0]:x} {bits[1]:x} {lights.index(light) if light else -1}"
            )
    with open(out, "w") as f:
        f.write("\n".join(lines) + "\n")


def main():
    if sys.argv[1] == "areas":
        return areas(sys.argv[2], sys.argv[3:])
    if sys.argv[1] == "race":
        return race(
            sys.argv[2],
            sys.argv[3],
            int(sys.argv[4]),
            int(sys.argv[5]),
            sys.argv[6],
            int(sys.argv[7]) if len(sys.argv) > 7 else 0,
        )
    if sys.argv[1] == "colours":
        return colours(*sys.argv[2:4])
    without = "no_particles" in sys.argv
    snapshot, out, *given = [x for x in sys.argv[1:] if x != "no_particles"]
    given = [int(x) for x in given]
    episodes, seed, first = given + [6, 1, 0][len(given) :]
    s = Scene(snapshot, seed)
    if without:
        s.e.w(PARTICLES, bytes(4))
    s.d.state("marks", s.rd)
    for i in range(first, first + episodes):
        s.episode(str(i), s.rnd.choice([1, 2, 10, 30]))
        print(
            i,
            "free particles",
            s.e.ru32(0x89C4A0),
            "strips",
            s.e.ru32(0x8B09A4),
            flush=True,
        )
    s.d.save(out)


if __name__ == "__main__":
    main()
