#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/multiplayer.rs: cars of other computers and the rules of a network race, by the original's code in a running race.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY multiplayer_cars.py SNAPSHOT OUT.bin [EPISODES] [SEED]
SNAPSHOT: a race at GO. The cars of the AI become cars of other computers (0x4928c0), get reports (0x4dee80) made by 0x4ded30 from where they were some ticks before or
after, partly with other numbers in them, and are updated (0x4dfe50); they go silent, pause and come back (0x4e0c00, 0x4e0c50); 0x4de110 makes them transparent. Then
laps and ticks of the race rules (0x4f6af0, 0x4f6a00, 0x4f6aa0) for host and client with members of all kinds.
States "N WHAT CAR before" and "N WHAT CAR after". Extra memory: BLOCK (arguments and results, see the Rust test), the render objects of the cars, 0x8e1640..0x8e1794."""

import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from trace import Sim
from world_dump import Dump

CONTROL, FINISH = 0x11C, 0x1F4


class Cars:
    def __init__(s, snapshot, seed):
        s.sim = Sim(snapshot)
        s.e = e = s.sim.e
        s.rnd = random.Random(seed)
        s.block = e.alloc(0x400)
        assert s.block == e.base, hex(s.block)
        s.item, s.old, s.new = s.block, s.block + 0x40, s.block + 0x80
        s.packed, s.said, s.status = s.block + 0xC0, s.block + 0x100, s.block + 0x200
        s.members = [e.alloc(0x5C) for _ in range(6)]
        s.machines = [e.alloc(0x2D4) for _ in range(6)]
        s.session = e.alloc(0x2C0)
        u = e.ru32
        s.list = []
        a = u(u(u(0x8DB740 + 12) + 4))
        while a:
            s.list.append((a, u(a + 4)))
            a = u(u(a + 4) + 4)
        extra = [(s.block, 0x400), (0x8E1640, 0x154)]
        extra += [(u(d + 0xC4), 0x80) for _, d in s.list]
        s.dump = Dump(snapshot, extra=extra)
        s.gf = u(0x5917B4)
        e.hook(0x4924A0, s.say, 4)
        e.hook(0x493030, s.say_end)
        e.hook(0x4BE080, lambda e: None)
        s.kept = {}
        s.n = 0

    def f(s, a):
        return s.e.rf32(a)

    def say(s, e):
        """what the rules send: type, member, length, data"""
        n = e.ru32(e.reg("esp") + 4)
        at = s.said + 4 + 0x60 * s.count
        s.count += 1
        e.wu32(s.said, s.count)
        e.wu32(at, e.reg("edx"), e.reg("ebx"), n)
        if n:
            e.w(at + 12, e.r(e.reg("ecx"), n))

    def say_end(s, e):
        at = s.said + 4 + 0x60 * s.count
        s.count += 1
        e.wu32(s.said, s.count)
        e.wu32(at, 15, e.ru32(e.reg("eax") + 0x104), 0)

    def ticks(s, n):
        for _ in range(n):
            for f in s.e.ru32(0x8E17A0, 15):
                s.e.w(f + 8, b"\0")
            own = next(c for c in s.sim.cars() if s.sim._u(c[2] + CONTROL) in (5, 1))
            if s.e.ru32(own[2] + CONTROL) == 5:
                s.sim.controls(own, throttle=1.0)
            s.sim.tick()
            for c in s.list:
                if s.e.ru32(c[1] + CONTROL) != 3:  # 0x4df0d0, when the tick is drawn
                    s.e.w(s.e.ru32(c[1] + 0xC4) + 0x10, s.e.r(c[1] + 0x14, 64))
                s.kept.setdefault(c[0], []).append(s.report(c))
                s.kept[c[0]] = s.kept[c[0]][-60:]

    def report(s, car):
        s.e.wu32(s.packed + 0x34, s.packed)
        s.e.wu32(s.packed + 0x34 + 0x28, car[0])
        s.e.call(0x4DED30, eax=s.packed + 0x34)
        return s.e.r(s.packed, 44)

    def around(s, what, car, fn):
        i = s.grid(car)
        faders = s.e.ru32(0x8E17A0, 15)
        if (
            sum(s.e.r(f + 8, 1)[0] for f in faders) > 8
        ):  # without a free one the original crashes
            for f in faders:
                s.e.w(f + 8, b"\0")
        s.count = 0
        s.e.w(s.said, bytes(0x100))
        for _, d in s.list:  # no dust and smoke: other tests have them
            s.e.wu32(d + 0x80, 0)
        s.dump.state(f"{s.n} {what} {i} before", s.sim.rd)
        fn()
        s.dump.state(f"{s.n} {what} {i} after", s.sim.rd)
        s.n += 1

    def grid(s, car):
        body = s.e.ru32(s.e.ru32(car[1] + 0xC0))
        return struct.unpack("b", s.e.r(body, 1))[0]

    def receive(s, car):
        r, e = s.rnd, s.e
        reports = s.kept[car[0]]
        old, new = (bytearray(r.choice(reports[-20:])) for _ in range(2))
        for b in (old, new):
            if r.random() < 0.4:  # pedals and gear
                b[0x28:0x2C] = bytes(r.randrange(256) for _ in range(4))
                b[0x2A] = r.choice([255, 0, 1, 2, 3, 4, 5])
            if r.random() < 0.2:  # directions and lengths of all kinds
                struct.pack_into(
                    "<4I3H",
                    b,
                    0,
                    *(r.randrange(1 << 32) for _ in range(4)),
                    *(r.randrange(1 << 16) for _ in range(3)),
                )
        if r.random() < 0.3:
            struct.pack_into(
                "<3f",
                new,
                0x18,
                *(x + r.uniform(-3, 3) for x in struct.unpack_from("<3f", new, 0x18)),
            )
        e.w(s.old, bytes(old))
        e.w(s.new, bytes(new))
        t = r.uniform(0, 300)
        e.w(s.item, bytes(0x40))
        e.wu32(s.item + 0x10, s.old, s.new)
        e.wf32(s.item + 0x1C, t, t + r.choice([0.0, 0.1328, 0.15, 0.3, 2.5, -0.1]))
        e.wu32(s.item + 0x28, car[0])
        s.around("receive", car, lambda: e.call(0x4DEE80, eax=s.item))

    def cars(s, episodes):
        r, e = s.rnd, s.e
        own = next(c for c in s.list if e.ru32(c[1] + CONTROL) == 5)
        others = [c for c in s.list if c is not own]
        s.ticks(60)
        for c in others:
            s.around("off", c, lambda c=c: e.call(0x4928C0, eax=c[0], edx=0))
        for c in others[:4]:
            s.around("on", c, lambda c=c: e.call(0x4928C0, eax=c[0], edx=1))
        for _ in range(episodes):
            c = r.choice(others[:4])
            x = r.random()
            if x < 0.35:
                s.receive(c)
            elif x < 0.65:
                if r.random() < 0.1:
                    e.wf32(c[1] + 0x128, r.choice([1.999, 1.9999, 2.0]))
                if r.random() < 0.1:
                    e.wf32(c[1] + 0x1A8, *(r.uniform(-0.1, 0.1) for _ in range(3)))
                s.around("update", c, lambda c=c: e.call(0x4DFE50, eax=c[0]))
            elif x < 0.7:
                s.around("fade_out", c, lambda c=c: e.call(0x4E0C00, eax=c[0]))
                e.wf32(c[1] + 0x128, 2.0)
            elif x < 0.75:
                s.around("fade_in", c, lambda c=c: e.call(0x4E0C50, eax=c[0]))
            elif x < 0.8:
                # collisions off
                e.wu32(0x59133C, s.session)
                s.around("opacity", c, lambda: e.call(0x4DE110))
                e.wu32(0x59133C, 0)
            elif x < 0.9:
                car = r.choice([own, c])
                s.around("pack", car, lambda car=car: s.report(car))
            else:
                s.ticks(r.choice([1, 1, 3, 10]))

    def rules(s, episodes):
        r, e, u = s.rnd, s.e, s.e.ru32
        own = next(c for c in s.list if u(c[1] + CONTROL) == 5)
        for _ in range(episodes):
            e.save()
            host = r.random() < 0.6
            n = r.randint(2, 6)
            mine = r.randrange(n) if not host else 0
            ids = list(range(n))
            r.shuffle(ids)
            statuses = [r.choice([2, 2, 2, 5, 3]) for _ in ids]
            statuses[ids.index(mine)] = r.choice([2, 2, 2, 2, 5])
            for i, k in enumerate(ids):
                m, c = s.members[i], s.machines[i]
                e.w(m, bytes(0x5C))
                e.wu32(m + 0x10, statuses[i])
                e.wu32(m + 0xC, c)
                e.wu32(m + 0x54, s.members[i + 1] if i + 1 < n else 0)
                e.wu32(c + 0x104, k)
            e.wu32(0x591368, s.members[0])
            e.wu32(0x591364, s.members[ids.index(mine)])
            e.wu32(0x59135C, n)
            e.wu32(0x591358, 1 if host else 2)
            e.wu32(s.status, n, mine, 1 if host else 2, *statuses)
            # 0x8e1640: the table; 0x8e1760: the block
            order = ids[:]
            r.shuffle(order)
            e.w(0x8E1640, bytes(0x154))
            e.wu32(0x5924E8, n)
            for i, k in enumerate(order):
                time = r.choice([0.0, 0.0, 100.0, 100.0, r.uniform(90, 110)])
                e.wu32(0x8E1660 + 0x30 * i, k, 0xFFFFFFFF, r.randrange(1, 7))
                e.wf32(0x8E166C + 0x30 * i, time)
            laps = u(s.gf + 0x10)
            winner = r.choice([0xFFFFFFFF, *range(n)])
            e.wu32(0x8E1760, 0, 0, winner, laps, n)
            left = r.choice([0.0, 90.0, 0.01, 0.0166, 45.5])
            e.wf32(0x8E1774, left)
            e.wu32(0x8E1790, 1 if host else 2)
            d = own[1]
            e.wu32(d + CONTROL, r.choice([5, 5, 5, 1, 3]))
            e.wu32(d + FINISH, r.choice([0, 0, 0, 0, 1, 0xFFFFFFFF]))
            e.w(d + 0x1DA, bytes([r.choice([1, laps, laps, max(laps - 1, 1)])]))
            e.wf32(d + 0x1E0, r.uniform(60, 300))
            e.wf32(d + 0x1EC, r.uniform(50, 100))
            e.wf32(d + 0x1E8, r.choice([0.0, 60.0]))
            s.around("lap", own, lambda: e.call(0x4F6AF0, eax=own[0]))
            tick = 0x4F6A00 if host else 0x4F6AA0
            s.around("tick", own, lambda tick=tick: e.call(tick))
            e.restore()


def main():
    snapshot, out = sys.argv[1:3]
    episodes = int(sys.argv[3]) if len(sys.argv) > 3 else 90
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    s = Cars(snapshot, seed)
    s.cars(episodes)
    s.rules(episodes // 3)
    s.dump.save(out)
    print(s.n, "calls", os.path.getsize(out), "bytes")


if __name__ == "__main__":
    main()
