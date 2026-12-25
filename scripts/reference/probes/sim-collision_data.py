#!/usr/bin/env python3
"""Test data for the contacts of fr3-sim (tests/sim-collision.rs): the body code of the original on arranged scenes.
venv python sim-collision_data.py SCENES OUT TRACK=SNAPSHOT [SEED]
Writes OUT.bin (memory images, world_dump.py) and OUT.json (scenes, sounds, vibration, events). SCENES, comma separated:
  walls    single calls of 0x504ff0 for cars thrown at wall segments          pairs    single calls of 0x503830: two cars, or a car and an awake prop
  edge     cars thrown over the border of the ground mesh, one outside of the grid
  crash    six cars thrown into each other, some on the roof                  wall     cars driven into walls
           (NAME_ai: the human's car counts as an AI car)
  spark_walls, spark_pairs   the same with sparks: the human's car, props of a material that gives them
  groups   single calls of 0x503830 with one body against several others: remote cars of a network game (tested where they are drawn), car contacts
           switched off, bodies that may not collide
  hits     single calls of 0x505a00 and 0x4d9de0 while more and more props are hit
  sort     0x4eaec0 on groups of 1 to 64 props
  roof     cars that lie on the roof or the side, with the car model 0x50c910(0) and the faders 0x4f7520 in every iteration
  cones    cars driven into props                                             idle     the state of the snapshot
The runs are N iterations of: 0x4fd070(0), 0x4fd5e0(0), 0x4d9de0 for every prop, 0x505a00, game time + tick: the physics without car model, AI and modes."""

import json
import math
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collision_walls as W
from collision_dump import bodies, slot
from trace import Sim
from world_dump import Dump


CASES = dict(walls=40, pairs=40, groups=40, sort=0, hits=30, spark_walls=24, spark_pairs=24)
STEPS = [int(x) for x in os.environ.get("STEPS", "1,2,5,20,60,120").split(",")]


class Scene:
    def __init__(s, snapshot, seed):
        s.sim = Sim(snapshot)
        s.e = e = s.sim.e
        s.rnd = random.Random(seed)
        s.dump = Dump(snapshot, fresh="FRESH" in os.environ)
        s.dump.state("start", s.sim.rd)
        print(len(s.dump.ranges), "ranges,", sum(n for _, n in s.dump.ranges), "bytes", flush=True)
        s.out = {"cases": []}
        s.log = []
        s.cars = sorted((b for _, b in bodies(e) if e.r(b + 1, 1)[0] == 5), key=lambda b: e.r(b, 1)[0])
        s.update = []
        a = e.ru32(e.ru32(e.ru32(0x8DB740 + 36) + 4))
        while a:
            s.update.append(a)
            a = e.ru32(e.ru32(a + 4) + 4)

        def up(i):
            return e.ru32(e.reg("esp") + 4 + 4 * i)

        def v3(a):
            return list(e.ru32(a, 3))

        e.hook(0x493F80, lambda _: s.log.append(["sound", e.reg("eax"), v3(e.reg("edx")), v3(e.reg("ebx")), up(0)]) or 0, 4)
        e.hook(0x497DB0, lambda _: s.log.append(["rumble", e.reg("eax"), e.reg("edx")]) or 0)
        s.v3 = v3
        # a network game: the session (0 = none) and whether its cars touch each other
        s.session, s.touch = 0, 1
        e.hook(0x4929B0, lambda _: s.session)
        e.hook(0x431E80, lambda _: s.touch)
        for a in (0x464A00, 0x4641B0):
            e.hook(a, lambda _: 0)  # scene graph
        s.grid = W.grid(e)
        s.segments = []
        for iz in range(s.grid["nz"]):
            for ix in range(s.grid["nx"]):
                p, n = W.walls(e, W.cell(e, s.grid, ix, iz))
                s.segments += [struct.unpack("<I6f", e.r(p + 28 * i, 28)) + (p + 28 * i,) for i in range(n)]
        s.gameplay = e.ru32(e.ru32(0x5924DC) + 4)
        s.dt = e.rf32(0x8E3550)

    def no_sparks(s):
        """single calls: the sparks (sim-effects) are not run, only noted"""
        e, v3 = s.e, s.v3
        s.hooked = e.hook(0x46BD50, lambda _: s.log.append(["sparks", v3(e.reg("eax")), v3(e.reg("edx")), v3(e.reg("ebx")), v3(e.reg("ecx"))]) or 0, 4)

    def save(s):
        u = s.e.ru32
        nodes = [u(0x8ECF88 + 0x31C * i + 0x1F0) - 0x20 for i in range(26)]  # links before the bodies
        roots = [u(0x8ECF40 + 4 * i) for i in range(10)] + [u(0x594894)] + [u(u(0x8DB7A0 + 4 * i) + 4) for i in range(10)]
        s.kept = [(a, s.sim.rd(a, n)) for a, n in s.dump.ranges + [(a, 0x20) for a in nodes + roots]]

    def restore(s):
        """the emulator of trace.py does not track writes: everything that the body code changes lies in the image"""
        for a, d in s.kept:
            if s.sim.rd(a, len(d)) != d:
                s.sim.wr(a, d)

    def events(s):
        e = s.e
        n = e.ru32(s.gameplay + 0x18)
        return [list(e.ru32(s.gameplay + 0x1C + 16 * i, 4))[:1] + [e.ru32(s.gameplay + 0x28 + 16 * i)] for i in range(n)]

    def basis(s, yaw, pitch, roll):
        a = s.e.alloc(64) if not hasattr(s, "_m") else s._m
        s._m = a
        s.e.call(0x42A410, eax=a, stack=[s.e.f(yaw), s.e.f(pitch), s.e.f(roll), 0, 0, 0])
        return [s.e.rf32(a + 16 * i, 3) for i in range(3)]

    def place(s, b, pos, angles, vel, spin, u=None):
        """pose, velocity and body-axes momentum of a car; the latches as the prologue would set them"""
        e = s.e
        st = e.ru32(b + 0x2C)
        m = s.basis(*angles)
        for i in range(3):
            e.wf32(st + 16 * i, *m[i])
        e.wf32(st + 0x580, *pos)
        e.wf32(st + 0x5D0, *vel)
        e.wf32(st + 0x530, *spin)
        iner = [e.rf32(st + 0x280 + 16 * i, 3) for i in range(3)]
        e.wf32(st + 0x4E0, *[sum(spin[i] * iner[i][k] for i in range(3)) for k in range(3)])
        e.wf32(b + 0x8C, *[sum(spin[i] * m[i][k] for i in range(3)) for k in range(3)])
        cg = e.rf32(b + 0x3C, 3)
        e.wf32(b + 0x6C, *[sum(cg[i] * m[i][k] for i in range(3)) for k in range(3)])
        e.wu32(slot(e, b) + 0x2C8, 0)
        u is not None and e.wf32(slot(e, b) + 0x228, u)

    def ground(s, x, z):
        e = s.e
        a = e.alloc(64) if not hasattr(s, "_g") else s._g
        s._g = a
        r = e.call(0x4676B0, stack=[e.f(x), 0, e.f(z), 0, a + 16, a + 20, a, 0]).eax
        return e.rf32(a + 20) if r else None

    def near_wall(s):
        """a wall segment with ground on its open side"""
        while True:
            t, x, z, dx, dz, length, _, at = s.rnd.choice(s.segments)
            along, off = s.rnd.uniform(0, length), s.rnd.uniform(0.2, 1.6)
            x, z = x + dx * along - dz * off, z + dz * along + dx * off
            y = s.ground(x, z)
            if y is not None:
                return x, y, z, dx, dz, s.e.call(0x465300, eax=at).eax & 0xFF

    def record(s, name, **more):
        s.out["cases"].append(dict(name=name, log=list(s.log), events=s.events(), rng=s.e.ru32(0x592620), **more))
        s.log.clear()

    def spark_walls(s, n):
        s.walls(n, "spark_walls")

    def walls(s, n, scene="walls"):
        e, k = s.e, 0
        while k < n:
            s.save()
            b = s.rnd.choice(s.cars) if scene == "walls" else s.cars[0]
            x, y, z, dx, dz, kind = s.near_wall()
            yaw = math.atan2(dx, dz) + s.rnd.uniform(-1.2, 1.2) + s.rnd.choice((0, math.pi))
            v = s.rnd.choice((1, 4, 20, 45))
            vel = [dz * v * s.rnd.random() + dx * s.rnd.uniform(-v, v), s.rnd.uniform(-1, 3), -dx * v * s.rnd.random() + dz * s.rnd.uniform(-v, v)]
            s.place(b, (x, y, z), (yaw, s.rnd.uniform(-0.1, 0.1), s.rnd.uniform(-0.2, 0.2)), vel, [s.rnd.uniform(-1, 1) for _ in range(3)])
            sl = slot(e, b)
            e.wu32(sl + 0x2D0, s.rnd.randrange(2))
            e.wf32(sl + 0x2F4, s.rnd.choice((0.0, 0.0, 0.2)))
            if s.rnd.random() < 0.3:
                for i in range(4):
                    e.w(e.ru32(b + 0x9C) + 0x10C * i + 0xFC, b"\0")
            before = [(a, s.sim.rd(a, m)) for a, m in s.dump.ranges]
            s.log.clear()
            e.call(0x504FF0, eax=b, stack=[e.ru32(0x5948C8)])
            force = e.ru32(b + 0x2C) + 0x490
            hit = s.sim.rd(force, 12) != s.at(before, force, 12)
            # sparks (not run here, only noted) have scenes of their own, which the unit test of collision/impact.rs replays
            sparks = any(entry[0] == "sparks" for entry in s.log)
            if sparks if scene != "walls" else (hit or k % 10 == 9) and not sparks:
                s.dump.state(f"{scene} {k} a", lambda a, m, b=before: s.at(b, a, m))
                s.dump.state(f"{scene} {k} b", s.sim.rd)
                s.record(f"{scene} {k}", body=e.r(b, 1)[0])
                k += 1
            s.restore()

    @staticmethod
    def at(mem, a, n):
        for b, d in mem:
            if b <= a and a + n <= b + len(d):
                return d[a - b : a - b + n]
        raise KeyError(hex(a))

    def awake(s, k):
        """wakes a random prop with a fast car, as the original does"""
        e, c = s.e, s.cars[k % 6]
        ent = s.rnd.choice(s.update)
        d = e.ru32(ent + 4)
        q = e.rf32(d + 0x44, 3)
        s.place(c, (q[0] + 0.4, q[1], q[2]), (0.3, 0, 0), (-20, 0, 3), (0, 0, 0), e.rf32(d + 0x68))
        e.call(0x505A00)
        return e.ru32(d + 0x78), q

    def spark_pairs(s, n):
        """props of a material that gives sparks; no track of the game has one"""
        s.pairs(n, "spark_pairs")

    def pairs(s, n, scene="pairs"):
        e, k = s.e, 0
        while k < n:
            s.save()
            a, b = s.rnd.sample(s.cars, 2)
            if s.update and (k % 3 == 2 or scene != "pairs"):
                p, q = s.awake(k)
                if not p:
                    s.restore()
                    continue
                e.wf32(p + 0x8C, *[s.rnd.uniform(-3, 3) for _ in range(3)])
                e.wf32(e.ru32(p + 0x30), *[s.rnd.uniform(-8, 8) for _ in range(3)])
                e.wu32(slot(e, p) + 0x2C8, 0)
                r = s.rnd.uniform(0.5, 2.4)
                a = p
                if scene != "pairs":
                    e.w(e.ru32(e.ru32(e.ru32(p + 0xC) + 4) + 0x128) + 0x14, b"\1")
            else:
                q = e.rf32(e.ru32(a + 0x34), 3)
                r = s.rnd.uniform(1.0, 4.0)
                s.place(a, q, (s.rnd.uniform(-3, 3), 0.05, 0.05), [s.rnd.uniform(-25, 25), 0, s.rnd.uniform(-25, 25)], [s.rnd.uniform(-1, 1) for _ in range(3)])
            t = s.rnd.uniform(0, 6.3)
            s.place(b, (q[0] + r * math.cos(t), q[1] + s.rnd.uniform(-0.3, 0.3), q[2] + r * math.sin(t)), (s.rnd.uniform(-3, 3), 0.05, 0), [s.rnd.uniform(-25, 25), 0, s.rnd.uniform(-25, 25)], [s.rnd.uniform(-1, 1) for _ in range(3)])
            if a not in s.cars and s.rnd.random() < 0.3:
                a, b = b, a
            for z in (a, b):
                e.wf32(slot(e, z) + 0x2F4, s.rnd.choice((0.0, 0.0, 0.2)))
                e.wf32(e.ru32(e.ru32(z + 0xC) + 4) + 0xD4, s.rnd.choice((1.0, 10.0))) if z in s.cars else None
            before = [(x, s.sim.rd(x, m)) for x, m in s.dump.ranges]
            s.log.clear()
            L, nx = s.sim.scratch(64), e.ru32(b - 0x10)
            e.wu32(L + 0x10, b - 0x20)
            e.wu32(b - 0x10, 0)
            e.call(0x503830, eax=a, edx=L, ebx=0, stack=[e.ru32(0x5948C8)])
            e.wu32(b - 0x10, nx)
            sparks = any(entry[0] == "sparks" for entry in s.log)
            if sparks if scene != "pairs" else s.events() or s.log or k % 6 == 5:
                s.dump.state(f"{scene} {k} a", lambda x, m, b=before: s.at(b, x, m))
                s.dump.state(f"{scene} {k} b", s.sim.rd)
                s.record(f"{scene} {k}", a=e.r(a, 1)[0], b=e.r(b, 1)[0])
                k += 1
            s.restore()

    def groups(s, n):
        e, rnd = s.e, s.rnd
        u, entity = e.ru32, lambda b: e.ru32(e.ru32(b + 0xC) + 4)
        for k in range(n):
            s.save()
            a, *others = rnd.sample(s.cars, rnd.choice((3, 4)))
            q = e.rf32(u(a + 0x34), 3)
            if s.update and k % 4 == 3:  # an awake prop is one of them
                p, q = s.awake(k)
                if p and p not in (a, *others):
                    others[0] = p
                    e.wu32(slot(e, p) + 0x2C8, 0)
            drawn, kept = {}, []
            s.session, s.touch = (0, 1) if k % 4 == 1 else (1, int(k % 4 != 2))
            for i, b in enumerate((a, *others)):
                e.wf32(slot(e, b) + 0x2F4, rnd.choice((0.0, 0.0, 0.2)))
                e.w(b + 3, bytes([rnd.random() > 0.12]))
                if b not in s.cars:
                    continue
                at = lambda: (q[0] + rnd.uniform(-2.2, 2.2) * (i > 0), q[1] + rnd.uniform(-0.2, 0.2), q[2] + rnd.uniform(-3, 3) * (i > 0))
                turn = lambda: (rnd.uniform(-3, 3), rnd.uniform(-0.1, 0.1), rnd.uniform(-0.1, 0.1))
                v = lambda: rnd.uniform(-25, 25)
                s.place(b, at(), turn(), (v(), 0, v()), [rnd.uniform(-1, 1) for _ in range(3)])
                if rnd.random() < 0.6:
                    e.wu32(entity(b) + 0x11C, 3)
                    pose = [x for row in s.basis(*turn()) for x in row]
                    place = at()
                    shown = u(entity(b) + 0xC4)
                    kept.append((shown + 0x10, e.r(shown + 0x10, 0x40)))
                    for r in range(3):
                        e.wf32(shown + 0x10 + 16 * r, *pose[3 * r : 3 * r + 3])
                    e.wf32(shown + 0x40, *place)
                    drawn[e.r(b, 1)[0]] = [e.ru32(shown + 0x10 + 16 * r + 4 * c) for r in range(4) for c in range(3)]
            before = [(x, s.sim.rd(x, m)) for x, m in s.dump.ranges]
            s.log.clear()
            head, chain = s.sim.scratch(64), [b - 0x20 for b in others]
            links = [u(b + 0x10) for b in chain]
            for at, to in zip([head, *chain], [*chain, 0]):
                e.wu32(at + 0x10, to)
            e.call(0x503830, eax=a, edx=head, ebx=0, stack=[e.ru32(0x5948C8)])
            for at, to in zip(chain, links):
                e.wu32(at + 0x10, to)
            s.dump.state(f"groups {k} a", lambda x, m, b=before: s.at(b, x, m))
            s.dump.state(f"groups {k} b", s.sim.rd)
            touch = not s.session or bool(s.touch)
            s.record(f"groups {k}", a=e.r(a, 1)[0], others=[e.r(b, 1)[0] for b in others], drawn=drawn, collisions=touch)
            s.session = 0
            for at, data in kept:
                e.w(at, data)
            s.restore()

    def sort(s, _):
        """0x4eaec0 on groups of props with equal lap fractions among them"""
        e = s.e
        first = e.ru32(0x8DB7A0)
        for n in (1, 4, 10, 11, 15, 16, 23, 30, 37, 43, 51, 64):
            s.save()
            for p in s.update:
                e.call(0x4EDE70, eax=p, edx=0x10)
            for p in s.rnd.sample(s.update, n):
                e.wf32(e.ru32(p + 4) + 0x68, s.rnd.randrange(24) / 24)
                e.call(0x4EDCB0, eax=p, edx=0x10, ebx=first, ecx=0)
            s.dump.state(f"sort {n} a", s.sim.rd)
            e.call(0x4EAEC0)
            s.dump.state(f"sort {n} b", s.sim.rd)
            s.record(f"sort {n}")
            s.restore()

    def hits(s, n):
        """one race in which props are hit one after the other with bodies taken from others: 0x505a00; and looked at at random moments: 0x4d9de0 (looks)"""
        e, rnd = s.e, s.rnd
        s.save()

        def aim(hard):
            c = rnd.choice(s.cars[1:])
            d = e.ru32(rnd.choice(s.update) + 4)
            q, v, t = e.rf32(d + 0x44, 3), rnd.choice((6, 30) if hard else (0.05, 0.3, 6, 30)), rnd.uniform(0, 6.3)
            r = rnd.uniform(0.2, 1.5 if hard else 2.6)
            s.place(c, (q[0] + r * math.cos(t), q[1], q[2] + r * math.sin(t)), (rnd.uniform(-3, 3), 0, 0), (-v * math.cos(t), 0, -v * math.sin(t)), (0, 0, 0), e.rf32(d + 0x68))

        def used():
            return sum(e.ru32(e.ru32(0x8F2490 + 4 * i) + 0xC) != 0 for i in range(20))

        # not recorded: until every body has a prop
        for _ in range(600):
            if used() == 20:
                break
            aim(True)
            e.call(0x505A00)
            e.wf32(0x5917C4, s.trunc(e.rf32(0x5917C4) + 0.0166))
        print("bodies in use at the start:", used())
        for k in range(n):
            aim(k < n // 2)
            s.dump.state(f"hits {k} a", s.sim.rd)
            e.call(0x505A00)
            s.dump.state(f"hits {k} b", s.sim.rd)
            s.record(f"hits {k}")
            e.wf32(0x5917C4, s.trunc(e.rf32(0x5917C4) + rnd.choice((0.0, 0.0166, 0.5))))
            for i in range(6, 26):  # energies as the integrator would leave them
                e.wf32(e.ru32(0x8ECF88 + 0x31C * i + 0x1F0) + 0x18, rnd.uniform(0, 3000) if k % 3 else rnd.uniform(1, 400))
            if k >= n // 2 and k % 3 == 2:
                for p in rnd.sample(s.update, len(s.update) // 4):
                    d = e.ru32(p + 4)
                    e.wf32(d + 0xAC, rnd.choice((0.01, 0.0, 2.0)))
                    e.wf32(d + 0xB4, 10 ** rnd.uniform(0, 5))
                    e.w(d + 0xA8, bytes([e.r(d + 0xA8, 1)[0] & ~2 | rnd.choice((0, 0, 2))]))
                s.dump.state(f"looks {k} a", s.sim.rd)
                for p in s.update:
                    e.call(0x4D9DE0, eax=p)
                s.dump.state(f"looks {k} b", s.sim.rd)
                s.record(f"looks {k}")
        s.restore()

    def run(s, name, model=False):
        """the physics alone, from the present state"""
        e = s.e
        s.dump.state(f"{name} 0", s.sim.rd)
        s.log.clear()
        for n in range(1, STEPS[-1] + 1):
            e.call(0x4FD070, eax=0)
            e.call(0x4FD5E0, eax=0, edx=1)
            for p in s.update:
                e.call(0x4D9DE0, eax=p)
            e.call(0x505A00)
            if model:
                e.call(0x50C910, eax=0)
                e.call(0x4F7520)
            e.wf32(0x5917C4, s.trunc(e.rf32(0x5917C4) + e.rf32(0x8E3550)))
            for i in range(26):  # 0x4dd3e0 counts the cooldown down
                a = 0x8ECF88 + 0x31C * i + 0x2F4
                e.wf32(a, max(0.0, s.trunc(e.rf32(a) - e.rf32(0x8E3550))))
            if n in STEPS:
                s.dump.state(f"{name} {n}", s.sim.rd)
                s.record(f"{name} {n}")

    @staticmethod
    def trunc(x):
        y = struct.unpack("<f", struct.pack("<f", x))[0]
        return struct.unpack("<f", struct.pack("<I", struct.unpack("<I", struct.pack("<f", y))[0] - 1))[0] if abs(y) > abs(x) else y

    def crash(s):
        q = s.e.rf32(s.e.ru32(s.cars[0] + 0x34), 3)
        for i, b in enumerate(s.cars):
            t = i * math.pi / 3
            x, z = q[0] + 7 * math.cos(t), q[2] + 7 * math.sin(t)
            y = s.ground(x, z) or q[1]
            v = s.rnd.uniform(5, 25)
            s.place(b, (x, y + (1.2 if i % 3 == 1 else 0.3), z), (s.rnd.uniform(-3, 3), 0, math.pi if i % 3 == 1 else s.rnd.uniform(-0.3, 0.3)), (-v * math.cos(t), 0, -v * math.sin(t)), [s.rnd.uniform(-1, 1) for _ in range(3)], 0.5)

    def roof(s):
        """cars that lie on their roof or side: they blink and are put back; one of them is turned over again by the others"""
        q = s.e.rf32(s.e.ru32(s.cars[0] + 0x34), 3)
        for i, b in enumerate(s.cars):
            x, z = q[0] + 6 * (i % 3), q[2] + 7 * (i // 3)
            y = s.ground(x, z) or q[1]
            s.place(b, (x, y + 1.5, z), (0.4 * i, 0, (math.pi, 0.0, 1.6, -1.7, math.pi, 0.5)[i]), (0, 0, 0), (0, 0, 0))
            # wheels straight on: the emulator's cosine of a very small angle is 1, that of the hardware and the port 0.99999994
            d = s.e.ru32(s.e.ru32(b + 0xC) + 4)
            m = s.e.ru32(d + 0xC0)
            s.e.w(m + 0x13, b"\0")
            for a in (d + 0xF8, m + 0x40, m + 0x44, m + 0xCC):
                s.e.wf32(a, 0.0)
            for w in range(4):
                s.e.wf32(s.e.ru32(s.e.ru32(b + 0x9C) + 0x10C * w + 0x100) + 0xD0, 0.0)

    def edge(s):
        rnd, g = s.rnd, s.grid
        for i, b in enumerate(s.cars):
            while True:
                x = g["x0"] + rnd.uniform(0, g["nx"]) * g["size"]
                z = g["z0"] + rnd.uniform(0, g["nz"]) * g["size"]
                t = rnd.uniform(0, 6.3)
                y = s.ground(x, z)
                if y is not None and s.ground(x + 4 * math.sin(t), z + 4 * math.cos(t)) is None:
                    break
            if i == 5:
                x, z = g["x0"] - 200, g["z0"] - 90
            v = rnd.uniform(3, 45)
            s.place(b, (x, y + 0.4, z), (t, rnd.uniform(-0.3, 0.3), rnd.choice((0, 0, 1.5, math.pi))), (v * math.sin(t), 0, v * math.cos(t)), [rnd.uniform(-3, 3) for _ in range(3)])

    def wall(s):
        for b in s.cars:
            x, y, z, dx, dz, _ = s.near_wall()
            v = s.rnd.uniform(5, 35)
            back = s.rnd.uniform(0.5, 6)
            a = s.rnd.uniform(-1.3, 1.3)  # from the wall's direction towards it
            f = (dx * math.cos(a) + dz * abs(math.sin(a)), dz * math.cos(a) - dx * abs(math.sin(a)))
            s.place(b, (x - f[0] * back, y + 0.3, z - f[1] * back), (math.atan2(*f), 0, 0), (f[0] * v, 0, f[1] * v), (0, 0, 0))

    def cones(s):
        e = s.e
        for i, b in enumerate(s.cars):
            ent = s.update[(i * 11) % len(s.update)] if len(s.update) > 11 else s.rnd.choice(s.update)
            d = e.ru32(ent + 4)
            q, v, t = e.rf32(d + 0x44, 3), s.rnd.uniform(4, 40), s.rnd.uniform(0, 6.3)
            back = s.rnd.uniform(2, 8)
            y = s.ground(q[0] - back * math.sin(t), q[2] - back * math.cos(t)) or q[1]
            s.place(b, (q[0] - back * math.sin(t), y + 0.2, q[2] - back * math.cos(t)), (t, 0, 0), (v * math.sin(t), 0, v * math.cos(t)), (0, 0, 0), e.rf32(d + 0x68))
            e.wf32(d + 0xAC, 0.5)  # an early look at the prop


if __name__ == "__main__":
    scenes, out, spec = sys.argv[1:4]
    track, snapshot = spec.split("=")
    s = Scene(snapshot, int(sys.argv[4]) if len(sys.argv) > 4 else 1)
    s.out["track"], s.out["default"] = track, s.e.ru32(0x8F2070 + 4 * 255)
    for name in scenes.split(","):
        if name in CASES:
            s.no_sparks()
            getattr(s, name)(CASES[name])
            s.e.u.hook_del(s.hooked)
            continue
        s.save()
        base = name.removesuffix("_ai")
        base != "idle" and getattr(s, base)()
        if base != name:  # no human: no sounds of walls and props
            s.e.wu32(s.e.ru32(s.e.ru32(s.cars[0] + 0xC) + 4) + 0x11C, 1)
        s.run(name, model=base == "roof")
        s.restore()
    sys.stdout = open(os.devnull, "w")
    s.dump.save(out + ".bin")
    sys.stdout = sys.__stdout__
    json.dump(s.out, open(out + ".json", "w"), separators=(",", ":"))
    import collections

    print(collections.Counter(entry[0] for c in s.out["cases"] for entry in c["log"]), sum(len(c["events"]) for c in s.out["cases"][-1:]), "events at the end")
