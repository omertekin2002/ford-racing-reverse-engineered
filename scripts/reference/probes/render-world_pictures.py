#!/usr/bin/env python3
"""Pictures of the track alone from the ORIGINAL, each with the scene file that fr3-render needs to draw the same picture.

  render-world_pictures.py N OUTDIR TRACK[:u[,u..]][@snapshot] ... [--size 640x480] [--dof] [--split]
u = places on the lap (fraction, camera 2.2 m above the line looking along it; 0 = the race camera); default 0,0.13,0.37,0.61,0.86.
For each place OUTDIR/TRACK_i.png and .txt. --split: two players, both with the same camera. With @snapshot also a snapshot directory OUTDIR/TRACK_i.snap for render-world_draws.py.
The race stands after GO. Switched off by RET patches: cars, their shadows and lamps, skid marks, particles, HUD, streaks, blur; the animations stand still.
The camera comes from a buffer that a small hook copies over both views at the start of every frame.
Importable: scene_text(rd, size, dof) works on a live game and on an emulator."""

import os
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


def scene_text(rd, track, size, dof=0, camera=VIEW + 0x258, players=1):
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
    import math

    out = [f"track {track}", f"players {players}", "size %d %d" % size]
    fov = math.degrees(f(VIEW + 0x2B4))
    out += [f"view {fov!r} {dof} " + nums(rows(camera))] * players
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
    return "\n".join(out) + "\n"


def install(g):
    """Hook at the start of the frame: copies 64 bytes of camera over the matrices of the main and the reflection view."""
    data = HOOK + 0x60
    views = [VIEW + p * 0x840 + t + 0x258 for p in range(2) for t in (0, 0x580)]
    n = 2 + 10 * len(views)
    code = b"\x60\xfc"
    for v in views:
        code += b"\xbf" + struct.pack("<I", v)
        code += b"\xe8" + struct.pack("<i", n + 6 - len(code) - 5)
    code += b"\x61\xe9" + struct.pack("<i", 0x51A710 - (HOOK + n + 6))
    # copy; then +0x298 = 0: the cells about the camera are shown, not those about the car
    code += b"\xbe" + struct.pack("<I", data) + b"\x6a\x10\x59\xf3\xa5\x83\x27\0\xc3"
    assert len(code) <= 0x60
    g.wr(data, g.rd(VIEW + 0x258, 64))
    g.wr(HOOK, code)
    g.wr(0x51A7A7, b"\xe8" + struct.pack("<i", HOOK - 0x51A7AC))
    return data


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
                    g.race(t, car="COBRA", p2="MUSTANG_GT03", laps=2, ai=0, flow=3)
                else:
                    g.race(t, car="COBRA", laps=2, ai=1)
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
                for i, u in enumerate(us):
                    g.wr(data, own if u == 0 else camera_at(g, u))
                    if dof:
                        g.w32(D + 0x44, 1)
                    # the flares need the answer to an occlusion query of an earlier frame
                    for _ in range(3):
                        g.step(3)
                        time.sleep(0.6)
                    g.shot(f"{out}/{t}_{i}.png")
                    open(f"{out}/{t}_{i}.txt", "w").write(
                        scene_text(g.rd, t, wh, int(dof), data, 2 if split else 1)
                    )
                    if snap:
                        g.snapshot(f"{out}/{t}_{i}.snap")
                    print(t, i, u, flush=True)
        except Exception as x:
            print("FAILED", t, repr(x), flush=True)


if __name__ == "__main__":
    main()
