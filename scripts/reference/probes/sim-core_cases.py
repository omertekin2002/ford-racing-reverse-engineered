#!/usr/bin/env python3
"""Makes the test data of fr3-sim's body code (rust/crates/fr3-sim/tests/data/sim-core_*.bin) by calling the original's functions in the emulator.

  ~/.local/share/fr3-tools/venv/bin/python sim-core_cases.py [bodies] [lists] [mass] [db] [create] [rates] [replay] [replay_long] [reuse] [substeps] [place] [settle]        default: all
SNAP = the clean snapshot artifacts/reference/work/numeric-oracle/snapA (JAPBF, COBRA, at GO)."""

import json
import math
import os
import random
import struct
import sys
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
from trace import Sim, script  # noqa: E402
from world_dump import Dump  # noqa: E402

SNAP = os.environ.get("SNAP", R + "/artifacts/reference/work/numeric-oracle/snapA")
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-core_"
SLOT, SLOT_SIZE = 0x8ECF88, 0x31C


def f(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def slot(i):
    return SLOT + SLOT_SIZE * i


def body(e, i):
    return e.ru32(slot(i) + 0x1F0)


def nodes(e, root):
    out, n = [], e.ru32(root + 0x10)
    while n:
        out.append(n + 0x20)
        n = e.ru32(n + 0x10)
    return out


def unit(rng):
    while True:
        v = [rng.uniform(-1, 1) for _ in range(3)]
        n = sum(x * x for x in v) ** 0.5
        if 0.1 < n < 1:
            return [x / n for x in v]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def attitude(e, at, rng):
    """A random orthonormal basis, by the original's own function."""
    fwd = unit(rng)
    r = unit(rng)
    e.wf32(at, *r, 0.0)
    e.wf32(at + 0x10, *cross(fwd, r), 0.0)
    e.wf32(at + 0x20, *fwd, 0.0)
    e.call(0x42A770, eax=at)


def shake(e, i, rng, dt):
    """A random state of the body in slot i, forces included. Its position and its lists stay."""
    b = body(e, i)
    st, car = e.ru32(b + 0x2C), e.r(b + 1, 1)[0] == 5
    n = 5 if car else 1
    v = st + 0xC0 * n + 0x80
    attitude(e, st, rng)
    def q(s):
        return [rng.uniform(-s, s) for _ in range(3)]

    e.wf32(v, *q(4000.0))
    e.wf32(v + 0x10 * n, *q(9000.0))
    e.wf32(v + 0x20 * n, *q(5000.0 if car else 60.0))
    e.wf32(v + 0x50 * n, *q(50.0))
    e.wf32(v + 0x30 * n, *q(4.0))
    points = e.ru32(b + 0x9C)
    if car:
        for w in range(4):
            c = points + 0x10C * w
            wheel = e.ru32(c + 0x100)
            e.wf32(c + 4, rng.uniform(-0.12, 0.02))
            e.w(c + 0xFC, bytes([rng.random() < 0.7]))
            e.wf32(c + 0x74, *unit(rng))
            e.wf32(wheel + 0x12C, rng.uniform(-2.5, 2.5))
            e.wf32(wheel + 0xF0, rng.uniform(-2000, 15000))
            e.wf32(wheel + 0x118, rng.uniform(-6000, 6000))
            e.wf32(wheel + 0x140, rng.uniform(-0.3, 0.3))
            e.wf32(wheel + 0xC4, rng.uniform(0, 900))
    else:
        for w in range(8):
            c = points + 0x10C * w
            e.wf32(c + 0x98, e.rf32(v + 0x40 * n + 4) + rng.uniform(-1.5, 0.2))
            e.w(c + 0x105, bytes([rng.random() < 0.8]))
    e.wf32(0x5948C8, dt)
    e.wf32(0x5948D0, struct.unpack("<f", struct.pack("<f", 1 / dt))[0])


def no_ground(s):
    """Functions of other areas do nothing."""
    for a, pop in ((0x501B50, 4), (0x501E30, 4), (0x5018F0, 4), (0x504FF0, 4), (0x503830, 4)):
        s.e.hook(a, lambda e: None, pop)


def bodies():
    """States "case N before", "case N after": the latches 0x4fd070 and then one substep 0x4ff090 or 0x4ff7d0 with 0x5013e0 of one body."""
    rng = random.Random(1)
    s, d = Sim(SNAP), Dump(SNAP)
    e = s.e
    no_ground(s)
    flow = e.ru32(0x5917B4)
    d.state("start", s.rd)
    cases = [(i % 6, [3, 3, 6, 2][i // 6]) for i in range(24)] + [(6 + i, 3) for i in range(12)]
    for n, (i, race) in enumerate(cases):
        dt = rng.choice([0.0166, 0.0083, 0.02, 0.0166])
        shake(e, i, rng, dt)
        e.wu32(flow + 0xC10, race)
        b = body(e, i)
        if i >= 6:  # an unused prop body: give it the box and the masses of the CUBE record
            s.call(0x501600, eax=b, edx=1)
            e.wf32(b + 0xA0, *(rng.uniform(-1.0, -0.2) for _ in range(3)))
            e.wf32(b + 0xAC, *(rng.uniform(0.2, 1.0) for _ in range(3)))
            p = e.ru32(b + 0x9C)
            box = e.rf32(b + 0xA0, 6)
            for k in range(8):
                e.wf32(p + 0x10C * k, box[3 * (k & 1)], box[1 + 3 * (k >> 2)], box[2 + 3 * (1 - (k >> 1 & 1))], 0.0)
        d.state(f"{n} {i} before", s.rd)
        lists = [e.ru32(e.ru32(0x8ECF40 + 4 * k) + 0x10) for k in range(10)]
        for k in range(10):  # only this body is in a list
            e.wu32(e.ru32(0x8ECF40 + 4 * k) + 0x10, 0)
        own = e.ru32(b - 0x10)
        root = e.ru32(0x8ECF40)
        e.wu32(root + 0x10, b - 0x20)
        e.wu32(b - 0x10, 0)
        entity = e.ru32(b + 0xC)
        if i >= 6:  # 0x4fd070 writes into the prop
            fake = getattr(s, "fake", 0) or e.alloc(0x200)
            s.fake = fake
            e.wu32(fake + 4, fake + 0x20)
            e.wu32(b + 0xC, fake)
        s.call(0x4FD070, eax=n & 1)
        s.call(0x4FF090 if i < 6 else 0x4FF7D0, eax=b, stack=[f(dt)])
        if i >= 6:
            x = s.call(0x5013E0, eax=b).st0
            e.wu32(b + 0x18, chop(x))
        e.wu32(b + 0xC, entity)
        e.wu32(b - 0x10, own)
        for k in range(10):
            e.wu32(e.ru32(0x8ECF40 + 4 * k) + 0x10, lists[k])
        d.state(f"{n} {i} after", s.rd)
    d.save(DATA + "bodies.bin")


def chop(x):
    y = f(x)
    return y - 1 if abs(struct.unpack("<f", struct.pack("<I", y))[0]) > abs(x) else y


def lists():
    """The upkeep of 0x4fd5e0 alone (re-filing 0x501580, guard 0x4fcb90), 40 times in a row, with random lap fractions and now and then a bad number;
    "N before" and "N after". The order of the walls and pairs of each substep goes to the text file."""
    rng = random.Random(2)
    s, d = Sim(SNAP), Dump(SNAP)
    e = s.e
    order = []
    def index(b):
        return e.r(b, 1)[0]


    def pair(e):
        root, node = e.reg("edx"), e.reg("ebx")
        n = e.ru32((node if node else root) + 0x10)
        while n:
            order.append(f"{index(e.reg('eax'))}-{index(n + 0x20)}")
            n = e.ru32(n + 0x10)

    for a in (0x5018F0, 0x4FF090, 0x4FF7D0):
        e.hook(a, lambda e: None, 4)
    e.hook(0x503830, pair, 4)
    e.hook(0x504FF0, lambda e: order.append(f"{index(e.reg('eax'))}w"), 4)
    e.hook(0x4FDBF0, lambda e: None)
    e.hook(0x5013E0, lambda e: None)
    for i in range(6, 12):
        s.call(0x501600, eax=body(e, i), edx=1)
    d.state("start", s.rd)
    text = []
    for n in range(40):
        for i in range(12):
            if rng.random() < 0.4:
                e.wf32(slot(i) + 0x228, rng.choice([rng.uniform(-1.05, 1.05), 0.15, 0.95, 1.0]))
        if n % 8 == 7:
            i = rng.randrange(12)
            b = body(e, i)
            m = 5 if i < 6 else 1
            v = e.ru32(b + 0x2C) + 0xC0 * m + 0x80
            at = v + 0x10 * m * rng.choice([3, 4, 5]) + 4 * rng.randrange(3)
            e.wf32(at, rng.choice([float("nan"), 1e6, -1e6, float("inf")]))
        d.state(f"{n} before", s.rd)
        order.clear()
        s.call(0x4FD5E0, eax=n & 1, edx=1)
        text.append(" ".join(order))
        d.state(f"{n} after", s.rd)
    d.save(DATA + "lists.bin")
    open(DATA + "order.txt", "w").write("\n".join(text) + "\n")


def image(path, states):
    """An image file from {name: [(address, bytes)]}."""
    import zlib

    out = b"FR3MEM1\0" + struct.pack("<I", len(states))
    for name, seg in states.items():
        out += struct.pack("<I", len(name)) + name.encode() + struct.pack("<I", len(seg))
        out += b"".join(struct.pack("<II", a, len(x)) + x for a, x in seg)
    open(path, "wb").write(struct.pack("<I", len(out)) + zlib.compress(out, 9))
    print(path, os.path.getsize(path), "bytes")


LISTS = dict(bodies=0x594C78, brakes=0x594C8C, cars=0x594C90, controls=0x594CBC, engines=0x594CE0, gearboxes=0x594D3C, materials=0x594D40, tyres=0x594D44, setups=0x595114)


def db():
    """All vehicle databases as the running game holds them, in one state."""
    e = Sim(SNAP).e
    seg = [(0x594C00, e.r(0x594C00, 0x600)), (0x8F9574, e.r(0x8F9574, 45 * 0x24))]
    for name, at in LISTS.items():
        root = e.ru32(at)
        size, count = e.ru32(root, 2)
        seg.append((root, e.r(root, 0x20)))
        found = nodes(e, root)
        assert len(found) == count, (name, count)
        for a in found:
            seg.append((a - 0x20, e.r(a - 0x20, size + 0x20)))
            chains = dict(bodies=((0x20, 0x18, 0x1C), (0x24, 0x78, 0x7C), (0x28, 0x14, 0x18))).get(name, ())
            for head, link, n in chains:
                p = e.ru32(a + head)
                while p:
                    seg.append((p, e.r(p, n)))
                    p = e.ru32(p + link)
            if name == "tyres":
                for off, n in ((0x44, 0x18C), (0x48, 0x348), (0x4C, 0x28), (0x50, 0x28)):
                    if e.ru32(a + off):
                        seg.append((e.ru32(a + off), e.r(e.ru32(a + off), n)))
    image(DATA + "db.bin", {"db": seg})


def mass():
    """0x500b60 for the body and the setup of every car: per car mass, 1/mass, cg, the rows of the inertia tensor and of its inverse."""
    s = Sim(SNAP)
    e = s.e
    b, sl = body(e, 0), slot(0)
    st = e.ru32(b + 0x2C)
    out = b""
    for car in nodes(e, e.ru32(LISTS["cars"])):
        record, setup = e.ru32(car + 0x194), e.ru32(car + 0x19C)
        e.wu32(sl + 0x294, setup)
        e.wu32(sl + 0x2A0, record)
        chain = s.call(0x51E7C0, eax=record).eax
        s.call(0x500B60, eax=b, edx=chain, ebx=e.ru32(b + 0xC))
        out += e.r(b + 0x10, 8) + e.r(b + 0x3C, 12)
        for m in (0x280, 0x2C0):
            out += b"".join(e.r(st + m + 0x10 * i, 12) for i in range(3))
    open(DATA + "mass.bin", "wb").write(out)
    print(len(out) // 92, "cars")


def create():
    """The bodies of the six cars made again from their entities, far from the track (no ground): 0x4fd860, 0x4f9fe0. States "before", "after"."""

    def make(s, seen):
        e = s.e
        cars = [e.ru32(body(e, i) + 0xC) for i in range(6)]
        for i, entity in enumerate(cars):
            data = e.ru32(entity + 4)
            e.wf32(data + 0x44, 90000.0 + i, 3.0, 90000.0)
            s.call(0x501600, eax=body(e, i), edx=0)
        for i in range(6):  # their old bodies are gone
            b = body(e, i)
            s.call(0x42F010, eax=b - 0x20)
        seen("before")
        for i, entity in enumerate(cars):
            data = e.ru32(entity + 4)
            s.call(0x4FD860, eax=entity, edx=i)
            record = e.ru32(e.ru32(data + 0x208) + 0x194)
            s.call(0x4F9FE0, eax=0, edx=entity, ebx=5, ecx=i, stack=[e.ru32(data + 0xC8), 4, e.ru32(record + 0x70)])
        seen("after")

    s = Sim(SNAP)
    found = []

    def note(name):
        if name == "after":
            for i in range(6):
                b = body(s.e, i)
                found.append((b - 0x20, 0xDC))
                found.append((s.e.ru32(b + 0x2C), 0x670))
                p = s.e.ru32(b + 0x9C)
                found.append((p, 14 * 0x10C))
                for k in range(14):
                    found.append((s.e.ru32(p + 0x10C * k + 0xF8), 0x38))
                for k in range(4):
                    found.append((s.e.ru32(p + 0x10C * k + 0x100), 0x158))

    make(s, note)
    s, d = Sim(SNAP), Dump(SNAP, extra=found)
    make(s, lambda name: d.state(name, s.rd))
    d.save(DATA + "create.bin")


def reuse():
    """0x4fb3d0 for a pool body that already moves: eight props (entity type 10) with random poses and scales, far from the track, on one body after the
    other, some twice. The box is that of a car's model. States "N SLOT RECORD before" and "N SLOT RECORD after"; the prop's data are extra memory at 0xe0000020."""
    rng = random.Random(5)
    s = Sim(SNAP)
    e = s.e
    model = e.ru32(slot(1) + 0x220)
    entity = e.alloc(0x200)
    data = entity + 0x20
    e.wu32(entity, 10, data)
    records = nodes(e, e.ru32(LISTS["bodies"]))
    names = {e.r(a + 1, 20).split(b"\0")[0].decode(): a for a in records}
    metal = e.ru32(slot(0) + 0x2AC)
    chosen = ["CUBE", "TEST_TOWER_TOP", "CYLINDER", "FENCE_PANEL"]
    extra = [(data, 0x130)]
    for name in chosen:
        a = names[name]
        extra.append((a, 0x78))
        for head, link, n in ((0x20, 0x18, 0x1C), (0x28, 0x14, 0x18)):
            p = e.ru32(a + head)
            while p:
                extra.append((p, n))
                p = e.ru32(p + link)
    d = Dump(SNAP, extra=extra)
    d.state("start", s.rd)
    print("prop data at", hex(data))
    for n in range(8):
        i = 6 + n % 5
        b, sl = body(e, i), slot(i)
        shake(e, i, rng, 0.0166)
        attitude(e, data + 0x14, rng)
        e.wf32(data + 0x44, 90000.0 + n, rng.uniform(-5, 5), 90000.0, 1.0)
        e.wf32(data + 0x64, rng.uniform(-1, 2), rng.random())
        e.wu32(data + 0x10, rng.randrange(300) << 16)
        e.wf32(data + 0xBC, *(rng.uniform(0.1, 2) for _ in range(4)))
        record = names[chosen[n % 4]]
        e.wu32(data + 0x124, record)
        e.wu32(sl + 0x220, model)
        e.wu32(sl + 0x2A0, record)
        e.wu32(sl + 0x2AC, metal)
        e.wu32(sl + 0x2C0, 0 if n == 3 else e.ru32(record + 0x20))
        e.wu32(sl + 0x2C4, e.ru32(record + 0x28))
        d.state(f"{n} {i} {chosen[n % 4]} before", s.rd)
        s.call(0x4FB3D0, eax=b, edx=entity, ebx=model, ecx=2, stack=[0])
        d.state(f"{n} {i} {chosen[n % 4]} after", s.rd)
    d.save(DATA + "reuse.bin")


def substeps():
    """Whole substeps of all bodies, 0x4fd070(k) and 0x4fd5e0(k), in a race on JAPBF: "N K before" and "N K after". Cars are put beside, behind and into each other
    and against the walls between the cases. "settle 0", "settle 10", "settle 150": the cars 0.3 m above the road in race state 2, so many substeps
    of 1/50 s without the car model (0x4f9eb0)."""
    rng = random.Random(6)
    s, d = Sim(SNAP), Dump(SNAP)
    e = s.e
    control = script("0:t=1,40:s=0.4,80:s=-0.4,120:s=0")
    human = [c for c in s.cars() if s._u(c[2] + 0x11C) == 5][0]
    d.state("start", s.rd)
    for n in range(8):
        if n < 1:
            for _ in range(20):
                s.controls(human, **control(s.n))
                s.tick()
        else:  # crowd them, then only bodies and car models: the effects would fill the file
            u, lateral = rng.uniform(0.05, 0.9), rng.choice([0, 4, 8, -9, -11, 10])
            for i, c in enumerate(s.cars()):
                s.place(c, u + 0.0009 * (i // 2) * rng.uniform(0.8, 1.1), lateral + (i % 2) * rng.uniform(1.0, 1.9), rng.uniform(10, 45))
            for _ in range(rng.choice([0, 0, 1, 2, 6, 12])):
                for call in (0x4FD070, 0x4FD5E0, 0x50C910):
                    s.call(call, eax=0, edx=1)
        for k in (0, 1)[: 1 + (n % 3 == 0)]:
            d.state(f"{n} {k} before", s.rd)
            s.call(0x4FD070, eax=k)
            s.call(0x4FD5E0, eax=k, edx=2)
            d.state(f"{n} {k} after", s.rd)
            print(n, k, "wall, car, body on ground:", *((e.ru32(slot(i) + 0x2D0), e.ru32(slot(i) + 0x2D4), e.ru32(slot(i) + 0x2D8)) for i in range(6)))
    for i in range(6):
        y = e.ru32(body(e, i) + 0x2C) + 0x584
        e.wf32(y, e.rf32(y) + 0.3)
    e.wu32(e.ru32(0x5917B4) + 0xC10, 2)
    s.call(0x4F9140, stack=[f(1 / 30)])
    s.call(0x5016C0, stack=[f(0.02)])
    d.state("settle 0", s.rd)
    for n in range(1, 151):
        s.call(0x4FD070, eax=0)
        s.call(0x4FD5E0, eax=0, edx=1)
        if n in (10, 150):
            d.state(f"settle {n}", s.rd)
    d.save(DATA + "substeps.bin")


def place():
    """0x50b1f0 without a velocity: cars in motion put elsewhere on the track, some without a direction. "N CAR before", "N CAR after"; the arguments are at
    0xe0000020: laps, lateral, direction (x, y, z), 1 when there is one."""
    rng = random.Random(7)
    s = Sim(SNAP)
    e = s.e
    a = e.alloc(0x200) + 0x20
    d = Dump(SNAP, extra=[(a, 0x20)])
    d.state("start", s.rd)
    for n in range(10):
        i = n % 6
        c = [c for c in s.cars() if e.r(e.ru32(c[0]), 1)[0] == i][0]
        shake(e, i, rng, 0.0166)
        laps, lateral = rng.uniform(-0.5, 2.5), rng.uniform(-6, 6)
        look = rng.random() * 6.28
        way = [math.sin(look), 0.0, math.cos(look), 0.0]
        given = n % 3 != 2
        e.wf32(a, laps, lateral, *way[:3], float(given))
        e.wf32(a + 0x30, *way)
        d.state(f"{n} {i} before", s.rd)
        s.call(0x50B1F0, eax=c[0], stack=[f(laps), f(lateral), a + 0x30 if given else 0, 0])
        d.state(f"{n} {i} after", s.rd)
    d.save(DATA + "place.bin")


def settle():
    """0x4f9eb0 as a race start calls it: the six cars put on the grid (0x50b1f0), race state 2, then 150 substeps with the car model. "before", "after"."""
    s = Sim(SNAP)
    e = s.e
    d = Dump(SNAP)
    for i, c in enumerate(s.cars()):
        s.place(c, -0.004 - 0.0023 * i, 2.5 if i % 2 else -2.5)
    e.wu32(e.ru32(0x5917B4) + 0xC10, 2)
    d.state("before", s.rd)
    s.call(0x4F9EB0, max_insn=0)
    d.state("after", s.rd)
    d.save(DATA + "settle.bin")


def rates():
    """0x4f8f90 for 300 frame times and the refresh rates 0 -1 59 60 75 85 100 120 144 165 240: bits of the time, rows."""
    rng = random.Random(3)
    s = Sim(SNAP)
    out = []
    table = [s.e.rf32(0x592C18 + 16 * i + 8) for i in range(1, 35)]
    times = [0.0, 1e-4, 1.0, 5.0] + table + [t * rng.uniform(0.97, 1.03) for t in table for _ in range(4)]
    times += [10 ** rng.uniform(-4, 0.2) for _ in range(300 - len(times))]
    for t in times:
        row = []
        for hz in (0, -1, 59, 60, 75, 85, 100, 120, 144, 165, 240):
            s.e.wu32(0x5B3488, hz & 0xFFFFFFFF)
            row.append(s.call(0x4F8F90, stack=[f(t)]).eax)
        out.append(f"{f(t):08x} " + " ".join(map(str, row)))
    open(DATA + "rates.txt", "w").write("\n".join(out) + "\n")


def replay():
    """A recorded race of 420 ticks with changing controls and frame-table rows, then its replay: what 0x514260 got and gave, the bits, and what 0x5143b0
    reads back. The values of the model are written at the entry of 0x514260, so that every pedal position occurs."""
    rng = random.Random(4)
    s = Sim(SNAP)
    e = s.e
    model = e.ru32(e.ru32(0x594AF0) + 0x10) + 0x20
    while e.r(e.ru32(model), 1)[0] != 0:
        model = e.ru32(model - 0x10) + 0x20
    obj = e.ru32(0x595260)
    s.call(0x524150)
    s.call(0x524340)
    def state():
        return [e.r(model + 0xD, 1)[0], e.r(model + 0xE, 1)[0], e.r(model + 0x13, 1)[0], *(f"{e.ru32(model + a):08x}" for a in (0x30, 0x34, 0x44))]

    ticks, v = [], [0.0, 0.0, 0.0]
    word, row = 1, e.ru32(0x592C10)
    start = row
    for _ in range(420):
        if rng.random() < 0.15:
            word = 1 | rng.choice([0, 8, 0x10, 0x28, 0x48, 0x80, 0x102, 0x4, 0x408, 0x808, 0x200])
        if rng.random() < 0.3:
            v[rng.randrange(3)] = rng.choice([0.0, 1.0, rng.random()])
            v[2] *= rng.choice([1, 1, -1])
        if rng.random() < 0.05:
            row = rng.choice([1, 13, 14, 23, 34])
        e.wu32(0x592C10, row)
        s.call(0x4F92A0)
        e.wu32(model + 4, word)
        s.call(0x5143B0, eax=model)
        e.wf32(model + 0x30, v[0])
        e.wf32(model + 0x34, v[1])
        e.wf32(model + 0x44, v[2])
        given = [f"{f(x):08x}" for x in v]
        s.call(0x514260, eax=model)
        ticks.append(dict(row=row, input=word, given=given, out=state()))
    s.call(0x524450)
    n = e.ru32(obj + 0x480) - (obj + 0x484) + 1
    out = dict(start=start, ticks=ticks, entries=e.ru32(obj + 0x468), data=e.r(obj + 0x484, n).hex(), played=[])
    s.call(0x524150)
    s.call(0x5245A0)
    e.w(model + 0xD, bytes(2))  # as at the start of a race
    e.w(model + 0x13, bytes(1))
    out["first_row"] = e.ru32(0x592C10)
    for _ in range(425):
        s.call(0x4F92A0)
        s.call(0x5143B0, eax=model)
        out["played"].append([e.ru32(0x592C10), e.ru32(obj + 0x10), *state()[:3], *(f"{e.ru32(model + a):08x}" for a in (0x28, 0x2C, 0x44)), *e.ru32(obj + 8, 2)])
    json.dump(out, open(DATA + "replay.json", "w"), separators=(",", ":"))
    print(out["entries"], "entries,", n, "bytes", out["played"][-3:])


def replay_long():
    """A recording that does not fit into its 0x20000 bytes, and its replay, as numbers: the controls come from a generator that the test has too."""
    from native import Native

    s = Native(SNAP)
    e = s.e
    model = e.ru32(e.ru32(0x594AF0) + 0x10) + 0x20
    while e.r(e.ru32(model), 1)[0] != 0:
        model = e.ru32(model - 0x10) + 0x20
    obj = e.ru32(0x595260)
    x = 1

    def dice(n):
        nonlocal x
        x = (x * 1103515245 + 12345) & 0x7FFFFFFF
        return (x >> 12) % n

    out = []
    for ticks in (30000, 80000):  # one that fits and one that does not
        s.call(0x524150)
        s.call(0x524340)
        word, v = 1, [0, 0, 0]
        for _ in range(ticks):
            if dice(8) == 0:
                word = 1 | [0, 8, 0x10, 0x28, 0x48, 0x80, 0x102, 0x4, 0x408, 0x808, 0x200][dice(11)]
            v[dice(3)] = dice(256)
            if dice(20) == 0:
                e.wu32(0x592C10, [1, 13, 14, 23, 34][dice(5)])
            s.call(0x4F92A0)
            e.wu32(model + 4, word)
            s.call(0x5143B0, eax=model)
            e.wu32(model + 0x30, f(v[0] / 256))
            e.wu32(model + 0x34, f(v[1] / 256))
            e.wu32(model + 0x44, f(v[2] / 128 - 1))
            s.call(0x514260, eax=model)
        s.call(0x524450)
        n = min(e.ru32(obj + 0x480) - (obj + 0x484) + 1, 0x20000)
        case = dict(ticks=ticks, entries=e.ru32(obj + 0x468), size=n, data=zlib.crc32(e.r(obj + 0x484, n)))
        s.call(0x524150)
        s.call(0x5245A0)
        e.w(model + 0xD, bytes(2))
        e.w(model + 0x13, bytes(1))
        e.wu32(obj + 0x10, 1)
        played, crc = 0, 0
        while e.ru32(obj + 8) == 1:
            s.call(0x4F92A0)
            s.call(0x5143B0, eax=model)
            row = e.ru32(0x592C10), e.ru32(obj + 0x10), *(e.r(model + a, 1)[0] for a in (0xD, 0xE, 0x13)), e.ru32(obj + 8), e.ru32(obj + 0xC)
            crc = zlib.crc32(struct.pack("<7I", *row), crc)
            played += 1
        out.append(dict(case, played=played, crc=crc, last=row))
        print(out[-1])
    json.dump(out, open(DATA + "replay_long.json", "w"))


def main():
    todo = sys.argv[1:] or ["bodies", "lists", "mass", "db", "create", "rates", "replay", "replay_long", "reuse", "substeps", "place", "settle"]
    for t in todo:
        globals()[t]()


if __name__ == "__main__":
    main()
