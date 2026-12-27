#!/usr/bin/env python3
"""Pictures of races with cars from the running ORIGINAL, each with the scene file for the same picture by fr3-render.

  render-cars_live.py N OUTDIR SCENARIO[@snapshot] ... [--count C] [--seed S] [--size 640x480]
For each scenario (see SCENARIOS) OUTDIR/SCENARIO_i.png and .txt; with @snapshot also OUTDIR/SCENARIO.snap for render-cars_draws.py.
The race stands still some seconds after GO: the main loop goes on drawing, but no tick passes (0x4f90f0 answers 0). Off: skid marks, particles, HUD, streaks,
blur, markers, animations. Every picture has a random camera near a car and random lamps, flames, opacities, wheels and light areas as render-cars_draws.py."""

import importlib.util
import math
import os
import random
import struct
import sys
import time

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


pictures = load("render-world_pictures")
VIEW, NEXT, STATE, STATE_SIZE = 0x8F3600, 0x840, 0x8ECF88, 0x31C
SCENARIOS = {
    # night with lamps; suspension arms, spoiler, flames, the model with the most lamps
    "japaf": dict(track="JAPAF", car="EX", ai=["GT90", "INDIGO", "CHAMP_CAR", "SUPERCHIEF", "AUDI_R8"]),
    # day, models with parts that are drawn twice
    "florc": dict(track="FLORC", car="DISCO3", ai=["FREEL2", "GT90", "EX", "COBRA", "FORD_GT"]),
    # weak reflections
    "desa": dict(track="DESA", car="INDIGO", ai=["COBRA", "MUSTANG_GT03", "FORD_GT", "GT90", "SUPERCHIEF"]),
    # two players
    "split": dict(track="JUNGC", car="COBRA", p2="FORD_GT", flow=3, ai=0),
    # two players who look at the sun, or under it
    "split-sun": dict(track="FLORC", car="F150", p2="GT90", flow=3, ai=0),
    # a ghost
    "ghost": dict(challenge="TRACK_1"),
}


def draws_module():
    """The car lines of render-cars_draws.py without its emulator."""
    source = open(f"{H}/render-cars_draws.py").read()
    start = source.index("SLOTS, SLOT, COUNT")
    names = {"struct": struct}
    exec(compile(source[start : source.index("def name_textures")], "render-cars_draws.py", "exec"), names)
    return names


def shake(g, m, rnd):
    """Random inputs of 0x4dc1e0 for every car, which poses the parts in each picture."""
    for s, _, entity, d in m.slots():
        for v in range(2):
            g.wf(d + 0x23C + 4 * v, 1.0)
            g.wf(s + 0x134 + 4 * v, rnd.choice([1.0, 1.0, 1.0, rnd.random()]))
        if g._u(entity) != 4:
            continue
        st = STATE + STATE_SIZE * (g._u(d + 0xE) >> 16)
        g.wf(st + 0x240, *[rnd.uniform(-0.15, 0.1) for _ in range(4)])
        g.wf(st + 0x250, *[rnd.uniform(-0.6, 0.6) for _ in range(2)], 0.0, 0.0)
        g.wf(st + 0x260, *[rnd.uniform(-0.1, 0.1) for _ in range(4)])
        g.wf(st + 0x270, 0.0, 0.0, 0.0, 0.0)
        g.wf(st + 0x2F8, rnd.choice([0.0, rnd.uniform(0.04, 0.16)]))
        points = g._u(g._u(g._u(d + 0xC0)) + 0x9C)
        for w in range(4):
            g.wf(g._u(points + 0x10C * w + 0x100) + 0xC4, rnd.uniform(-400, 400))
        drive = g._u(d + 0xC0)
        g.wr(drive + 0x11, struct.pack("<b", rnd.choice([-1, 1, 3])))
        g.wf(drive + 0x34, rnd.choice([0.0, 1.0]))
        g.wr(d + 0x210, bytes([rnd.choice([0, 1])]))
        angle = rnd.uniform(0, 0.5)
        for i in range(g.rd(d + 0x20C, 1)[0]):
            g.wf(g._u(g._u(d + 0x318) + 4 * i) + 0x24, angle)


def near_car(m, rnd, sun=None):
    """A camera that looks at a car; with `sun` in the direction of the sun, which then stands this many halves of the picture's height over its middle."""
    _, o, _, _ = rnd.choice(list(m.slots()))
    car = m.f(o + 0x40, 3)
    angle, far = rnd.uniform(-math.pi, math.pi), rnd.choice([3.5, 4, 5, 6, 9, 15])
    up = rnd.uniform(0.6, 0.35 * far + 0.4)
    yaw, pitch = angle + rnd.uniform(-0.1, 0.1), -math.atan2(up - 0.5, far)
    if sun is not None:
        x, y, z = m.f(0x894DFC, 3)
        angle = math.atan2(-x, -z) + rnd.uniform(-0.3, 0.3)
        yaw, pitch = angle, math.asin(-y) - math.atan(sun * 0.375 * math.tan(math.radians(35)))
    sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
    place = [car[0] - far * math.sin(angle), car[1] + up, car[2] - far * math.cos(angle)]
    return struct.pack("<16f", cy, 0, -sy, 0, -sy * sp, cp, -cy * sp, 0, sy * cp, sp, cy * cp, 0, *place, 1)


def unfinished(g):
    """Whether the last picture used a pixel count that is none (0x447630)."""
    table = g.rd(0x805560, 0x14 * 0x100)
    counts = (struct.unpack_from("<2I", table, i * 0x14 + 0xC) for i in range(0x100))
    return any(count > max(total, 1) for count, total in counts)


def ghost_laps(g):
    """Drives a lap for the ghost and stands beside the road (sim-track_ghost_live.py)."""

    def step(ticks):
        for _ in range(ticks):
            g.controls(g.cars()[0], throttle=0.6)
            g.step(1)

    for _ in range(1500):
        step(1)
        if g._f(g.cars()[0][2] + 0x64) > 0.004:
            break
    step(200)
    v = g.cars()[0][2]
    count = g._u(g._u(0x8F9E30) + 0x94)
    k = int(g._f(v + 0x64) // 1)
    u = struct.unpack("<f", struct.pack("<f", (count - 1) / count))[0]
    g.wr(v + 0x12, struct.pack("<h", count - 1))
    g.wf(v + 0x64, k + u, u, k + u, u)
    step(30)
    c = g.cars()[0]
    g.place(c, g._f(c[2] + 0x64) // 1 + 0.0035, 5.0)
    step(130)


def main():
    from navigate import Game

    a = sys.argv[1:]

    def opt(name, default):
        if name not in a:
            return default
        i = a.index(name)
        v = a[i + 1]
        del a[i : i + 2]
        return v

    count, seed, size = int(opt("--count", 6)), opt("--seed", "1"), opt("--size", "640x480")
    n, out = int(a[0]), a[1]
    os.makedirs(out, exist_ok=True)
    names = draws_module()
    wh = tuple(map(int, size.split("x")))
    for spec in a[2:]:
        name, _, snap = spec.partition("@")
        s = dict(SCENARIOS[name])
        track = s.pop("track", None)
        try:
            with Game(n, size=size) as g:
                m = names["Memory"](g.rd)
                g.unlock_all()
                if "challenge" in s:
                    g.challenge(s["challenge"])
                    g.scripted()
                    track = g.rd(0x894BEC, 32).split(b"\0")[0].decode().upper()
                else:
                    g.race(track, laps=3, **s)
                # quicker in large windows
                g.drawing(False)
                g.wait_go()
                g.handover()
                g.freeze()
                if name == "ghost":
                    # a target that no lap beats: the race goes on (0x4f6590)
                    g.wf(0x8E1620, 0.0)
                    # its banner needs the HUD, which has not been drawn yet
                    g.wr(0x4F0DE0, b"\xc2\x08\x00")
                    ghost_laps(g)
                else:
                    for _ in range(100):
                        for c in g.cars():
                            g.controls(c, throttle=0.7)
                        g.step(1)
                g.freeze()
                g.drawing(True)
                if snap:
                    g.snapshot(f"{out}/{name}.snap")
                data = pictures.install(g)
                pictures.off(g, "skids", "particles", "streaks", "blur", "markers", "hud")
                g.step(2)
                pictures.off(g, *pictures.ANIMATE)
                g.wr(0x4F90F0, b"\x31\xc0\xc3")
                rnd = random.Random(f"{seed} {name}")
                players = 2 if "p2" in s else 1
                last = None
                for i in range(count):
                    shake(g, m, rnd)
                    fovs = [pictures.radians(rnd.choice([70, 50, 35])) for _ in range(players)]
                    over = [None, None]
                    if name == "split-sun":
                        fovs = [pictures.radians(70)] * 2
                        over = [rnd.uniform(-1, 1) if i % 3 else 5.0, rnd.uniform(-0.9, 3.1)]
                    for p in range(players):
                        pictures.aim(g, p, near_car(m, rnd, over[p]), fovs[p])
                    for _ in range(3):
                        g.step(3)
                        time.sleep(0.5)
                    # a flare whose occlusion query is not finished gets a random word for its count and shines through everything; the window may show an older picture
                    clean = 0
                    for _ in range(120):
                        clean = 0 if unfinished(g) else clean + 1
                        if clean == 8:
                            break
                        g.step(1)
                        time.sleep(0.2)
                    else:
                        print(name, i, "has flares with a count that is none", flush=True)
                    # under load the window can lag behind the game
                    for _ in range(30):
                        g.shot(f"{out}/{name}_{i}.png")
                        picture = open(f"{out}/{name}_{i}.png", "rb").read()
                        if picture != last:
                            break
                        g.step(1)
                        time.sleep(1)
                    if picture == last:
                        print(name, i, "left out: the window still shows the picture before", flush=True)
                        os.remove(f"{out}/{name}_{i}.png")
                        continue
                    last = picture
                    text = pictures.scene_text(g.rd, track, wh, 0, data, players, fovs)
                    lines = names["view_lines"](m, players, lambda f, a, d: g.call(f, eax=a, edx=d)[0]) + names["car_lines"](g.rd)
                    centres = []
                    for p in range(players):
                        # the hook has taken the car from the view: cells about the camera
                        centres.append("centre " + " ".join(repr(x) for x in g._f(data + p * NEXT + 0x30, 3)))
                    open(f"{out}/{name}_{i}.txt", "w").write(text + "\n".join(lines + centres) + "\n")
                    print(name, i, flush=True)
        except Exception as x:
            print("FAILED", name, repr(x), flush=True)


if __name__ == "__main__":
    main()
