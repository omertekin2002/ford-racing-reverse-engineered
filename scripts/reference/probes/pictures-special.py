#!/usr/bin/env python3
"""Whole pictures of the special modes out of the RUNNING original, with everything on: cars, HUD, tokens, gates, racing line, markers, banners, streaks, blur.
A pilot drives the humans (sim-modes-special_whole.py). Every now and then, and whenever the rules have counted something, a few pictures one after the other.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY pictures-special.py N OUTDIR [--size 640x480] [--every 400] [--most 12] [--ticks 6000] [--gap 25] RACE[:every=N][:most=N][:ticks=N][:gap=N][:warm=N][:intro=1] ...
RACE of RACES here or there; the options behind a name are for this race.
  $PY pictures-special.py thin DIR OUT RACE:TICK[,TICK..] ...     what the crate keeps of a DIR: the warm-up of these pictures, and every 16th pixel of them
For each race OUTDIR/RACE.bin (world_dump image: state "TICK" after each of these ticks), RACE_TICK.png the picture made of
it, RACE_TICK.txt the scene file (render-world_pictures.py) and what the HUD takes from the profile. The first --warm pictures of each group have no .png: blur,
flares and wheels need them. The test pictures-special.rs of fr3-render draws the same states (FR3_SPECIAL=OUTDIR)."""

import argparse
import importlib.util
import os
import shutil
import struct
import sys
import zlib
from typing import NamedTuple

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
WARM, SHOTS = 3, 2


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


whole, pictures = load("sim-modes-special_whole"), load("render-world_pictures")
MORE = dict(
    overtake_snow=dict(track="ALASBF", car="F150", mode="OVERTAKE", ai=5, difficulty=2),
    drafting_jap=dict(track="JAPBF", car="COBRA", mode="DRAFTING", ai=5, difficulty=1),
    raceline_jap=dict(track="JAPAF", car="COBRA", mode="RACELINE", laps=2, ai=5, difficulty=1),
    seconds_flor=dict(track="FLORB", car="COBRA", mode="SECONDS_OUT", laps=1, ai=0, difficulty=1),
    skills_flor=dict(track="FLORB", car="COBRA", mode="DRIVING_SKILLS", laps=1, ai=0, difficulty=1),
    boost_split=dict(track="FLORC", car="COBRA", p2="F150", mode="RACING_BOOST", laps=2, ai=4, flow=3, difficulty=2),
    racing_split=dict(track="JUNGC", car="BRONCO_66", p2="F150", mode="RACING", laps=2, ai=4, flow=3, difficulty=2),
)
whole.RACES.update(MORE)
# what the rules count: a change is a moment worth a picture
COUNTERS = {
    whole.OVERTAKE: (0x8E1224, 0x8E1234),
    whole.DRAFTING: (0x8E1090,),
    whole.RACELINE: (0x8E12B0,),
    whole.RELAY: (0x8E1354, 0x8E1358, 0x8E1308, 0x8E130C),
    whole.SKILLS: (0x8E1598,),
    whole.SECONDS: (0x8E1378,),
}


class Result(NamedTuple):
    eax: int
    edx: int
    st0: float


class Live:
    """The running game with the calls of trace.Sim that the pilot uses."""

    def __init__(s, g):
        s.g = g

    def __getattr__(s, name):
        return getattr(s.g, name)

    def call(s, fn, **k):
        return Result(*s.g.call(fn, **k))


def queue(g, names):
    """The messages of the HUD (0x52d300 draws them), which World::load does not read: the present step of each item, list of pictures first."""
    out = [f"#start {g._u(0x8FA7A0)} {g._u(0x8FA7A4)}"]
    for head in (0x8FBB2C, 0x8FBB28):
        i = g._u(head)
        while i:
            flags = g.rd(i, 16)
            scale = g._u(i + 0x30)
            y, dy, x, dx = g._f(scale + 4, 4) if flags[9] else (1.0, 0.0, 1.0, 0.0)
            if flags[4]:
                text = g._u(i + 0x34)
                what = "TEXT %d" % g._u(text)
                words = g.rd(text + 0x10, 256).decode("utf-16le", "replace").split("\0")[0]
            else:
                what, words = "PICTURE %s" % names[g._u(i + 0x50)], ""
            numbers = [*g._f(i + 0x10, 2), g._f(i + 0x18), g._f(i + 0x1C), *(g._f(i + 0x20, 2) if flags[10] else (0.0, 0.0)), x, dx, y, dy]
            out.append(
                f"#item {what} {g._u(i + 0x40)} {g._u(i + 0x44):x} " + " ".join(repr(v) for v in numbers)
                + " %d %d %d %d %x %x|%s" % (flags[9], flags[7], flags[8], flags[11], g._u(i + 0x48), g._u(i + 0x4C), words)
            )  # fmt: skip
            i = g._u(i + 0x54)
    return "\n".join(out) + "\n"


def slots(g):
    """What an image does not have of the cars of the views (0x8f4680): where the bounce of the marker over each car stands, which drawing moves on, and the
    opacity in both views."""
    out = ""
    for slot in range(0x8F4680, 0x8F4680 + 0x13C * g._u(0x8F6E5C), 0x13C):
        for k, c in enumerate(g.cars()):
            if g._u(g._u(slot + 8) + 4) == c[2]:
                out += "#slot %d %r %r %r\n" % (k, *g._f(slot + 0x130, 3))
    return out


def draw(g):
    """A picture as FR3AddOns makes it between two ticks (P:19b0, P:8590): cars, cameras and HUD of the newest tick. The loop of the exe itself draws the 3D
    scene before a tick and the HUD after it."""
    g.call(0x5257E0, eax=1)
    g.call(0x40C380)
    g.call(0x5257E0, eax=2)
    g.call(0x40C390)
    g.call(0x412A00)  # to the back buffer


def capture(g, name, out, a):
    from world_dump import Dump

    wh = tuple(map(int, a.size.split("x")))
    names = load("hud_draw").pics()
    whole.load(g, name)
    track = g.rd(0x894BEC, 32).split(b"\0")[0].decode().upper()
    if a.intro:
        name += "_intro"
    else:
        g.wait_go(timeout=400)
    if name.startswith("overtake_split") and not a.intro:
        g.wr(0x531E70, b"\x55")  # banners come back: only that before the HUD exists crashes the game
    # wait_go has stepped with drawing
    g.scripted(True, draw=False)
    s = Live(g)
    flow = g._u(whole.FLOW)
    mode = g._u(flow + 0x30)
    s.grid = [g._u(c[1] + 0xC) for c in g.cars()]
    s.data = [g._u(c + 4) for c in s.grid]
    s.tokens = whole.tokens(s) if mode == whole.SECONDS else []
    win = "win" in name or mode in (1, 2)
    pilots = [whole.Pilot(s, mode, seed, win) for seed in (1, 2)]
    split = g._u(flow + 0xB90) == 3
    held, dump = {}, None
    running = 6 if a.intro else 3

    def drive(t):
        for i, c in enumerate(g.cars()):
            if a.intro or g._u(c[2] + 0x11C) != 5:
                continue
            player = g._u(g._u(s.call(g._u(0x8DE8D0 + 0x68 * g._u(s.grid[i])), eax=s.grid[i], edx=4).eax + 4) + 0x28)
            if t % 4 == 0 or i not in held:
                held[i] = pilots[player].drive(i)
            throttle, brake, steer, boost = held[i]
            if mode == 2:
                boost = t % 200 > 100
            g.controls(c, throttle=throttle, brake=brake, steer=steer, boost=boost)
        g.step(1)

    def key():
        words = [g._u(x) for x in COUNTERS.get(mode, ())]
        return words + [g._u(x + 0x1F4) for x in s.data] + [g._u(flow + 0xC10)]

    was, due, groups, t = key(), 20, 0, 0
    now = was
    before, lively = None, 0
    g.every_step_draws()
    # then the pages of the results lie over the race
    while t < a.ticks and groups < a.most and now[-1] == running:
        if a.intro and t >= 260:
            g.skip_intro()
        if t >= due:
            if mode == whole.DRAFTING:
                g.wf(0x8E10A4, 0.0)  # the distance line is written anew: an image does not have the text
            for k in range(a.warm + SHOTS):
                if dump is None:
                    tmp = f"{out}/{name}.snap"
                    g.snapshot(tmp)
                    dump = Dump(tmp)
                    shutil.rmtree(tmp)
                dump.state(str(t), g.rd)
                messages = queue(g, names) + "#sun %r %r %r\n" % g._f(0x894DEC, 3)
                g.drawing(True)
                draw(g)
                g.drawing(False)
                # after it: the animations go on while a picture is made
                text = pictures.scene_text(g.rd, track, wh, players=1 + split)
                profile = 0x8D9960 + g._u(0x8D9830) * 0x1DC
                text += f"#hud {g._u(profile + 0xF4)} {g._u(profile + 0xE8)}\n" + messages + slots(g)
                open(f"{out}/{name}_{t}.txt", "w").write(text)
                if k >= a.warm:
                    seen = g.presented(f"{out}/{name}_{t}.png")[2]
                    assert seen != before, f"tick {t} was not drawn"
                    before = seen
                drive(t)
                t += 1
            groups += 1
            due = t + a.every
            print("  ", name, t, [round(g._f(x + 0x64), 3) for x in s.data], key(), flush=True)
            was = now = key()
            continue
        if t < lively:
            g.drawing(True)
            draw(g)
            g.drawing(False)
        drive(t)
        t += 1
        now = key()
        if now != was:
            lively = t + a.gap  # the flying numbers move only while they are drawn
            due = min(due, t + a.gap)
        was = now
    dump.save(f"{out}/{name}.bin")
    g.every_step_draws(False)
    g.scripted(False)


def thin(folder, out, wanted):
    from PIL import Image
    from world_dump import Dump

    os.makedirs(out, exist_ok=True)
    for spec in wanted:
        name, _, ticks = spec.partition(":")
        ticks = [int(t) for t in ticks.split(",")]
        with open(f"{folder}/{name}.bin", "rb") as f:
            image = zlib.decompress(f.read()[4:])
        count, at = struct.unpack_from("<I", image, 8)[0], 12
        memory, states = {}, []
        for i in range(count):
            n = struct.unpack_from("<I", image, at)[0]
            tick = int(image[at + 4 : at + 4 + n])
            at += 4 + n
            segments = struct.unpack_from("<I", image, at)[0]
            at += 4
            now = {k: bytearray(v) for k, v in memory.items()}
            for _ in range(segments):
                start, size = struct.unpack_from("<II", image, at)
                piece = image[at + 8 : at + 8 + size]
                at += 8 + size
                if i == 0:
                    memory[start] = piece
                    now[start] = piece
                    continue
                home = next(k for k, v in memory.items() if k <= start < k + len(v))
                now[home][start - home : start - home + size] = piece
            if any(t - 5 < tick <= t for t in ticks):
                states.append((tick, now))
        kept = Dump.__new__(Dump)
        kept.ranges = [(k, len(v)) for k, v in memory.items()]
        kept.states = [(str(tick), [bytes(now[k]) for k in memory]) for tick, now in states]
        kept.save(f"{out}/{name}.bin")
        for t, _ in states:
            shutil.copy(f"{folder}/{name}_{t}.txt", out)
        for t in ticks:
            whole_one = Image.open(f"{folder}/{name}_{t}.png").convert("RGB")
            small = Image.new("RGB", (whole_one.width // 4, whole_one.height // 4))
            small.putdata([whole_one.getpixel((4 * x + y % 4, 4 * y + x % 4)) for y in range(small.height) for x in range(small.width)])
            small.save(f"{out}/{name}_{t}.png", optimize=True)


def main():
    from navigate import Game

    if sys.argv[1:2] == ["thin"]:
        return thin(sys.argv[2], sys.argv[3], sys.argv[4:])
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("number", type=int)
    p.add_argument("out")
    p.add_argument("races", nargs="+")
    p.add_argument("--size", default="640x480")
    p.add_argument("--every", type=int, default=400)
    p.add_argument("--most", type=int, default=12)
    p.add_argument("--ticks", type=int, default=6000)
    p.add_argument("--gap", type=int, default=25)
    p.add_argument("--warm", type=int, default=WARM, help="the boost blur feeds on so many pictures before that 3 are not enough: 45")
    p.add_argument("--intro", action="store_true", help="from the loaded race over intro (cut off after 260 ticks) and countdown to GO instead; take --every 40 --most 14")
    options = a = p.parse_args()
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    left = list(a.races)
    while left:
        with Game(a.number, size=a.size, ttl=6000) as g:
            g.unlock_all()
            while left:
                name, *own = left.pop(0).split(":")
                own = dict(o.split("=") for o in own)
                a = argparse.Namespace(**dict(vars(options), **{k: int(v) for k, v in own.items()}))
                try:
                    capture(g, name, out, a)
                    print(name, "done", flush=True)
                except Exception as x:
                    print("FAILED", name, repr(x), flush=True)
                    break


if __name__ == "__main__":
    main()
