#!/usr/bin/env python3
"""Pictures of the track alone from the ORIGINAL, each with the scene file that fr3-render needs to draw the same picture.

  render-world_pictures.py N OUTDIR TRACK[:u[,u..]][@snapshot] ... [--size 640x480] [--dof] [--split] [--random COUNT] [--seed S] [--mode MODE]
u = places on the lap (fraction, camera 2.2 m above the line looking along it; 0 = the race camera); default 0,0.13,0.37,0.61,0.86.
For each place OUTDIR/TRACK_i.png and .txt. --split: two players. --random: COUNT pictures from random places near the lap in any direction
with random zoom, each player with a camera of its own. With @snapshot also a snapshot directory OUTDIR/TRACK_i.snap for render-world_draws.py.
The race stands after GO. Switched off by RET patches: cars, their shadows and lamps, skid marks, particles, HUD, streaks, blur; the animations stand still.
The cameras come from buffers that a small hook copies over the views at the start of every frame.
Importable: scene_text(rd, size, dof) works on a live game and on an emulator."""

import math
import os
import random
import struct
import sys
import time

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
B = 0x8FDC00
HOOK = B + 0x340  # navigate's scratch area: 0xc0 bytes
VIEW = 0x8F3600
OFF = dict(
    car_shadows=0x515CE0,
    ground_shadows=0x4492D0,
    cars=0x51B160,
    lamps=0x515710,
    skids=0x46F400,
    particles=0x51BA30,
    streaks=0x51B630,
    blur=0x51B740,
    markers=0x51BFD0,
    hud=0x52BCD0,
)
ANIMATE = (0x464260, 0x464910)


def radians(degrees):
    """The angle that the game makes from single precision degrees (0x4d6169: times 0x55c81c, cut to 24 bits)."""
    product = struct.unpack("<f", struct.pack("<f", degrees))[0] * struct.unpack("<f", bytes.fromhex("35fa8e3c"))[0]
    _, e = math.frexp(product)
    return math.ldexp(math.trunc(math.ldexp(product, 24 - e)), e - 24)


def degrees(angle):
    """The single precision degrees from which the game makes these radians, if there are any."""
    x = struct.unpack("<I", struct.pack("<f", math.degrees(angle)))[0]
    for bits in (x, x + 1, x - 1, x + 2):
        d = struct.unpack("<f", struct.pack("<I", bits))[0]
        if radians(d) == angle:
            return d
    return math.degrees(angle)


def scene_text(rd, track, size, dof=0, camera=VIEW + 0x258, players=1, fovs=None):
    def u(a, n=1):
        return (lambda v: v[0] if n == 1 else v)(
            struct.unpack(f"<{n}I", rd(a, 4 * n))
        )
    def f(a, n=1):
        return (lambda v: v[0] if n == 1 else v)(
            struct.unpack(f"<{n}f", rd(a, 4 * n))
        )
    def rows(a):
        return [x for r in range(4) for x in f(a + 16 * r, 3)]
    def text(a):
        return rd(a, 40).split(b"\0")[0].decode("latin1").upper()
    def nums(v):
        return " ".join(repr(float(x)) for x in v)

    out = [f"track {track}", f"players {players}", "size %d %d" % size]
    # `camera` is the matrix of player 1; that of player 2 is one view struct farther
    for p in range(players):
        v = VIEW + p * 0x840
        fov = degrees(fovs[p] if fovs else f(v + 0x2B4))
        out.append(f"view {fov!r} {dof} " + nums(rows(camera + p * 0x840)))
    db = 0x751B40 + (u(0x894DA0) >> 8 & 15) * 0x118
    names = u(db + 0x98)
    kinds = {}
    for i in range(u(0x896C00)):
        a = 0x896C04 + 0x4C * i
        kinds[u(a)] = f(a + 12, 16)
    KIND = "- WATERFALL WATER ARROWSLEFT ROTOR SURF WAVES WAVES2".split()
    for i in range(u(db + 0xC8)):
        n = text(u(names + 4 * i))
        if n in KIND and KIND.index(n) in kinds:
            m = kinds[KIND.index(n)]
            out.append(
                f"transform {i} " + nums([m[0], m[4], m[8], m[1], m[5], m[9]])
            )
    tex, tn = u(db + 0xF8), u(db + 0x108)
    count = u(db + 0xF0)
    for i in range(16):
        a = 0x894E40 + 0x98 * i
        base = u(a)
        if base == 0xFFFFFFFF or base >= count:
            continue

        shown = base
        for j in range(count):
            if j != base and u(tex + 4 * j) == u(tex + 4 * base):
                shown = j
        out.append(f"frame {text(u(tn + 4 * base))} {text(u(tn + 4 * shown))}")
    for i in range(u(0x894D34)):
        a = u(0x894D10) + 0x28 * i
        o = u(a + 4)
        out.append(f"mover {i} {f(a + 8)!r} {f(a + 12)!r} {u(o + 0x70) & 1}")
    sk = []
    a = u(0x894D14)
    while a:
        sk.append(f(a + 8))
        a = u(a + 16)
    out += [f"skeleton {i} {t!r}" for i, t in enumerate(reversed(sk))]
    for i in range(u(0x894D30)):
        a = u(0x894D0C) + 0x1C * i
        o, rec, fl = u(a, 3)
        part = fl >> 8 & 0xFF if fl & 1 else -1
        out.append(f"prop {rec} {part} {u(o + 0x70) & 1} " + nums(rows(o + 0x10)))
    for i in range(u(0x8F6E60)):
        o = u(0x8F2600 + 4 * i)
        h = u(o + 4)
        name = text(u(u(0x751B40 + (h >> 8 & 15) * 0x118 + 0x8C) + (h >> 16) * 4))
        if name == "TIMER5":
            name = "badtoken" if f(u(o + 0x74) + 0x30) > 0.5 else "token"
        out.append(f"cone {name} {u(o + 0x70) & 1} " + nums(rows(o + 0x10)))
    return "\n".join(out) + "\n"


MIRROR = 0x2C0  # the view of a mirror, never drawn: its struct holds the wanted camera of each player
FOV = HOOK + 0x80  # wanted horizontal angle at 4:3 of each player


def install(g):
    """Hook at the start of the frame: copies the camera over the main and the reflection view and the angle over +0x2b4, from
    which the game makes angles and near plane right after it, and clears +0x298, so that the cells about the camera are shown, not those about the car. Returns the address of player 1's camera."""
    table = b""
    for p in range(2):
        v = VIEW + p * 0x840
        w = v + MIRROR
        g.wr(FOV + 4 * p, g.rd(v + 0x2B4, 4))
        g.wr(w + 0x258, g.rd(v + 0x258, 64))
        g.w32(w + 0x298, 0)
        for t in (0, 0x580):
            table += struct.pack("<3I", w + 0x258, v + t + 0x258, 17)
        table += struct.pack("<3I", FOV + 4 * p, v + 0x2B4, 1)
    table += bytes(4)
    code = b"\x60\xfc\xbb" + struct.pack("<I", HOOK + 0x30)
    code += b"\x8b\x33\x85\xf6\x74\x0d\x8b\x7b\x04\x8b\x4b\x08\xf3\xa5\x83\xc3\x0c\xeb\xed\x61"
    code += b"\xe9" + struct.pack("<i", 0x51A710 - (HOOK + len(code) + 5))
    assert len(code) <= 0x30 and 0x30 + len(table) <= 0x80
    g.wr(HOOK, code + bytes(0x30 - len(code)) + table)
    g.wr(0x51A7A7, b"\xe8" + struct.pack("<i", HOOK - 0x51A7AC))
    return VIEW + MIRROR + 0x258


def aim(g, player, camera, fov):
    """Sets camera and horizontal angle at 4:3 (radians) of a player."""
    g.wr(FOV + 4 * player, struct.pack("<f", fov))
    g.wr(VIEW + player * 0x840 + MIRROR + 0x258, camera)


def random_camera(g, rnd):
    """A place near the racing line, any direction."""
    m = list(struct.unpack("<16f", camera_at(g, rnd.random(), rnd.choice([1.5, 3, 8, 20]))))
    m[12] += rnd.uniform(-12, 12)
    m[14] += rnd.uniform(-12, 12)
    yaw, pitch = rnd.uniform(-math.pi, math.pi), rnd.uniform(-0.35, 0.3)
    roll = rnd.choice([0, 0, rnd.uniform(-0.6, 0.6)])
    sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
    r, u, f = (cy, 0, -sy), (-sy * sp, cp, -cy * sp), (sy * cp, sp, cy * cp)
    s, c = math.sin(roll), math.cos(roll)
    right = [c * a + s * b for a, b in zip(r, u, strict=True)]
    up = [c * b - s * a for a, b in zip(r, u, strict=True)]
    return struct.pack("<16f", *right, 0, *up, 0, *f, 0, *m[12:15], 1)


def off(g, *names, on=False):
    for n in names:
        a = OFF[n] if isinstance(n, str) else n
        g.__dict__.setdefault("_bytes", {}).setdefault(a, g.rd(a, 1))
        g.wr(a, g._bytes[a] if on else b"\xc3")


def camera_at(g, u, up=2.2):
    def v(x):
        return struct.unpack("<I", struct.pack("<f", x))[0]
    q = B + 0x300
    node = g.call(0x5284D0, stack=[v(u), 0])[0]
    g.call(0x5296E0, stack=[v(u), node, q])
    fw = g._f(q, 3)
    g.call(0x529440, stack=[v(u), node, v(0.0), q])
    p = g._f(q, 3)
    n = (fw[0] ** 2 + fw[1] ** 2 + fw[2] ** 2) ** 0.5
    fw = [x / n for x in fw]
    r = (fw[2], 0.0, -fw[0])
    m = (r[0] ** 2 + r[2] ** 2) ** 0.5
    r = [x / m for x in r]
    upv = (
        fw[1] * r[2] - fw[2] * r[1],
        fw[2] * r[0] - fw[0] * r[2],
        fw[0] * r[1] - fw[1] * r[0],
    )
    return struct.pack(
        "<16f", *r, 0, *upv, 0, *fw, 0, p[0], p[1] + up, p[2], 1
    )


def main():
    from navigate import Game

    a = sys.argv[1:]
    size = "640x480"
    dof = "--dof" in a
    split = "--split" in a
    a = [x for x in a if x not in ("--dof", "--split")]
    if "--size" in a:
        i = a.index("--size")
        size = a[i + 1]
        del a[i : i + 2]
    count, seed, mode = 0, 1, "RACING"
    if "--random" in a:
        i = a.index("--random")
        count = int(a[i + 1])
        del a[i : i + 2]
    if "--seed" in a:
        i = a.index("--seed")
        seed = int(a[i + 1])
        del a[i : i + 2]
    if "--mode" in a:
        i = a.index("--mode")
        mode = a[i + 1]
        del a[i : i + 2]
    n, out = int(a[0]), a[1]
    os.makedirs(out, exist_ok=True)
    wh = tuple(map(int, size.split("x")))
    for spec in a[2:]:
        spec, _, snap = spec.partition("@")
        t, _, us = spec.partition(":")
        us = [float(x) for x in us.split(",")] if us else [0, 0.13, 0.37, 0.61, 0.86]
        try:
            with Game(n, size=size) as g:
                g.unlock_all()
                if split:
                    g.race(t, car="COBRA", p2="MUSTANG_GT03", laps=2, ai=0, flow=3, mode=mode)
                else:
                    g.race(t, car="COBRA", laps=2, ai=1, mode=mode)
                g.wait_go()
                g.handover()
                g.freeze()
                g.drawing(True)
                D = g._u(g._u(g._u(g._u(0x592278) + 4)) + 4)
                data = install(g)
                own = g.rd(data, 64)
                off(g, *OFF)
                g.step(2)
                off(g, *ANIMATE)
                rnd = random.Random(f"{seed} {t}")
                players = 2 if split else 1
                for i, u in enumerate([-1] * count or us):
                    fovs = [g._f(VIEW + p * 0x840 + 0x2B4) for p in range(players)]
                    for p in range(players):
                        if u < 0:
                            fovs[p] = radians(rnd.choice([70, rnd.uniform(15, 70), rnd.uniform(70, 110)]))
                            aim(g, p, random_camera(g, rnd), fovs[p])
                        else:
                            g.wr(data + p * 0x840, own if u == 0 else camera_at(g, u))
                    if dof:
                        g.w32(D + 0x44, 1)
                    # the flares need the answer to an occlusion query of an earlier frame
                    for _ in range(3):
                        g.step(3)
                        time.sleep(0.6)
                    g.shot(f"{out}/{t}_{i}.png")
                    open(f"{out}/{t}_{i}.txt", "w").write(
                        scene_text(g.rd, t, wh, int(dof), data, players, fovs)
                    )
                    if snap:
                        g.snapshot(f"{out}/{t}_{i}.snap")
                    print(t, i, u, flush=True)
        except Exception as x:
            print("FAILED", t, repr(x), flush=True)


if __name__ == "__main__":
    main()
