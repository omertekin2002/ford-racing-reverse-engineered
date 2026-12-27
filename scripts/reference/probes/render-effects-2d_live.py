#!/usr/bin/env python3
"""Pictures of the ORIGINAL with the effects of a race, each with the scene files and the memory image that fr3-render needs to draw the same.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY render-effects-2d_live.py N OUTDIR [--size 640x480] [--cars] [NAME[@] ...]      NAME of SCENES; with @ also a snapshot OUTDIR/NAME.snap (700 MB: delete it)
For each name: OUTDIR/NAME.png (the last of FRAMES frames), NAME.bin (world_dump image: states "0" .. of the ticks that were drawn) and NAME_0.txt .. (scene files of
render-world_pictures.py, with the camera that the frame had). Cars, their shadows and lamps and the HUD are switched off, track animations stand still. With --cars only the HUD is off, and the files are called NAME_cars."""

import importlib.util
import math
import os
import shutil
import struct
import sys

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
FRAMES = 5
FLAME, STREAKS = 0x220, 0x8F7070


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


# race, script of controls, what is written before each of the drawn ticks: strength of the boost flame, of the speed streaks
WALL = "0:t=1,900:s=0.5,960:s=0,1020:s=0.3,1060:s=0"
SCENES = dict(
    snow=(dict(track="ALASBF", car="F150"), "0:t=1,200:s=0.4,240:s=-0.5", 270, {}),
    leaves=(dict(track="ENGAF", car="COBRA"), "0:t=1", 80, dict(near_leaves=1)),
    smoke=(dict(track="JAPBF", car="COBRA"), "0:t=1,200:s=1;h=1;t=0", 245, {}),
    boost=(dict(track="JAPBF", car="COBRA"), "0:t=1", 150, dict(flame=1.0)),
    grass=(dict(track="PACCF", car="F150"), "0:t=1,120:s=0.6,170:s=0", 260, {}),
    streaks=(dict(track="OVAL1F", car="COBRA", mode="DRAFTING", laps=3), "0:t=1", 200, dict(streaks=0.8)),
    line=(dict(track="JAPAF", car="COBRA", mode="RACELINE"), "0:t=1", 200, {}),
    sparks=(dict(track="OVAL1F", car="FORD_GT"), WALL, 1075, {}),
    chimney=(dict(track="JAPCR", car="COBRA", mode="RACING_BOOST"), "0:t=1", 60, {}),
    split=(dict(track="JAPAF", car="COBRA", p2="MUSTANG_GT03", ai=0, flow=3), "0:t=1,150:s=1;h=1", 200, dict(flame=0.6)),
    split_boost=(dict(track="FLORC", car="COBRA", p2="F150", ai=2, flow=3), "0:t=1,120:s=0.6,160:s=-0.4;h=1", 200, dict(flame=0.6)),
    fire=(dict(track="PACBF", car="COBRA"), "0:t=1,200:s=1;h=1;t=0", 245, {}),
    slipstream=(dict(track="PACAF", car="FORD_GT", mode="DRAFTING"), "0:t=1", 330, dict(streaks=0.5)),
    relay=(dict(track="OVAL1F", car="COBRA", p2="MUSTANG_GT03", mode="RELAY", flow=3, ai=0), "0:t=1", 330, dict(streaks=1.0)),
    names=(dict(track="JAPBF", car="COBRA", ai=5), "0:t=0.35", 60, dict(names=["Shuffle", "BOB", "A. Driver", "Ann-Marie 07", "x"])),
    spray=(dict(track="JUNGC", car="BRONCO_66"), "0:t=1", 500, {}),
)


def draw_with_names(g, names):
    """A picture of the race as if it were one between computers and all other cars had drivers there: their names hang over them. Only while it is drawn.
    Returns the poses that these cars had in the picture: that of the car of another computer is not the one of its body."""
    flow, cars = g._u(0x5917B4) + 0xB90, g.cars()[1:]
    before = [(flow, g._u(flow))] + [(c[2] + 0x11C, g._u(c[2] + 0x11C)) for c in cars]
    g.w32(flow, 6)
    for c, name in zip(cars, names, strict=True):
        g.w32(c[2] + 0x11C, 3)
        g.wr(c[2] + 0x1B8, name.encode("utf-16le") + bytes(2))
    g.call(0x5257E0, eax=1)
    g.call(0x412A00)  # to the back buffer
    for address, value in before:
        g.w32(address, value)
    poses = []
    for slot in range(0x8F4680, 0x8F4680 + 0x13C * g._u(0x8F6E5C), 0x13C):
        for k, c in enumerate(cars, 1):
            if g._u(g._u(slot + 8) + 4) == c[2]:
                m = [x for r in range(4) for x in g._f(g._u(slot) + 0x10 + 16 * r, 3)]
                poses.append(f"pose {k} " + " ".join(map(repr, m)) + "\n")
    assert len(poses) == len(cars)
    return "".join(poses)


def capture(g, name, out, wh, snap, cars):
    from trace import script
    from world_dump import Dump

    pictures = load("render-world_pictures")
    race, controls, ticks, extra = SCENES[name]
    name += "_cars" * cars
    race = dict(dict(laps=2, ai=3), **race)
    g.unlock_all()
    g.race(race.pop("track"), **race)
    track = g.rd(0x894BEC, 32).split(b"\0")[0].decode().upper()
    g.wait_go(timeout=400)
    g.scripted(True, draw=False)
    humans = [c for c in g.cars() if g._u(c[2] + 0x11C) == 5]
    if extra.get("near_leaves"):
        boxes = [g._f(0x89B2F0 + 128 * i + 0x10, 3) for i in range(g._u(0x590680))]
        def far(u):
            m = struct.unpack("<16f", pictures.camera_at(g, u))
            return min(math.dist(m[12:15:2], b[::2]) for b in boxes)
        u = min((i / 400 for i in range(400)), key=far)
        g.place(humans[0], u - 0.006, speed=25.0)
    ctl = script(controls)
    for i in range(ticks):
        for c in humans:
            g.controls(c, **ctl(i))
        g.step(1)
    g.drawing(True)
    g.every_step_draws()
    hidden = ["hud"] if cars else ["car_shadows", "ground_shadows", "cars", "lamps", "hud"]
    pictures.off(g, *hidden)
    pictures.off(g, *pictures.ANIMATE)
    # the first step after the change of the clock is not drawn
    g.step(3)
    tmp = f"{out}/{name}.snap"
    g.snapshot(tmp)
    dump, views = Dump(tmp), 2 if race.get("flow") == 3 else 1
    if not snap:
        shutil.rmtree(tmp)
    before = None
    for i in range(FRAMES):
        for c in humans:
            g.controls(c, **ctl(ticks + i))
            if "flame" in extra:
                g.wf(c[2] + FLAME, extra["flame"])
        if "streaks" in extra:
            g.w32(STREAKS, 1, 0xFFFFFFFF)
            g.wf(STREAKS + 8, extra["streaks"])
        # The picture is drawn at the start of a step.
        dump.state(str(i), g.rd)
        text = pictures.scene_text(g.rd, track, wh, players=views)
        for p in range(views):
            v = pictures.VIEW + p * 0x840
            q = g._u(v + 0x298)
            text += "centre " + " ".join(repr(x) for x in g._f(q + 0x30 if q else v + 0x288, 3)) + "\n"
        text += "".join(f"name {k} {n}\n" for k, n in enumerate(extra.get("names", []), 1))
        if "names" in extra:
            text += draw_with_names(g, extra["names"])
        else:
            g.step(1)
        open(f"{out}/{name}_{i}.txt", "w").write(text)
        picture = g.presented(f"{out}/{name}_{i}.png")[2]
        assert picture != before, f"frame {i} was not drawn"
        before = picture
        if "names" in extra:
            g.step(1)
    dump.save(f"{out}/{name}.bin")
    pictures.off(g, *hidden, *pictures.ANIMATE, on=True)
    g.scripted(False)


def main():
    from navigate import Game

    a = sys.argv[1:]
    size = "640x480"
    if "--size" in a:
        i = a.index("--size")
        size = a[i + 1]
        del a[i : i + 2]
    cars = "--cars" in a
    a = [x for x in a if x != "--cars"]
    n, out = int(a[0]), os.path.abspath(a[1])
    os.makedirs(out, exist_ok=True)
    for name in a[2:] or SCENES:
        name, snap = name.rstrip("@"), name.endswith("@")
        try:
            with Game(n, size=size) as g:
                capture(g, name, out, tuple(map(int, size.split("x"))), snap, cars)
                print(name, "done", flush=True)
        except Exception as x:
            print("FAILED", name, repr(x), flush=True)


if __name__ == "__main__":
    main()
