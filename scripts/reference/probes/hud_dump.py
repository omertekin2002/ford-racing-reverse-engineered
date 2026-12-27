#!/usr/bin/env python3
"""Test data for the HUD of the Rust rebuild (fr3-ui/tests/hud*.rs): the original's own HUD code on a race snapshot in made-up situations, with every primitive
it hands to Direct3D: the vertices of its quads (0x41ba50), texts, lines, fills, clips, all as the bits of the f32.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY hud_dump.py scenes OUT [--n 200] [--seed 1] [--snap DIR] [--wild: values that no race has]     random states of all modes, cameras, split screen halves and screen sizes; world image OUT.bin, lists OUT.txt
  $PY hud_dump.py queue  OUT [--snap DIR]     countdown, banners, bonus and name lists tick by tick, in both layouts and at several screen sizes
  $PY hud_dump.py vectors OUT                the states of the race behind the scenes of hud_vectors.json: image OUT.bin
  $PY hud_dump.py live   N [NAME ..]       snapshots of races as they are loaded, into artifacts/reference/work/hud/NAME (700 MB each: delete them)
  $PY hud_dump.py race   OUT --race NAME [--ticks 9000]     such a race to a second after its end, with its HUD in every tick: image OUT.bin of the start, OUT.txt
                                           with the controls of the pilot who drives the humans, a digest of every tick's list, and the whole list of some
A list is a line of JSON: {"name":..,"screen":[w,h],"units":..,"map":..,"step":bits,"calls":[..],"prims":[..]}. Prims: p name colour x y x y x y x y (corners) |
t text|font style colour x y scale [x y] (the
fixed point only with a scale) | l width colour x y .. | f x0 y0 x1 y1 colour | r x0 y0 x1 y1 colour (whole pixels) | c x0 y0 x1 y1 | n (clip off).
OUT.txt is packed like the files of the game: u32 length and zlib."""

import argparse
import json
import math
import os
import random
import struct
import sys
import zlib

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hud_draw import pics
from trace import Sim
from world_dump import Dump

H = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(H + "/../../..")

SNAP = R + "/artifacts/reference/work/numeric-oracle/snapA"
WORK = R + "/artifacts/reference/work/hud/"
SCREENS = [(640, 480)] * 6 + [
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1280, 1024),
    (1366, 768),
    (1920, 1080),
    (2560, 1080),
]
CALLBACKS = {
    1: 0x4F4260,
    2: 0x4F4260,
    3: 0x4F2C10,
    4: 0x4F35F0,
    5: 0x4F2620,
    6: 0x4F21B0,
    7: 0x4F3D10,
    8: 0x4F51D0,
    9: 0x4F61F0,
    10: 0x4F57E0,
    11: 0x4F68A0,
    # RACING over a network
    12: 0x4F71C0,
}
FAR = 1e9


def f2u(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def u2f(x):
    return struct.unpack("<f", struct.pack("<I", x & 0xFFFFFFFF))[0]


def game_file(path):
    at = R + "/game"
    for part in path.split("/"):
        at += "/" + next(n for n in os.listdir(at) if n.lower() == part.lower())
    d = open(at, "rb").read()
    try:
        return zlib.decompress(d[4:])
    except zlib.error:
        return d


def sizes(name):
    """picture -> header words of a graphics.pcg of the HUD"""
    d = game_file(f"GRAPHICS/HUD/{name}/graphics.pcg")
    n = struct.unpack_from("<I", d)[0]
    base = (16 + 16 * n + 127) // 128 * 128
    out = {}
    for i in range(n):
        off, s = struct.unpack_from("<I12s", d, 16 + 16 * i)
        out[s.split(b"\0")[0].decode().lower()] = struct.unpack_from(
            "<8I", d, base + off
        )
    return out


class Hud:
    """The original's HUD code; everything it draws is in `prims`, sounds, speech, callbacks and bests in `calls`."""

    def __init__(s, snap=SNAP, alone=True):
        """alone: GO and the end of a list of beaten opponents are only noted"""
        s.alone = alone
        s.sim = Sim(snap)
        s.e = e = s.sim.e
        s.call = e.call
        s.prims, s.calls = [], []
        s.names = {}
        s.textures = {}
        for name in "NUMBERS GENERIC PANEL REV REVM MPH KPH ATTRACT".split():
            for k, h in sizes(name).items():
                s.textures[k] = s.texture(k, h)
        s.lists()
        s.structs = pics()
        s.find()

    def texture(s, name, h):
        """a texture record of the exe with one tile"""
        e = s.e
        t, tile = e.alloc(128), e.alloc(16)
        e.wu32(t, *([0] * 28))
        e.wu32(t + 8, 1, 1, h[2], h[3], h[4], h[5])
        e.wu32(t + 0x20, 1)
        e.wf32(tile, h[4] / h[2], h[5] / h[3])
        e.wu32(t + 0x64, tile)
        s.names[t] = name
        return t

    def lists(s):
        from capstone import CS_ARCH_X86, CS_MODE_32, Cs

        e = s.e
        cs = Cs(CS_ARCH_X86, CS_MODE_32)

        def pop(a):
            for i in cs.disasm(e.r(a, 6000), a):
                if i.mnemonic == "ret":
                    return int(i.op_str or "0", 0)

        def args(n):
            return struct.unpack(f"<{n}I", e.r(e.reg("esp") + 4, 4 * n))

        def string(a, wide=True):
            b, n = bytearray(), 2 if wide else 1
            while (c := e.r(a, n)) != bytes(n):
                b += c
                a += n
            return b.decode("utf-16le" if wide else "latin1")

        def put(*p):
            s.prims.append(p)

        # the switches of Direct3D return at once
        for a in (
            0x4166A0,
            0x4167F0,
            0x415CA0,
            0x415EA0,
            0x415FC0,
            0x415F60,
            0x415F90,
            0x416340,
        ):
            e.w(a, b"\xc2" + struct.pack("<H", pop(a)))
        # quads run through the original's own code up to the vertex buffer
        s.now = None
        e.watch(0x420D90, lambda e: setattr(s, "now", s.names.get(args(13)[11], "?")))

        def vertices(e):
            p, out = e.reg("eax"), []
            while p:
                out += e.ru32(p + 0x10, 2)
                p = e.ru32(p + 0x28)
            assert len(out) == 8
            put("p", s.now, e.reg("edx"), *out)

        e.hook(0x41BA50, vertices, 0)

        def text(e):
            a = args(11)
            assert not a[3]
            colour, font = e.ru32(0x5B1490), e.ru32(0x58C7E4)
            scale = (a[10], a[8], a[9]) if a[7] else ()
            put("t", string(e.reg("eax")), font, a[2], colour, a[0], a[1], *scale)

        e.hook(0x41F140, text, pop(0x41F140))
        e.hook(
            0x418470,
            lambda e: put(
                "r", *(e.reg(x) for x in ("eax", "edx", "ebx", "ecx")), args(1)[0]
            ),
            pop(0x418470),
        )
        e.hook(0x4185D0, lambda e: put("f", *args(5)), pop(0x4185D0))

        def line(e):
            n, p = e.reg("eax"), e.reg("edx")
            rows = [e.ru32(p + 16 * i, 4) for i in range(n)]
            assert all(q[2] == rows[0][2] for q in rows)
            put("l", rows[0][2], e.reg("ebx"), *(v for q in rows for v in q[:2]))

        # in the snapshot the call goes to the plugin, which squeezes the points and jumps to the original
        for a in (0x41A300, 0x79783A40):
            e.hook(a, line, 0)

        def clip(e):
            a = args(4)
            put(*(("n",) if u2f(a[0]) == -u2f(f2u(FAR)) else ("c", *a)))

        e.hook(0x4258E0, clip, 16)
        # loading
        e.hook(0x423A30, lambda e: 1, pop(0x423A30))
        e.hook(
            0x423DB0,
            lambda e: s.textures[
                string(e.reg("ebx"), False).lower().removesuffix(".psd")
            ],
            pop(0x423DB0),
        )
        e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx")), pop(0x40B6E0))

        # what is heard, and what else is called; a race needs what these do
        def note(a, call):
            e.watch(a, lambda e: s.calls.append(call()))

        def silent(a, name):
            e.hook(a, lambda e: s.calls.append([name, e.reg("eax")]), pop(a))

        silent(0x51CE20, "sound")
        silent(0x51D600, "speech")
        silent(0x51D680, "load voice")
        if s.alone:
            e.hook(0x4ECB50, lambda e: s.calls.append(["go", 0]), pop(0x4ECB50))
            e.hook(
                0x4F2700, lambda e: s.calls.append(["new opponents", 0]), pop(0x4F2700)
            )
        for i, a in enumerate((0x4A13E0, 0x4A1440, 0x4A1410)):
            note(a, lambda i=i: ["best", i, args(1)[0]])

    def slot(s, table, entity, message):
        return s.call(
            s.e.ru32(table + s.e.ru32(entity) * 0x68), eax=entity, edx=message
        ).eax

    def find(s):
        e = s.e
        s.gf = e.ru32(0x5917B4)
        s.session = s.call(0x4EB320).eax
        s.director = s.slot(0x8DC9F4, s.session, 5)
        car = s.slot(0x8DC9F8, s.director, 6)
        s.camera_entity = s.slot(0x8DCA00, s.director, 8)
        s.camera = e.ru32(s.camera_entity + 4)
        s.cars = s.sim.cars()
        s.car = e.ru32(car + 4)
        s.entity = car
        s.others = [c for c in s.cars if c[2] != s.car]
        s.entities = [e.ru32(c[1] + 0xC) for c in s.cars]
        s.model = e.ru32(s.car + 0xC0)
        s.body = e.ru32(s.model)
        s.profile = 0x8D9960 + e.ru32(0x8D9830) * 0x1DC

    def load(s, screen, split=False, units=2, track_map=1, flow=None):
        """0x52ae90, 0x52b660 for a screen of that size"""
        e = s.e
        e.wu32(0x5B34A4, *screen)
        e.wu32(0x58CF90, 0)
        e.wu32(s.gf + 0xB90, flow if flow is not None else 3 if split else 1)
        e.wu32(s.profile + 0xF4, units)
        e.wu32(s.profile + 0xE8, track_map)
        e.wu32(0x8FBDEC, 1)
        for a in s.structs:
            e.wu32(a, 0)
        s.call(0x52AE90)
        for a in s.structs:
            assert e.ru32(a) == 0 or e.ru32(a) in s.names, hex(a)
        s.call(0x52B660)
        s.screen, s.units, s.map = screen, units, track_map

    def draw(s, step):
        s.prims, s.calls = [], []
        s.e.wf32(0x73A470, -FAR, -FAR, FAR, FAR)
        s.e.wf32(0x8E3550, step)
        s.call(0x52BCD0, max_insn=0)
        return s.prims

    def row(s, name, step, **more):
        return dict(
            name=name,
            screen=s.screen,
            units=s.units,
            map=s.map,
            step=f2u(step),
            calls=s.calls,
            prims=canonical(s.prims),
            **more,
        )


def save(out, rows, dump=None):
    if dump:
        dump.save(out + ".bin")
    t = "\n".join(json.dumps(r, separators=(",", ":")) for r in rows).encode()
    open(out + ".txt", "wb").write(struct.pack("<I", len(t)) + zlib.compress(t, 9))
    print(len(rows), "lists,", sum(len(r.get("prims", [])) for r in rows), "primitives")


KEEP = [(0x8FA000, 0x3000), (0x595000, 0x400), (0x8E1000, 0xC00), (0x5B34A0, 0x10)]


class Scenes:
    def __init__(s, h, seed, wild=False):
        s.h, s.e, s.g, s.wild = h, h.e, random.Random(seed), wild
        s.dump = Dump(h.sim_dir)
        s.keep = [(a, h.e.r(a, n)) for a, n in s.dump.ranges + KEEP]

    def reset(s):
        for a, d in s.keep:
            s.e.u.mem_write(a, d)

    def time(s, most=200.0):
        g = s.g
        if s.wild and g.random() < 0.3:
            return g.choice([-0.004, 6000.5, 9.999, 3599.996, 12345.67])
        return g.choice(
            [0.0, 0.0, g.uniform(0, most), g.uniform(0, 12), 59.999, g.uniform(0, 9)]
        )

    def mode_block(s, mode, split):
        g, e = s.g, s.e
        cars = g.randint(2, 6)
        car = s.h.entity
        any_car = list(s.h.entities)
        i, t = g.randint, s.time
        humans = 2 if split else 1
        if mode in (1, 2):
            e.wu32(
                0x8E12C0,
                int(mode == 2),
                i(0, 1),
                i(0, 1),
                i(0, 1),
                i(0, 1),
                i(1, 9),
                humans,
                cars,
            )
            e.wf32(0x8E12E0, *(g.choice([g.random(), 0, 0.99]) for _ in "ab"))
        elif mode == 3:
            out = i(0, cars - 1)
            e.wu32(0x8E11D0 + 0x1C, i(0, out), i(0, 1), cars, cars, out)
            e.wu32(0x8E11D0 + 0x40, s.places)
        elif mode == 4:
            e.wu32(0x8E1224, i(-1, 30), i(1, 30), humans, i(0, 6))
            e.wf32(0x8E123C, t())
        elif mode == 5:
            stage = i(1, 3)
            e.wu32(0x8E1110, 0, i(0, 1), stage, 0, 1, 5, 0, 6)
            e.wu32(0x8E1198, *(g.sample([c for c in any_car if c != car], 5)))
        elif mode == 6:
            e.wu32(0x8E108C, 5, i(0, 5))
            e.wf32(0x8E10A0, t(), g.choice([0.0, -0.01, 0.5]), g.uniform(900, 9000))
            e.wf32(0x8E10B0, g.choice([0.0, 4.0, 0.03, g.uniform(0, 4)]))
            e.w(0x8E10BC, b"\0\0")
            e.wu32(0x8E1100, g.choice([c for c in any_car if c != car]), car)
        elif mode == 7:
            e.wu32(0x8E128C, i(1, 9), humans, cars)
            e.wf32(0x8E12A0, g.choice([0.0, 5.0, g.uniform(0, 5), g.uniform(0, 5)]))
            e.wu32(0x8E12B0, i(1, 4))
        elif mode == 8:
            e.wu32(
                0x8E1300,
                i(0, 1),
                i(0, 1),
                i(0, 1),
                i(0, 1),
                0,
                0,
                i(1, 5),
                humans,
                cars,
            )
            e.wf32(
                0x8E1338,
                *(g.choice([0.0, 4.0, g.uniform(0, 4)]) for _ in "ab"),
                t(),
                t(),
            )
            other = g.choice([c for c in any_car if c != car])
            e.wu32(0x8E1354, *g.choice([(car, other), (other, car), (other, other)]))
        elif mode == 9:
            e.wu32(
                0x8E1584,
                g.getrandbits(32),
                0,
                0,
                0,
                humans,
                0,
                i(0, 20),
                i(0, 20),
                i(0, 20),
            )
            e.wf32(0x8E15AC, t())
            s.flying(0x8E1500)
        elif mode == 10:
            e.wu32(0x8E1378, g.choice([0, -1, i(1, 60)]))
            e.wf32(0x8E1390, t())
            s.flying(0x8E13E8)
            s.flying(0x8E1468)
            e.wu32(0x8E14E8, 0, g.getrandbits(32), 0, g.getrandbits(32))
        elif mode == 11:
            e.wu32(0x8E1618, i(1, 9))
            e.wf32(0x8E1620, t(), t(), t())
        return car

    def other_line(s):
        """a line of any number of points for the map, at random or along an ellipse"""
        g, e = s.g, s.e
        track = e.ru32(0x8F9E30)
        most, points = e.ru32(track + 0x94), e.ru32(track)
        n = g.choice([most, g.randint(3, most), g.randint(3, 140), 127, 128, 94, 95])
        n = min(n, most)
        e.wu32(track + 0x94, n)
        e.w(s.h.car + 0x12, struct.pack("<H", g.randrange(n)))
        a, b, rough = g.uniform(20, 2000), g.uniform(20, 2000), g.choice([0, 0.05, 1])
        turn = g.uniform(0, 7)
        for i in range(n):
            t = turn + 6.283 * i / n
            far = 1 + g.uniform(-rough, rough)
            e.wf32(
                points + 16 * i,
                a * far * math.cos(t) - 300,
                0.0,
                b * far * math.sin(t) + 77,
            )

    def beyond(s):
        """values that a race hardly has"""
        g, e, h = s.g, s.e, s.h
        if g.random() < 0.2:
            # the mirror counts as the next active camera: here any other one of the director
            behind = h.slot(0x8DCA00, h.director, 9)
            if behind != h.camera_entity:
                e.wu32(h.camera + 0xAC, 9)
                e.wu32(h.camera + 0x88, behind)
                e.wu32(e.ru32(behind + 4) + 0xAC, g.choice([1, 2, 3, 7, 0xB]))
        if g.random() < 0.5:
            e.wf32(h.car + 0xD4, g.choice([300.0, 700.0, 44.7, 1e-5]))
        if g.random() < 0.5:
            e.wf32(h.model + 0x8C, g.choice([-500.0, 0.0, 30000.0]))
        if g.random() < 0.3:
            e.w(h.model + 0x11, struct.pack("b", g.choice([-2, 7, 10, 100])))
        if g.random() < 0.4:
            e.w(
                h.car + 0x1D8,
                bytes(
                    [
                        g.choice([0, 7, 12, 200]),
                        g.randint(0, 2),
                        g.choice([10, 99, 200]),
                    ]
                ),
            )

    def flying(s, at):
        g = s.g
        for k in range(8):
            s.e.wu32(at + 16 * k, g.randint(0, 1))
            s.e.wf32(at + 16 * k + 4, g.uniform(-0.5, 1), 0.5, 0.0)

    def one(s, n):
        g, e, h = s.g, s.e, s.h
        s.reset()
        mode = n % 12 + 1
        network = mode == 12
        split = g.random() < 0.3 and not network
        kmh = g.random() < 0.4
        special = g.random()
        # the attract demo has another set of pictures
        e.wu32(0x8D9780, int(0.03 < special < 0.06))
        units, track_map = 1 if kmh else 2, int(g.random() < 0.9)
        flow = 6 if network else None
        placed = []
        if s.wild:
            s.other_line()
        h.load(g.choice(SCREENS), split, units, track_map, flow=flow)
        car, model, body = h.car, h.model, h.body
        player = g.randint(0, 1) if split else 0
        e.wu32(e.ru32(h.director + 4) + 0x104, player)
        e.wu32(h.gf + 0x20, 2 if split else 1)
        e.wu32(h.gf + 0x30, 1 if network else mode)
        e.wu32(h.gf + 0xC10, g.choice([3, 3, 3, 6]))
        e.wu32(
            h.camera + 0xAC,
            g.choice([1, 2, 3, 3, 3, 1, 3, 2, 3, 3, 7, 0xA, 0xB, 0xC, 0xF]),
        )
        # the car
        e.wf32(car + 0xD4, g.choice([0.0, g.uniform(0, 90), g.uniform(0, 30)]))
        e.wf32(model + 0x8C, g.uniform(0, 11000))
        e.w(model + 0x11, struct.pack("b", g.randint(-1, 6)))
        e.wf32(car + 0x1E4, g.choice([0.0, 7.0, g.uniform(0, 7), g.uniform(0, 7)]))
        e.w(car + 0x1D8, bytes([g.randint(1, 6), g.randint(0, 2), g.randint(0, 9)]))
        e.wf32(
            car + 0x1E8,
            s.time(),
            g.choice([-1.0 if mode != 11 else 0.0, s.time(), s.time()]),
            s.time(),
        )
        e.wu32(car + 0x11C, g.choice([5, 5, 5, 1]))
        record = e.ru32(car + 0x208)
        e.wf32(
            record + 0x164,
            g.choice(
                [
                    80.0,
                    115.0,
                    134.0,
                    156.0,
                    170.0,
                    196.0,
                    230.0,
                    240.0,
                    g.uniform(60, 250),
                ]
            ),
        )
        e.wf32(
            e.ru32(record + 0x1A8) + 0x30,
            g.choice([4000.0, 5500.0, 6500.0, 7500.0, 8500.0, 10000.0, 6000.0]),
        )
        if g.random() < 0.3:
            e.wf32(car + 0x34, *(-x for x in e.rf32(car + 0x34, 3)))
        # what the counters look at
        e.w(model + 0xFD, bytes([g.choice([0, 2, 2, 1])]))
        e.wu32(body + 0x20, g.choice([1, 1, 1, 0, 3]))
        e.wf32(model + 0x30, g.choice([0.0, 1.0, 0.25]))
        e.wf32(model + 0xE4, g.choice([-3.0, g.uniform(0, 80)]))
        points = e.ru32(body + 0x9C)
        grounded, spinning = g.random() < 0.7, g.random() < 0.5
        for w in range(4):
            e.w(points + 0x10C * w + 0xFC, bytes([int(grounded)]))
            e.w(points + 0x10C * w + 0x108, bytes([2 if spinning else 0]))
        for at, least, most in ((0x10C, 50, 999), (0x12C, 10, 999), (0x11C, 1, 99)):
            v = [
                g.choice([0.0, least, g.uniform(0, 3 * least), g.uniform(0, most)])
                for _ in "rbl"
            ]
            e.wf32(
                model + at,
                *v,
                g.choice([3.0, 0.0, 2.0, g.uniform(0, 3), g.uniform(2, 3)]),
            )
        for c in h.others:
            e.wf32(c[2] + 0x44, e.rf32(c[2] + 0x44) + g.uniform(-300, 300))
            e.wf32(c[2] + 0x4C, e.rf32(c[2] + 0x4C) + g.uniform(-300, 300))
            if g.random() < 0.1:
                e.wu32(c[2] + 0x1F4, -2)
            if g.random() < 0.1:
                o = e.ru32(c[2] + 0xC4) + 0x70
                e.wu32(o, e.ru32(o) & ~1)
        if s.wild:
            s.beyond()
            # changes of the view move the map
            placed = [g.choice([1, 2, 3, 7]) for _ in range(g.randint(0, 6))]
            for group in placed:
                h.call(0x52C420, eax=player, edx=group)
        members = g.randint(1, 6)
        if network:
            e.wu32(car + 0x1F4, g.choice([0, 0, 0, 1]))
        s.mode_block(1 if network else mode, split)
        # the network code has the laps once more
        e.wu32(0x8E176C, e.ru32(0x8E12D4), members)
        # after the end the mode has no callback
        e.wu32(0x8FA760, CALLBACKS[mode])
        message = g.choice([0, 0, 0, 0x32F, 0x330, 0x331, 0x332])
        e.wu32(0x8FA7A0 + 4 * player, message)
        if special < 0.03:
            e.wu32(e.ru32(0x595260) + 0xC, 3)
        step = g.choice([0.0, u2f(0x3C882900), 1 / 60, 0.0332])
        s.dump.state(f"{n} before", e.r)
        h.draw(step)
        row = h.row(
            f"{n}",
            step,
            message=[player, message],
            members=members,
            placed=placed,
            left=list(e.ru32(0x8FA7A0, 2)),
        )
        s.dump.state(f"{n} after", e.r)
        return row


def scenes(a):
    h = Hud(a.snap)
    h.sim_dir = a.snap
    s = Scenes(h, a.seed, a.wild)
    # the list of ELIMINATION: cars by place, behind a pointer
    s.places = h.e.alloc(32)
    h.e.wu32(s.places, *h.entities)
    s.dump.state("start", h.e.r)
    save(a.out, [s.one(n) for n in range(a.n)], s.dump)


def queue(a):
    """Each message alone, then all of them over each other; every tick of a sixtieth is updated and drawn, every fourth one kept."""
    h = Hud(a.snap)
    e = h.e
    keep = [(0x8E3550, e.r(0x8E3550, 4))]
    rows = []

    def text(i):
        return h.call(0x4F9630, eax=i).eax

    cars = e.alloc(64)
    e.wu32(cars, *h.entities)
    two = e.alloc(64)
    e.w(two, "+00:03.21\0".encode("utf-16le"))
    kinds = {
        "countdown": lambda: h.call(0x531670),
        "banner": lambda: h.call(0x531E70, eax=text(0x31B)),
        "banner2": lambda: h.call(0x532090, eax=text(0x314), edx=two),
        "overtake": lambda: h.call(0x531B70, eax=text(0x31C), edx=0x531D30),
        "clean": lambda: h.call(0x531B70, eax=text(0x31D), edx=0x531DD0),
        **{
            f"eliminated {k}": lambda k=k: h.call(0x530CF0, eax=cars, edx=k)
            for k in (1, 2, 4, 6)
        },
        **{
            f"beaten {k}": lambda k=k: h.call(0x5311B0, eax=cars, edx=k)
            for k in (2, 3, 4)
        },
        **{
            f"new {k}": lambda k=k: h.call(0x5314B0, eax=cars, edx=k) for k in (1, 2, 3)
        },
    }
    cases = [(k, (640, 480), 0, 1) for k in kinds]
    cases += [(k, (640, 480), p, 3) for k in ("banner", "eliminated 4") for p in (1, 2)]
    cases += [("banner", (640, 480), 0, m) for m in (6, 8)] + [
        ("banner2", (640, 480), 0, m) for m in (6, 8)
    ]
    cases += [
        (k, z, 0, 1)
        for z in ((1280, 720), (1366, 768), (1024, 768))
        for k in ("banner", "banner2", "beaten 3", "countdown", "overtake")
    ]
    cases += [("all", (640, 480), 0, 1), ("all", (1920, 1080), 0, 1)]
    for kind, screen, half, mode in cases:
        e.wu32(h.gf + 0x30, mode)
        h.load(screen, half > 0)
        h.call(0x52D810, eax=max(half - 1, 0))
        dt = 1 / 60 if kind != "all" else 0.0332
        e.wf32(0x8E3550, dt)
        h.prims, h.calls = [], []
        # there are 80 steps in all
        some = ["countdown", "banner", "overtake", "eliminated 2", "new 2"]
        for k in some if kind == "all" else [kind]:
            kinds[k]()
        i, heard = 0, []
        e.wf32(0x73A470, -FAR, -FAR, FAR, FAR)
        while e.ru32(0x8FBB28) or e.ru32(0x8FBB2C):
            h.prims = []
            h.call(0x52D2A0, eax=1)
            heard += [[i, *c] for c in h.calls]
            h.calls = []
            if i % (4 if kind != "countdown" else 1) == 0:
                rows.append(h.row(kind, dt, tick=i, half=half, mode=mode))
            i += 1
            h.call(0x52D1D0)
            heard += [[i, *c] for c in h.calls]
            h.calls = []
        rows.append(
            dict(name=kind, screen=screen, half=half, mode=mode, ticks=i, heard=heard)
        )
    for at, d in keep:
        e.w(at, d)
    save(a.out, rows)


def canonical(prims):
    """The primitives as fr3-ui/tests/hud.rs writes them: a text without a scale starts at a whole pixel, and its fixed point does not count."""
    out = []
    for p in prims:
        if p[0] != "t":
            out.append(" ".join(map(str, p)))
            continue
        _, text, font, style, colour, x, y, *scale = p
        if not scale:
            x, y, scale = f2u(float(int(u2f(x)))), f2u(float(int(u2f(y)))), [f2u(1.0)]
        if scale[0] == f2u(1.0):
            scale = scale[:1]
        out.append(
            " ".join(map(str, [f"t {text}|{font}", style, colour, x, y, *scale]))
        )
    return out


def digest(lines):
    """FNV-1a, 64 bits"""
    h = 0xCBF29CE484222325
    for b in "\n".join(lines).encode():
        h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def module(name):
    import importlib.util

    spec = importlib.util.spec_from_file_location(name, f"{H}/sim-{name}.py")
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    m.WORK = WORK
    return m


# ovals, so that laps, ends and lists come soon; an ending _split is for two humans
RACES = dict(
    split=dict(
        track="OVAL1F",
        car="COBRA",
        p2="FORD_GT",
        mode="RACING_BOOST",
        laps=1,
        ai=2,
        flow=3,
        difficulty=1,
    ),
    demo=None,
)
SPECIAL = "drafting_win overtake_win raceline relay_split skills_win seconds_win drafting_split seconds_split".split()


def live(a):
    from navigate import Game

    standard, special, core = (
        module("modes_whole").RACES,
        module("modes-special_whole"),
        module("core_races"),
    )
    with Game(int(a.out)) as g:
        g.unlock_all()
        for name in a.names or [*RACES, *(f"modes_{n}" for n in standard), *SPECIAL]:
            if name == "demo":
                core.start(g, dict(demo=True))
            elif name in RACES:
                g.race(**RACES[name])
            elif name.startswith("modes_"):
                g.race(**standard[name[6:]])
            else:
                special.load(g, name)
            print(name, g.snapshot(WORK + name), flush=True)


def race(a):
    snap = WORK + a.race
    h = Hud(snap, alone=False)
    e, s = h.e, h.sim
    # a limit of instructions slows the emulator down for good
    whole = e.call
    s.call = e.call = h.call = lambda *a, **k: whole(*a, **{"max_insn": 0, **k})
    s.index = 13
    d = Dump(snap)
    d.state("loaded", e.r)
    special = module("modes-special_whole")
    mode = e.ru32(h.gf + 0x30)
    s.grid = h.entities
    s.data = [e.ru32(c + 4) for c in s.grid]
    s.tokens = special.tokens(s) if mode == special.SECONDS else []
    demo = e.ru32(0x8D9780)
    targets = [] if demo else special.targets(s, mode)
    pilots = [special.Pilot(s, mode, seed, "win" in a.race) for seed in (1, 2)]
    callback, flow = e.ru32(0x8FA760), e.ru32(h.gf + 0xB90)
    h.load((640, 480), flow == 3, flow=flow)
    e.wu32(0x8FA760, callback)
    rows, seen, last, over = [], set(), {}, 0
    while over < 90 and s.n < a.ticks:
        drives = []
        for i, c in enumerate(s.cars()):
            if e.ru32(c[2] + 0x11C) != 5:
                continue
            driver = s.call(
                e.ru32(0x8DE8D0 + 0x68 * e.ru32(s.grid[i])), eax=s.grid[i], edx=4
            ).eax
            if s.n % 4 == 0 or i not in last:
                now = pilots[e.ru32(e.ru32(driver + 4) + 0x28)].drive(i)
                if last.get(i) != now:
                    drives.append([i, *(f2u(v) for v in now)])
                last[i] = now
            t, b, w, n = last[i]
            s.controls(c, throttle=t, brake=b, steer=w, boost=n)
        h.calls = []
        s.tick()
        heard, dt = h.calls, e.rf32(0x8E3550)
        h.draw(dt)
        lines = canonical(h.prims)
        row = dict(tick=s.n, digest=digest(lines))
        if calls := [c for c in heard + h.calls if c[0] != "load voice"]:
            row["calls"] = calls
        if drives:
            row["drives"] = drives
        # the whole list now and then, and when it has a new kind of part
        kinds = {" ".join(x.split(" ")[:2]) for x in lines if x[0] in "pt"}
        if s.n % a.every == 0 or len(kinds - seen) > 1:
            row["lines"] = lines
        seen |= kinds
        rows.append(row)
        over += e.ru32(h.gf + 0xC10) == 1
    rows.insert(
        0,
        dict(ticks=s.n, targets=targets, units=h.units, map=h.map, parts=sorted(seen)),
    )
    e.wu32(0x5B34A4, 640, 480)
    save(a.out, rows, d)


def vectors(a):
    """The states behind the scenes of hud_vectors.json: hud_scenes.py runs, and before each of its draws the race is dumped."""
    import contextlib
    import io
    import runpy

    import hud_draw

    snap = os.path.realpath(hud_draw.SNAP)
    d, draw = Dump(snap), hud_draw.Hud.draw
    modes = {v: k for k, v in CALLBACKS.items() if k not in (1, 12)}
    names = []

    def dump_and_draw(h, *args, **k):
        caller = sys._getframe(1)
        if caller.f_code.co_name == "show":
            e = h.e
            at = e.ru32(0x5917B4) + 0x30
            was = e.ru32(at)
            # the scenes change the callback of the HUD only
            e.wu32(at, modes[e.ru32(0x8FA760)])
            names.append(caller.f_locals["name"])
            d.state(names[-1], e.r)
            e.wu32(at, was)
        return draw(h, *args, **k)

    hud_draw.Hud.draw = dump_and_draw
    sys.argv[1:] = []
    with contextlib.redirect_stdout(io.StringIO()):
        runpy.run_path(H + "/hud_scenes.py", run_name="__main__")
    d.save(a.out + ".bin")


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("what", choices=["scenes", "queue", "vectors", "live", "race"])
    p.add_argument("out")
    p.add_argument("--snap", default=SNAP)
    p.add_argument("--n", type=int, default=200)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("names", nargs="*")
    p.add_argument("--wild", action="store_true")
    p.add_argument("--race")
    p.add_argument("--ticks", type=int, default=9000)
    p.add_argument("--every", type=int, default=200)
    a = p.parse_args()
    dict(scenes=scenes, queue=queue, vectors=vectors, live=live, race=race)[a.what](a)
