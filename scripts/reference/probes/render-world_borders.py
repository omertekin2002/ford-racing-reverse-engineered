#!/usr/bin/env python3
"""What lies in the picture, and matrices of joints, from the ORIGINAL's code: test data for fr3-render.

  ~/.local/share/fr3-tools/venv/bin/python render-world_borders.py OUT.txt [--count N] [--seed S]
All numbers but words and yes or no (1, 0) are the bits of an f32 in hexadecimal. Lines:
  view LEFT TOP RIGHT BOTTOM HORIZONTAL VERTICAL NEAR camera(9) = planes(4)          0x515f00's area, 0x43f300
  sphere X Y Z RADIUS = SEEN                                                       0x43f470, in the view above it
  box matrix(9) centre(3) bounds(6) RADIUS = SEEN                                  0x43eed0
  joint ORDER angles(3) = matrix(9)                                                0x4350c0
  rest matrix(9) position(3) = inverse(16)                                         0x434750
  inverse matrix(16) = matrix(16)                                                  0x435470
  motion KIND PHASE STEP = u'(3) v'(3) PHASE                                       0x464260
Half of the spheres and boxes are moved until they touch a border within a few steps of an f32."""

import math
import os
import random
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu  # noqa: E402

VIEW, CAMERA, PLANES, NEAR = 0x58F6B0, 0x751884, 0x7535B0, 0x5B2D24


def bits(*numbers):
    return " ".join(struct.pack(">f", x).hex() for x in numbers)


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def cut(x):
    """The next f32 towards zero."""
    y = f32(x)
    return y if abs(y) <= abs(x) else struct.unpack("<f", struct.pack("<I", struct.unpack("<I", struct.pack("<f", y))[0] - 1))[0]


def turn(rnd):
    a, b, c = (rnd.uniform(-math.pi, math.pi) for _ in range(3))
    (sa, ca), (sb, cb), (sc, cc) = ((math.sin(x), math.cos(x)) for x in (a, b, c))
    return [
        *(ca * cc + sa * sb * sc, cb * sc, -sa * cc + ca * sb * sc),
        *(-ca * sc + sa * sb * cc, cb * cc, sa * sc + ca * sb * cc),
        *(sa * cb, -sb, ca * cb),
    ]


def wide(m, place=(0.0, 0.0, 0.0)):
    return [*m[:3], 0.0, *m[3:6], 0.0, *m[6:9], 0.0, *place, 1.0]


def narrow(m):
    return [*m[:3], *m[4:7], *m[8:11]]


def main():
    out = sys.argv[1]
    option = {k: int(sys.argv[sys.argv.index(k) + 1]) for k in ("--count", "--seed") if k in sys.argv}
    count, rnd = option.get("--count", 60), random.Random(option.get("--seed", 1))
    e = Emu(None)
    view, camera, mesh, matrix, centre, result, record = (e.alloc(0x100) for _ in range(7))
    e.wu32(VIEW, view)
    e.wu32(CAMERA, camera)
    lines = []
    for _ in range(count):
        width, height = rnd.choice([(640, 480), (640, 240), (256, 256), (1280, 720), (1920, 540), (3440, 1440)])
        top = rnd.choice([0, height])
        horizontal, near = rnd.uniform(0.3, 2.2), rnd.uniform(0.25, 1.5)
        area = [0.0, float(top), float(width), float(top + height)]
        # 0x515f00: FADD of 0x57e21c, cut to an f32
        end = [cut(x + e.rf32(0x57E21C)) for x in area[2:]]
        vertical = 2 * math.atan(math.tan(horizontal / 2) * height / width)
        m = turn(rnd)
        e.wf32(view + 8, horizontal, vertical)
        e.wf32(view + 0x34, *area[:2], *end)
        e.wf32(camera, *wide(m))
        e.wf32(NEAR, near)
        e.call(0x43F300)
        p = e.rf32(PLANES, 20)
        lines.append(f"view {bits(*area, *e.rf32(view + 8, 2), e.rf32(NEAR), *narrow(e.rf32(camera, 16)))} = {bits(p[0], p[2], p[13], p[14])}")

        def sphere(at, radius):
            e.wf32(centre, *at)
            return e.call(0x43F470, eax=centre, stack=[e.f(radius)]).eax

        def touch(at, axis, seen):
            """Moves a place along an axis until the answer changes, and gives a place a few steps from there."""
            inside, outside = 0.0, 5000.0 * (1 if at[axis] >= 0 else -1)

            def moved(to):
                return [to if i == axis else y for i, y in enumerate(at)]

            if not seen(moved(inside)) or seen(moved(outside)):
                return at
            for _ in range(60):
                middle = f32((inside + outside) / 2)
                if middle in (inside, outside):
                    break
                inside, outside = (middle, outside) if seen(moved(middle)) else (inside, middle)
            return moved(rnd.choice([inside, outside]))

        for i in range(8):
            z = rnd.choice([rnd.uniform(-20, 60), rnd.uniform(1, 900)])
            at = [f32(rnd.uniform(-1.3, 1.3) * abs(z)), f32(rnd.uniform(-1, 1) * abs(z)), f32(z)]
            radius = f32(rnd.choice([rnd.uniform(0.1, 5), rnd.uniform(5, 90)]))
            if i % 2:
                at = touch(at, rnd.randrange(2), lambda p, radius=radius: sphere(p, radius))
            lines.append(f"sphere {bits(*at, radius)} = {sphere(at, radius)}")
        for i in range(8):
            half = [rnd.choice([rnd.uniform(0.05, 3), rnd.uniform(3, 60)]) for _ in range(3)]
            bounds = [f32(x) for h in half for x in (-h * rnd.random(), h * rnd.random())]
            radius = f32(math.sqrt(sum(max(bounds[2 * k] ** 2, bounds[2 * k + 1] ** 2) for k in range(3))))
            pose = turn(rnd)

            def box(at, radius=radius, bounds=bounds, pose=pose):
                e.wf32(centre, *at, 1.0)
                e.wf32(matrix, *wide(pose))
                e.wf32(mesh + 0xC, radius, *bounds)
                return int(e.call(0x43EED0, eax=mesh, edx=matrix, ebx=centre, ecx=result).eax == 0)

            z = rnd.choice([rnd.uniform(-20, 60), rnd.uniform(1, 500)])
            at = [f32(rnd.uniform(-1.3, 1.3) * abs(z)), f32(rnd.uniform(-1, 1) * abs(z)), f32(z)]
            if i % 2:
                at = touch(at, rnd.randrange(3), box)
            seen = box(at)
            lines.append(f"box {bits(*narrow(e.rf32(matrix, 16)), *at, *bounds, radius)} = {seen}")
    for i in range(6 * count):
        angles = [f32(rnd.choice([0.0, 90.0, rnd.uniform(-180, 180), rnd.uniform(-700, 700)])) for _ in range(3)]
        e.call(0x4350C0, eax=matrix, edx=i % 6, stack=[*map(e.f, angles), 0, 0, 0])
        lines.append(f"joint {i % 6} {bits(*angles)} = {bits(*narrow(e.rf32(matrix, 16)))}")
        place = [f32(rnd.uniform(-3, 3)) for _ in range(3)]
        e.wf32(record + 0x14, *wide(turn(rnd), place))
        given = e.rf32(record + 0x14, 16)
        e.call(0x434750, eax=record)
        lines.append(f"rest {bits(*narrow(given), *place)} = {bits(*e.rf32(record + 0x14, 16))}")
        any_matrix = [f32(rnd.uniform(-9, 9)) for _ in range(16)]
        e.wf32(matrix, *any_matrix)
        e.call(0x435470, eax=result, edx=matrix)
        lines.append(f"inverse {bits(*any_matrix)} = {bits(*e.rf32(result, 16))}")
    # the transforms of texture coordinates alone: no moving objects, frame textures, flashes and skeletons
    e.wu32(0x58FD18, 1)
    for a in (0x894D34, 0x894D80, 0x894D14):
        e.wu32(a, 0)
    for i in range(16):
        e.wu32(0x894E40 + 0x98 * i, 0xFFFFFFFF)
    kinds = "WATERFALL WATER ARROWSLEFT ROTOR SURF WAVES WAVES2".split()
    e.wu32(0x896C00, len(kinds))
    for _ in range(count):
        phases = [f32(rnd.uniform(0, 1) if k in ("ARROWSLEFT", "ROTOR") else rnd.uniform(0, 40) if k == "SURF" else -rnd.uniform(0, 1)) for k in kinds]
        step = f32(rnd.choice([0.0, 0.0166, 0.0083, rnd.uniform(0, 0.1)]))
        for i, phase in enumerate(phases):
            e.wu32(0x896C04 + 0x4C * i, i + 1)
            e.wf32(0x896C08 + 0x4C * i, phase)
        e.call(0x464260, stack=[e.f(step)])
        for i, (kind, phase) in enumerate(zip(kinds, phases, strict=True)):
            m = e.rf32(0x896C10 + 0x4C * i, 16)
            after = e.rf32(0x896C08 + 0x4C * i)
            lines.append(f"motion {kind} {bits(phase, step)} = {bits(m[0], m[4], m[8], m[1], m[5], m[9], after)}")
    open(out, "w").write("\n".join(lines) + "\n")
    seen = [x for x in lines if x.startswith(("sphere", "box"))]
    print(len(lines), "lines,", sum(x.endswith("1") for x in seen), "of", len(seen), "seen")


if __name__ == "__main__":
    main()
