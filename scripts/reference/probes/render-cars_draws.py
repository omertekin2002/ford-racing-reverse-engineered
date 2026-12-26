#!/usr/bin/env python3
"""Draw calls of the ORIGINAL for cars in random poses, lights, opacities and cameras: test data for fr3-render.

  venv/bin/python render-cars_draws.py SNAPSHOT OUTPREFIX COUNT [--seed S] [--plain] [--exact]
Runs the drawing code of a race snapshot in the emulator. OUTPREFIX_<i>.txt has the scene file (render-world_pictures.py, car lines: car_lines) and then
  draw PASS TARGET VS TEXTURES TRIANGLES STATE c3..c6 | SAMPLERS | REGISTERS      as render-world_random.py, passes 3 shadow pictures, 4 shadows on the ground, 8 cars, 9 glass
  flare KIND x y z  dx dy dz  ARGB SIZE                                           what is given to 0x46edd0
Textures of cars are SET#NUMBER, since the pictures of all liveries have the same name. Case 0 is the state of the snapshot, --plain makes only that. --exact: numbers with nine digits, which give every bit of an f32.
Random: liveries, poses of hubs and wheels, lamps, flames, spoiler (inputs of 0x4dc1e0, which then poses the parts), opacity per view, light, height, place, hidden own car, cameras near a car."""

import importlib.util
import math
import os
import random
import struct
import sys

from unicorn import UC_HOOK_CODE

H = os.path.dirname(os.path.abspath(__file__))


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


world = load("render-world_random")
draws, trace, pictures = world.draws, world.trace, world.pictures
draws.PASS.update({"51a7bb": 3, "51a7d4": 8})
world.CONSTANTS.update(
    {"shadow.vso": (7, 8, 9, 10, 12, 14), "shad_1t.vso": (14, 24, 25, 26)}
)
SLOTS, SLOT, COUNT = 0x8F4680, 0x13C, 0x8F6E5C
STATE, STATE_SIZE = 0x8ECF88, 0x31C
VIEW, NEXT = 0x8F3600, 0x840
LIVERIES = "INVALID A A1 A2 B B1 B2 C C1 C2 DEFAULT D1 D2".split()
WHEELS = "WHEEL_FRONT_LEFT WHEEL_FRONT_RIGHT WHEEL_BACK_LEFT WHEEL_BACK_RIGHT".split()


class Memory:
    """Readers for the memory of a running game or of the emulator (rd(address, length))."""

    def __init__(self, rd):
        self.rd = rd

    def u(self, a, n=1):
        v = struct.unpack(f"<{n}I", self.rd(a, 4 * n))
        return v[0] if n == 1 else v

    def f(self, a, n=1):
        v = struct.unpack(f"<{n}f", self.rd(a, 4 * n))
        return v[0] if n == 1 else v

    def b(self, a):
        return self.rd(a, 1)[0]

    def text(self, a):
        return self.rd(a, 40).split(b"\0")[0].decode("latin1")

    def slots(self):
        """(slot, object, entity, its data) of every car object; the entity's first word is its type: 4 car, 8 ghost."""
        for i in range(self.u(COUNT)):
            s = SLOTS + SLOT * i
            e = self.u(s + 8)
            yield s, self.u(s), e, self.u(e + 4)

    def wheel_nodes(self, data, ghost=False):
        """For each wheel (instance of the first wheel node, its moving mesh) or None."""
        base = data + (0xB0 if ghost else 0x284)
        out = []
        for w in range(4):
            a = base + 0x1C * w
            if not self.b(a + 1):
                out.append(None)
                continue
            out.append((self.u(self.u(a + 8)), self.u(self.u(a + 0x10))))
        return out


def view_lines(m, players, call):
    """own PLAYER CAR HIDDEN: the car that each view follows, and whether it is left out. `call(function, eax, edx)` runs a function of the game."""
    out = []
    for p in range(players):
        director = m.u(VIEW + p * NEXT + 0x254)
        hidden = director and not m.u(m.u(director + 4) + 0xCC)
        own = 0
        for _, _, entity, d in m.slots():
            if m.u(entity) == 4 and call(0x4D4F60, director, entity):
                own = m.u(d + 0xE) >> 16
        out.append(f"own {p} {own} {int(bool(hidden))}")
    return out


def car_lines(rd, opacity=None):
    """The cars of a race as scene lines, from the state that the game draws."""
    m = Memory(rd)

    def nums(v):
        return " ".join(repr(float(x)) for x in v)

    out = []
    for s, o, entity, d in m.slots():
        ghost = m.u(entity) != 4
        if not m.u(o + 0x70) & 1:
            continue
        flags = m.u(o + 0x70)
        db = 0x751B40 + (m.u(o + 4) >> 8 & 15) * 0x118
        livery = m.text(m.u(m.u(db + 0x94) + 4 * (m.u(o + 8) >> 16)))
        model = m.text(m.u(m.u(db + 0x8C) + 4 * (m.u(o + 4) >> 16)))
        if ghost:
            index, name = 0, model
            wheels = [(0.0, 0.0, 0.0, 0.0, 0)] * 4
            lamps = "0 0.0 0 0 0.0 0.0"
            base = d + 0xB0
            for w, node in enumerate(m.wheel_nodes(d, True)):
                hub = m.u(m.u(base + 0x1C * w + 4))
                wheels[w] = (0.0, m.f(hub + 0x20), 0.0, m.f(node[0] + 0x24), m.u(node[1] + 8) & 1 if node[1] else 0)
        else:
            index = m.u(d + 0xE) >> 16
            name = m.text(m.u(d + 0x208) + 3)
            st = STATE + STATE_SIZE * index
            points = m.u(m.u(m.u(d + 0xC0)) + 0x9C)
            wheels = []
            for w, node in enumerate(m.wheel_nodes(d)):
                rpm = m.f(m.u(points + 0x10C * w + 0x100) + 0xC4)
                wheels.append(
                    (*[m.f(st + a + 4 * w) for a in (0x240, 0x250, 0x260)], m.f(node[0] + 0x24) if node else 0.0, int(abs(rpm) > 200.0))
                )
            drive = m.u(d + 0xC0)
            gear = struct.unpack("<b", m.rd(drive + 0x11, 1))[0]
            only_hand = m.f(drive + 0x38) > 0 and m.f(drive + 0x34) == 0
            brake = m.b(d + 0x210) != 0 and gear != -1 and not only_hand
            left = m.f(st + 0x2F8)
            flame = 0
            if left > 0:
                gone = struct.unpack("<f", struct.pack("<f", 1 / 6))[0] - left
                flame = next((i + 1 for i, e in enumerate((1 / 30, 2 / 30, 0.1, 0.13333333333333333)) if gone < e), 0)
            spoiler = m.f(m.u(m.u(d + 0x318)) + 0x24) if m.b(d + 0x20C) else 0.0
            lamps = f"{int(brake)} {m.f(d + 0x224)!r} {int(gear == -1)} {flame} {spoiler!r} {m.f(o + 0x8C)!r}"
        see = opacity(s) if opacity else m.f(s + 0x134, 2)
        rows = [x for r in range(4) for x in m.f(o + 0x10 + 16 * r, 3)]
        out.append(
            f"car {index} {int(ghost)} {name} {LIVERIES.index(livery)} {lamps} {nums(see)} "
            + " ".join(f"{nums(w[:4])} {w[4]}" for w in wheels)
            + " "
            + nums(rows)
        )
        if flags & 4:
            a = m.u(o + 0x74)
            out.append(f"carlight {index} {int(ghost)} {nums(m.f(a + 0x10, 4) + m.f(a + 0x30, 8))}")
    return out


def name_textures(t):
    """Textures of cars by set and number, the pictures that are drawn into by what they are."""
    e = t.e
    m = Memory(e.r)

    def handle(o):
        return e.ru32(o + (0x28 if m.b(o + 11) & 0x80 else 0x1C))

    for _, o, _, _ in m.slots():
        d = m.u(o + 4) >> 8 & 15
        db = 0x751B40 + d * 0x118
        model = m.text(m.u(m.u(db + 0x8C) + 4 * (m.u(o + 4) >> 16)))
        for i in range(m.u(db + 0xF0)):
            texture = m.u(m.u(db + 0x100) + 12 * i + 8)
            if texture:
                t.names[handle(texture)] = f"{d}:{model}#{i}[00]"
    for i in range(4):
        t.names[handle(e.call(0x4431F0, eax=i).eax)] = f"9:SHADOW{i}[00]"
    for a, n in ((0x63A034, "BLACK"), (0x7BA4F0, "PLAYER0"), (0x7BA4F4, "PLAYER1")):
        o = e.ru32(a)
        if o:
            t.names[handle(o)] = n


def shake(e, rnd):
    """Random inputs for the drawing of every car. The game poses the parts itself at the start of a frame (0x4df0d0)."""
    m = Memory(e.r)
    pose = None
    for s, o, entity, d in m.slots():
        for v in range(2):
            see = rnd.choice([1.0, 1.0, 1.0, rnd.random(), rnd.uniform(0.0, 0.1), 0.995])
            e.wf32(s + 0x134 + 4 * v, see)
        # any livery that the model has
        shape, livery = e.ru32(o + 4, 2)
        count = e.ru32(0x751B40 + (shape >> 8 & 15) * 0x118 + 0xC4)
        known = [i << 16 | livery & 0xFFFF for i in range(count)]
        known = [x for x in known if e.call(0x43DB10, eax=shape, edx=x).eax & 0xFF]
        e.wu32(o + 8, rnd.choice(known or [livery]))
        last = e.rf32(s + 0x138)
        flags = e.ru32(o + 0x70) & 0xFF00FFEF
        flags |= int(last * 255) << 16 | 0x10 if last < 1 else 0xFF0000
        if rnd.random() < 0.5:
            light = e.alloc(0x5C)
            yaw, pitch = rnd.uniform(-3, 3), rnd.uniform(-1.5, -0.3)
            e.wf32(light + 0x10, math.sin(yaw) * math.cos(pitch), math.sin(pitch), math.cos(yaw) * math.cos(pitch), rnd.choice([0, 0.5, rnd.random()]))
            e.wf32(light + 0x30, *[rnd.random() for _ in range(8)])
            e.wu32(o + 0x74, light)
            flags |= 4
        else:
            flags &= ~4
        e.wu32(o + 0x70, flags)
        yaw, pitch, roll = rnd.uniform(-3.1, 3.1), rnd.uniform(-0.3, 0.3), rnd.uniform(-0.3, 0.3)
        place = [x + rnd.uniform(-1.5, 1.5) for x in e.rf32(o + 0x40, 3)]
        # some stand exactly where the car before does: equal depths in the list of a view
        if pose and rnd.random() < 0.3:
            yaw, pitch, roll, place = pose
        pose = yaw, pitch, roll, place
        e.wf32(o + 0x10, *world.camera([yaw, pitch, roll], place))
        if e.ru32(entity) != 4:
            continue
        # 0x4df0d0 copies the matrix of the car to the object and takes the height from the ground under the first wheel
        e.wf32(d + 0x14, *world.camera([yaw, pitch, roll], place))
        physics = e.ru32(d + 0x78)
        body, points = e.ru32(physics + 0x2C), e.ru32(physics + 0x9C)
        height = rnd.choice([0.05, 0.05, rnd.uniform(0, 3.5)])
        e.wf32(points + 0x98, e.rf32(body + 0x584) - height)
        index = e.ru32(d + 0xE) >> 16
        st = STATE + STATE_SIZE * index
        e.wf32(st + 0x240, *[rnd.uniform(-0.15, 0.1) for _ in range(4)])
        e.wf32(st + 0x250, *[rnd.uniform(-0.6, 0.6) for _ in range(2)], 0.0, 0.0)
        e.wf32(st + 0x260, *[rnd.uniform(-0.1, 0.1) for _ in range(4)])
        e.wf32(st + 0x270, *[rnd.uniform(-1500, 1500) for _ in range(4)])
        e.wf32(st + 0x2F8, rnd.choice([0.0, rnd.uniform(0, 1 / 6)]))
        points = e.ru32(e.ru32(e.ru32(d + 0xC0)) + 0x9C)
        for w in range(4):
            e.wf32(e.ru32(points + 0x10C * w + 0x100) + 0xC4, rnd.uniform(-400, 400))
        drive = e.ru32(d + 0xC0)
        e.w(drive + 0x11, struct.pack("<b", rnd.choice([-1, 0, 1, 3])))
        e.wf32(drive + 0x34, rnd.choice([0.0, 1.0]), rnd.choice([0.0, 0.0, 1.0]))
        e.w(d + 0x210, bytes([rnd.choice([0, 1])]))
        e.wf32(d + 0x224, rnd.choice([0.0, 1.0, rnd.random()]))
        # all spoiler nodes move alike
        angle = rnd.uniform(0, 0.5)
        for i in range(e.r(d + 0x20C, 1)[0]):
            e.wf32(e.ru32(e.ru32(d + 0x318) + 4 * i) + 0x24, angle)


def frame(t, state):
    """Lets the game draw a frame: the scene lines, and what it has drawn of cars with the lamps."""
    e, m = t.e, Memory(t.e.r)
    if not hasattr(t, "flares"):
        t.flares = []

        def flare(u, address, size, _):
            place, facing = e.rf32(e.reg("edx"), 3), e.reg("ebx")
            facing = e.rf32(facing, 3) if facing else (0.0, 0.0, 0.0)
            if e.reg("eax") != 0:
                values = " ".join(repr(x) for x in (*place, *facing))
                t.flares.append(f"flare {e.reg('eax')} {values} {e.reg('ecx'):08x} {e.rf32(e.reg('esp') + 4)!r}")

        e.u.hook_add(UC_HOOK_CODE, flare, begin=0x46EDD0, end=0x46EDD0)
    t.flares.clear()
    players = [p for p in range(2) if e.ru32(VIEW + p * NEXT)]
    own = view_lines(m, len(players), lambda f, a, d: e.call(f, eax=a, edx=d).eax)
    t.log.clear()
    e.call(0x5257E0, eax=1, max_insn=900_000_000)
    track = e.r(0x894BEC, 32).split(b"\0")[0].decode().upper()
    lines = pictures.scene_text(e.r, track, tuple(e.ru32(0x5B34A4, 2)), players=len(players)).splitlines()
    lines += own + car_lines(e.r)
    for p in players:
        v = VIEW + p * NEXT
        q = e.ru32(v + 0x298)
        lines.append("centre " + " ".join(repr(x) for x in e.rf32(q + 0x30 if q else v + 0x288, 3)))
    drawn = [
        line
        for line in world.rows(t.log, state)
        if line.split()[1] in ("3", "8", "9") or " shad_1t.vso " in line
    ]
    return lines, drawn + t.flares


def main():
    a = sys.argv[1:]
    seed = 1
    if "--seed" in a:
        i = a.index("--seed")
        seed = int(a[i + 1])
        del a[i : i + 2]
    plain = "--plain" in a
    if "--exact" in a:
        world.exact()
    a = [x for x in a if x not in ("--plain", "--exact")]
    snap, out, count = a[0], a[1], 1 if plain else int(a[2])
    rnd = random.Random(seed)
    t = trace.Tracer(snap, None)
    e = t.e
    m = Memory(e.r)
    e.wu32(0x81F608, 0)
    name_textures(t)
    if "--exact" in sys.argv:
        world.processor_angles(e)
    # the smoke of the exhaust needs the particle system and does not concern the car
    e.hook(0x4DCA60, lambda e: 0)
    e.save()
    state = dict(t.state)
    players = [p for p in range(2) if e.ru32(VIEW + p * NEXT)]
    for number in range(count):
        e.restore()
        t.log.clear()
        if number:
            shake(e, rnd)
            slots = list(m.slots())
            for p in players:
                v = VIEW + p * NEXT
                _, o, _, _ = rnd.choice(slots)
                car = e.rf32(o + 0x40, 3)
                angle, far = rnd.uniform(-math.pi, math.pi), rnd.choice([4, 6, 12, 30, 100])
                up = rnd.uniform(0.5, 0.4 * far)
                place = [car[0] - far * math.sin(angle), car[1] + up, car[2] - far * math.cos(angle)]
                angles = [angle + rnd.uniform(-0.3, 0.3), -math.atan2(up, far) + rnd.uniform(-0.1, 0.1), rnd.choice([0, 0, rnd.uniform(-1, 1)])]
                fov = pictures.radians(rnd.choice([70, 70, rnd.uniform(15, 70), rnd.uniform(70, 110)]))
                for x in (v, v + world.REFLECTION):
                    e.wf32(x + 0x258, *world.camera(angles, place))
                e.wf32(v + 0x2B4, fov)
                director = e.ru32(v + 0x254)
                e.wu32(e.ru32(director + 4) + 0xCC, int(rnd.random() < 0.7))
            # the light of the places, which would take the place of the random ones
            e.hook(0x514AC0, lambda e: 0, pop=4)
            e.call(0x516900)
            t.log.clear()
        lines, drawn = frame(t, state)
        open(f"{out}_{number}.txt", "w").write("\n".join(lines + drawn) + "\n")
        print(f"{out}_{number}", len(drawn), "draws and lamps", flush=True)
        if os.environ.get("KEEP_LOG"):
            open(f"{out}_{number}.log", "w").write("\n".join(t.log))


if __name__ == "__main__":
    main()
