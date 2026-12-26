#!/usr/bin/env python3
"""Corners of the flares that the ORIGINAL gives to Direct3D 9: test data for fr3-render.

  venv/bin/python render-world_flare_corners.py SNAPSHOT OUTPREFIX COUNT [--seed S]
Cameras near the cars of a race snapshot, half of them turned to the sun; lamps of the cars are lit at random (render-cars_draws.py). Each picture is drawn twice, since how visible a
flare is comes from the picture before; the emulator's graphics card sees all of them. OUTPREFIX_<i>.txt is a scene file with the lines
  corner X Y Z RHW        of every triangle of the lamps of cars, the sun and its rings, in the order of the calls"""

import importlib.util
import math
import os
import random
import sys

H = os.path.dirname(os.path.abspath(__file__))
_s = importlib.util.spec_from_file_location("cars", f"{H}/render-cars_draws.py")
cars = importlib.util.module_from_spec(_s)
_s.loader.exec_module(cars)
VIEW, NEXT = cars.VIEW, cars.NEXT


def corners(log):
    """The corners of the draws of 0x446520 and 0x447510."""
    out, wanted, order = [], 0, []
    for line in log:
        words = line.split()
        if line.startswith("DRAW"):
            calls = line.split("<-")[1].split()
            wanted = 0
            if "4467c9" in calls or "447627" in calls:
                count = int(next(w for w in words if w.startswith("count"))[5:])
                rings = "447627" in calls
                # two triangles for each four corners: the index buffer of 0x445a3f
                wanted = 2 * count if rings else 3 * count
                order = [q * 4 + i for q in range(count // 2) for i in (0, 1, 2, 0, 2, 3)] if rings else range(wanted)
                have = []
        elif words and words[0] == "v" and wanted:
            have.append("corner " + " ".join(words[1:5]))
            if len(have) == wanted:
                out += [have[i] for i in order]
                wanted = 0
    assert not wanted, "a draw without all of its corners"
    return out


def main():
    a = sys.argv[1:]
    seed = 1
    if "--seed" in a:
        i = a.index("--seed")
        seed = int(a[i + 1])
        del a[i : i + 2]
    snap, out, count = a[0], a[1], int(a[2])
    rnd = random.Random(seed)
    cars.world.exact()
    cars.trace.Tracer.vert = lambda t, p, stride: t.fl(p, 4) + " |"
    cars.trace.Tracer.nvert = 6 * 40
    t = cars.trace.Tracer(snap, None)
    e, m = t.e, cars.Memory(t.e.r)
    e.wu32(0x81F608, 0)
    cars.name_textures(t)
    cars.world.processor_angles(e)
    e.hook(0x4DCA60, lambda e: 0)
    e.save()
    state = dict(t.state)
    players = [p for p in range(2) if e.ru32(VIEW + p * NEXT)]
    # the direction of the sunlight in the sky (0x465440)
    for number in range(count):
        e.restore()
        t.log.clear()
        cars.shake(e, rnd)
        for p in players:
            v = VIEW + p * NEXT
            _, o, _, _ = rnd.choice(list(m.slots()))
            car = e.rf32(o + 0x40, 3)
            sun = e.rf32(0x894DEC, 3)
            far = rnd.choice([4, 6, 12, 30, 100])
            angle = rnd.uniform(-math.pi, math.pi)
            place = [car[0] - far * math.sin(angle), car[1] + rnd.uniform(0.5, 0.4 * far), car[2] - far * math.cos(angle)]
            angles = [angle + rnd.uniform(-0.3, 0.3), rnd.uniform(-0.3, 0.2), rnd.choice([0, 0, rnd.uniform(-1, 1)])]
            if rnd.random() < 0.5:
                to = [s - x for s, x in zip(sun, place, strict=True)]
                angles[0] = math.atan2(to[0], to[2]) + rnd.uniform(-0.6, 0.6)
                angles[1] = math.atan2(to[1], math.hypot(to[0], to[2])) + rnd.uniform(-0.4, 0.4)
            for x in (v, v + cars.world.REFLECTION):
                e.wf32(x + 0x258, *cars.world.camera(angles, place))
            e.wf32(v + 0x2B4, cars.pictures.radians(rnd.choice([70, 70, rnd.uniform(15, 70), rnd.uniform(70, 110)])))
        e.hook(0x514AC0, lambda e: 0, pop=4)
        e.call(0x516900)
        cars.frame(t, state)
        lines, _ = cars.frame(t, state)
        found = corners(t.log)
        open(f"{out}_{number}.txt", "w").write("\n".join(lines + found) + "\n")
        print(f"{out}_{number}", len(found), "corners", flush=True)
        if os.environ.get("KEEP_LOG"):
            open(f"{out}_{number}.log", "w").write("\n".join(t.log))


if __name__ == "__main__":
    main()
