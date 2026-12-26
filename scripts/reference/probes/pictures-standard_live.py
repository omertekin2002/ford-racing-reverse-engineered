#!/usr/bin/env python3
"""Whole races of the running ORIGINAL with everything on, drawn step by step, for rust/crates/fr3-play/tests/race_pictures.rs: the test makes the same race from the
files, drives it with the same controls, draws every step as the game does and compares the pictures.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY pictures-standard_live.py N OUTDIR [--size 640x480] [NAME ...]      NAME of SCENES, all without one
  $PY pictures-standard_live.py list
  $PY pictures-standard_live.py keep OUTDIR NAME TICK ...    test data: tests/data/race_pictures/ of fr3-play, up to the last TICK, pictures with 5 bits a colour
For each scene: OUTDIR/NAME.json (race, controls, events, ticks of the pictures), NAME.bin (world_dump images of the start and of each tick with a picture: the state
that it shows), NAME_TICK.png. Ticks count from the loaded race on; those of a scene count from GO.
Every step makes a picture, as effects, lens flares and boost blur go on from picture to picture. The plugin's own function draws them (P:8590, `addons-plugin.md` 3): 3D and HUD of
the newest step. (The exe's loop, `every_step_draws`, draws the HUD behind the tick and the 3D before it.) The pilot of sim-tick_races.py drives."""

import json
import os
import shutil
import struct
import sys
import importlib.util
import time
import zlib

H = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, H + "/..")
sys.path.insert(0, H)


def load(name):
    s = importlib.util.spec_from_file_location(name.replace("-", "_"), f"{H}/{name}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


races = load("sim-tick_races")
GO, OVER = 3, 1
WARM = 8  # pictures before one that is kept: flares and blur look back
KEYS = ("view", "behind")
CAMERA, UNITS, MAP = 0xEC, 0xF4, 0xE8
STEPS = tuple(range(-200, 0, 50)) + (2, 30, 60) + tuple(range(120, 3000, 60))


def scene(track, car, mode="RACING", style="clean", ticks=600, events=(), replay=None, intro=False, camera=3, units=2, whole=False, shots=STEPS, level=2, laps=2, ai=5, **more):
    race = dict(track=track, car=car, mode=mode, laps=laps, ai=ai, difficulty=level, **more)
    out = dict(replay=replay) if replay is not None else {}
    return dict(out, race=race, style=style, row=13, ticks=ticks, events=list(events), intro=intro, camera=camera, units=units, whole=whole, shots=[s for s in shots if s <= ticks])


# events, by tick after GO (numbers that single precision has exactly): view (key CHANGE_VIEW), behind 1 / 0 (key LOOK_BEHIND down, up), and those of sim-tick_races.py
VIEWS = [[t, "view"] for t in (121, 241, 361, 481, 540)]
BACK = [[90, "behind", 1], [130, "behind", 0], [210, "view"], [270, "view"], [330, "view"], [390, "view"], [450, "behind", 1], [500, "behind", 0]]
CRASH = [[120, "throw", 0, 9.0, 3.0, 0.0, 6000.0, 4000.0, 0.0], [260, "throw", 0, -6.0, 6.0, 9000.0, 0.0, 9000.0, 14.0]]


def finish(laps, at=150):
    """Player 1 just before the last line."""
    return [[at, "place", 0, laps - 0.015625, 0.0, 40.0]]


SCENES = dict(
    japan=scene("JAPBF", "COBRA", intro=True, events=VIEWS),
    snow=scene("ALASBF", "F150", style="wild", events=BACK),
    oval_out=scene("OVAL1F", "FORD_GT", "ELIMINATION", "slow", laps=4, ticks=1500, units=1, events=[[60, "place", 0, 0.6875, 0.0, 30.0]], shots=(10, 100, 250, *range(400, 1501, 100))),
    duel=scene("DTOWN1F", "SHELBY_GT500", "DUEL", "ram", ticks=480, ai=["GT90"], laps=1),
    night=scene("NTOWN1F", "MUSTANG_GTR", style="boost", camera=1, ticks=480),
    attack=scene("TMONZA", "FORD_GT", "TIMEATTACK", laps=3, ai=0, ticks=780, events=[[60, "place", 0, 0.984375, 0.0, 40.0], [300, "place", 0, 0.984375, 0.0, 40.0]]),
    desert=scene("DESB", "BRONCO_66", style="props", ticks=600, units=1),
    jungle=scene("JUNGC", "EXPLORER", flow=2, fr_type=3, ticks=600),
    bayou=scene("BAYAF", "46_CONVERTIBLE", camera=2, ticks=480),
    florida=scene("FLORB", "SUPERCHIEF", style="props", ticks=480),
    england=scene("ENGAF", "GT70", style="wild", ticks=600),
    pacific=scene("PACBF", "RANGER", style="wild", ticks=600, events=BACK),
    ice=scene("ICECR", "FOCUS_WRC", style="wild", ticks=480),
    river=scene("WATCF", "EQUATOR", ticks=480),
    beach=scene("BEACH3F", "2006_FORD_GT", ticks=420, events=CRASH),
    hollywood=scene("HWOOD1F", "MUSTANG_2005", ticks=360, camera=1),
    santa=scene("SANTA1R", "RS200", ticks=360, camera=2),
    topan=scene("TOPAN1F", "FPV_BOSS_290", ticks=360),
    hocken=scene("THOCKEN", "MCLAREN_F1_GTR", style="ram", ticks=600),
    springfield=scene("TSPRING", "CHAMP_CAR", ticks=360),
    freeway=scene("FWAY1F", "FOCUS_SVT", ticks=360, units=1),
    lamps=scene("ALASCF", "PUMA_RALLY", ticks=480, events=VIEWS),
    skid=scene("SKID2F", "THUNDERBIRD", style="spin", ticks=600),
    rock=scene("TROCK", "SHELBY_GR1", style="ram", ticks=480),
    fukuoka=scene("FUKUOKA", "GT90", ticks=420),
    sunrise=scene("SUN1F", "FALCON_XR8", ticks=360, events=CRASH),
    goal=scene("RIVER1F", "FR100", laps=1, ticks=600, events=finish(1)),
    replay=scene("JAPCF", "COBRA_1999", ticks=420, laps=1, replay=[[60, "view"], [130, "view"], [200, "view"], [300, "view"], [360, "view"], [420, "view"]]),
    replay_snow=scene("ALASAF", "F250SD", style="wild", ticks=420, replay=[]),
    replay_town=scene("NTOWN2R", "INDIGO", style="ram", ticks=420, replay=[]),
    # (the smoke of the exhausts begins where a car was drawn: the generator of the particles goes another way, so a track without dust)
    halfway=dict(scene("FUKUOKA", "PANOZ_GTR1", ticks=600, events=VIEWS), part=0.5),
ghost=scene("OVAL1F", "FORD_GT", "TIMEATTACK", laps=3, ai=0, ticks=1900, shots=range(1300, 1901, 50)),
    slow_oval=scene("OVAL1F", "FORD_GT", "ELIMINATION", "slow", laps=4, ticks=2000, units=1, events=[[60, "place", 0, -0.25, 0.0, 0.0]], shots=range(1000, 2001, 50)),
    # wide pictures
    wide_snow=scene("ALASCR", "ESCORT_RS_RALLY", style="boost", ticks=360),
    wide_bayou=scene("BAYC", "GALAXY_64", ticks=360, camera=1),
    wide_night=scene("NTOWN3F", "FOCUS_FR200", style="wild", ticks=360),
    wide_oval=scene("OVAL2", "TAURUS_STOCK_A", "ELIMINATION", laps=4, ticks=360, units=1),
    wide_desert=scene("DESCF", "PUMA_RALLY", style="wild", ticks=360, events=BACK),
    wide_duel=scene("SPRING", "GT90", "DUEL", "ram", ticks=360, ai=["INDIGO"], laps=1),
    wide_replay=scene("ICEAF", "BRONCO", style="wild", ticks=300, replay=[]),
    # the attract demo: the first one of the program is AM_1
    demo=dict(scene("ALASCF", "", ticks=700), race=dict(demo=True, difficulty=1)),
)


class Live:
    """The running game as the pilot wants it."""

    def __init__(s, g):
        s.g, s.numbers = g, None

    def __getattr__(s, name):
        return getattr(s.g, name)

    def call(s, *a, max_insn=0, **k):
        return s.g.call(*a, **k)


def plugin(g):
    """Address of FR3AddOns.asi."""
    with open(f"/proc/{g.pid()}/maps") as f:
        for line in f:
            if line.strip().lower().endswith("fr3addons.asi"):
                return int(line.split("-")[0], 16)
    raise RuntimeError("no plugin")


def own_pictures(g, on):
    """off: the plugin waits for the next step without drawing (P:bbfb). Its pictures would take the time that wheels, water and HUD go on by in the next one."""
    call = b"\xe8" + struct.pack("<i", 0x8590 - 0xBC00)
    g.patch(plugin(g) + 0xBBFB, call if on else b"\x90" * 5, b"\x90" * 5 if on else call)


def between(g, part):
    """The plugin makes one picture behind every step, whatever the clock says, with cars and cameras at this part of the way from the step before; None: as it was.
    (Later, at the gate, the places before the step are gone.) In the place of the arithmetic at P:85a9 and of the questions for the time at P:bb95 and P:bc00."""
    at, one = plugin(g) + 0x85A9, struct.pack("<I", plugin(g) + 0x38BF8)
    code = b"\x90" * 6 + b"\xf3\x0f\x10\x15" + one + b"\xc7\x04\x24" + struct.pack("<f", part or 0.0) + b"\xf3\x0f\x10\x1c\x24"
    code += b"\xe9" + struct.pack("<i", 0xBF - len(code) - 5)
    # the way that a thing can go in a step (P:2d20) follows the pace of the machine (P:b9a0), up to 150 m: here that of the row 13
    wait = plugin(g) + 0xB9A0
    if part is not None:
        g.kept, g.kept_wait = g.rd(at, len(code)), g.rd(wait, 5)
        g.wr(at, code)
        g.wr(wait, b"\x90" * 5)
        g.wr(plugin(g) + 0xC7F90, struct.pack("<q", 165000))
    else:
        g.wr(at, g.kept)
        g.wr(wait, g.kept_wait)
    g.patch(plugin(g) + 0xBB95, *(b"\xeb\x10", b"\x3b\x1d")[:: 1 if part is not None else -1])
    g.patch(plugin(g) + 0xBC00, *(b"\xeb\x03", b"\xe9\x3e")[:: 1 if part is not None else -1])


def drawing(g, on):
    """off: Direct3D draws no triangles, which takes nearly all the time of a picture. Everything that the game itself does for a picture still happens."""
    asi, methods = plugin(g), g._u(g._u(0x5B36F4)) + 4 * 81  # DrawPrimitive, DrawIndexedPrimitive and both for memory
    if on == g.drawn:
        return
    g.drawn = on
    if not hasattr(g, "methods"):
        g.methods = g.rd(methods, 16)
        stub = [b"\x31\xc0\xc2" + bytes([4 * n, 0]) for n in (7, 5, 9)]  # returns 0, takes the arguments
        g.wr(asi + 0x1A05, stub[0] + stub[1])  # between functions; P:1a00 is one for four arguments
        g.wr(asi + 0x1A18, stub[2])
    g.wr(methods, g.methods if on else struct.pack("<4I", *(asi + a for a in (0x1A00, 0x1A05, 0x1A0A, 0x1A18))))


def picture(g, draw):
    """Draws the race as it is after the newest step: more than a step of real time has passed since then."""
    from navigate import B

    g.drawing(True)
    time.sleep(max(0.0, g.stepped + 0.03 - time.time()))
    # Game.call looks for the end of a call only 50 times a second
    g.w32(B + 0xC, draw, 0, 0, 0, 0, 0)
    g.w32(B + 8, 1)
    end = time.time() + 60
    while g._u(B + 8):
        if time.time() > end:
            raise TimeoutError("picture")
        time.sleep(0.0005)
    g.drawing(False)


def happen(s, event):
    g, (_, kind, *a) = s.g, event
    q = g.scratch(32)
    if kind == "view":
        g.w32(q, a[0] if a else 0)
        g.call(0x4EBA00, eax=q)
    elif kind == "behind":
        g.wr(q, struct.pack("<5If", a[1] if len(a) > 1 else 0, 0, 0, 0, 0, float(a[0])))
        g.call(0x4EB970, eax=q)
    else:
        races.happen(s, s.numbers, event)


def phases(g):
    """Phases of the texture transforms (0x464260), which go on with every picture."""
    return [g._f(0x896C08 + 0x4C * i) for i in range(g._u(0x896C00))]


def capture(g, name, spec, out, size):
    s = Live(g)
    g.leave_race()  # a race that still runs writes its camera into the profile
    for o, v in ((CAMERA, spec["camera"]), (UNITS, spec["units"]), (MAP, 1)):
        g.setting(o, v)
    if "demo" in spec["race"]:
        return demo(s, name, spec, out, size)
    races.start(g, spec)
    film(s, name, spec, out, size)
    if "replay" in spec:
        g.replay()
        film(s, name + "_replay", dict(spec, replay_of=name, events=spec["replay"], go=0), out, size)


def demo(s, name, spec, out, size):
    s.screen("START")
    s.run()
    s.wf(0x590784, 60.5)  # seconds without a key
    s.wait(lambda: s._u(0x8D9780) == 1 and s.race_state == 2 and s.ui == 3, 90, "demo")
    s.freeze()
    film(s, name, dict(spec, go=0), out, size)
    s.call(0x49A2C0)
    s.run()
    s.wait(lambda: s._u(0x8D9780) == 0 and s.ui == 4, 60, "end of the demo")


def film(s, name, spec, out, size):
    """From the loaded race on."""
    from world_dump import Dump

    g, replay = s.g, "go" in spec
    draw = plugin(g) + 0x8590
    s.numbers = numbers = races.Numbers(g)
    tmp = f"{out}/{name}.snap"
    g.snapshot(tmp)
    dump = Dump(tmp)
    shutil.rmtree(tmp)
    head = dict(spec, size=list(map(int, size.split("x"))), phases=dict(start=phases(g)), kinds=[g._u(0x896C04 + 0x4C * i) for i in range(g._u(0x896C00))], sun=g._f(0x894DEC, 3), **races.clocks(g, numbers))
    dump.state("start", g.rd)
    g.scripted()
    part = "part" in spec
    if part:
        # 0: menus came before, and the exe's own loop makes the first picture and the first tick
        head["paced"] = g.rd(plugin(g) + 0x46DF6, 1)[0]
        between(g, spec["part"])
        g.drawing(True)
    else:
        own_pictures(g, False)
    g.stepped = 0.0
    if not spec["intro"] and not replay:
        g.skip_intro()

    def is_shot(n):
        return n % 50 == 20 or n in spec.get("early", ()) if go is None or replay else n - go in spec["shots"]

    g.drawn = None
    n, go, before = 0, 0 if replay else None, None
    pilots, drives, last, seen = {}, [], {}, []
    events = list(spec["events"])
    while n < 5000:
        state = g.race_state
        if go is None and state == GO:
            go = n
            pilots = {i: races.Pilot(s, i, spec["style"], i + 1) for i, _ in races.humans(g)}
        if "demo" in spec["race"]:
            g.wf(0x8D977C, 100.0)  # seconds of real time that are left
        if state == OVER or go is not None and n - go > spec["ticks"]:
            break
        t = None if go is None else n - go
        shot = is_shot(n)
        now, events = [e for e in events if e[0] == t], [e for e in events if e[0] != t]
        for e in now:
            if e[1] in KEYS:
                happen(s, e)
        for i, c in races.humans(g) if pilots else ():
            if i not in pilots:  # the partner of a RELAY has taken over
                pilots[i] = races.Pilot(s, i, spec["style"], i + 1)
            if t % 4 == 0 or i not in last:
                a, b, w, m, h = pilots[i].drive(t)
                held = [a, b, round(w * 32) / 32, m, h]
                if last.get(i) != held:
                    drives.append([t, i, *held])
                last[i] = held
            a, b, w, m, h = last[i]
            g.controls(c, throttle=a, brake=b, steer=w, boost=m, handbrake=h)
        if shot:
            dump.state(str(n), g.rd)
        if n == 1 and not part:  # time for this picture, which the plugin does not have when it took over with the step
            time.sleep(0.03)
            head["counted"] = head["age"] > 0 or g._f(plugin(g) + 0xC7F74) > 0
        if not part:
            drawing(g, spec["whole"] or any(is_shot(n + k) for k in range(WARM + 1)))
            picture(g, draw)
        if shot:
            rgb = g.presented(f"{out}/{name}_{n}.png")[2]
            seen.append([n, rgb != before])
            before = rgb
            head["phases"][n] = phases(g)
        for e in now:  # a car that is put somewhere else belongs to the next picture
            if e[1] not in KEYS:
                happen(s, e)
        if part:
            drawing(g, any(is_shot(n + 1 + k) for k in range(WARM + 1)))
        g.step(1)
        g.stepped = time.time()
        n += 1
    head.update(go=go, last=n, drives=drives, pictures=[t for t, new in seen])
    same = [t for t, new in seen if not new]
    dump.save(f"{out}/{name}.bin")
    with open(f"{out}/{name}.json", "w") as f:
        json.dump(head, f, separators=(",", ":"))
    drawing(g, True)
    if part:
        between(g, None)
    else:
        own_pictures(g, True)
    g.scripted(False)
    print(name, f"GO {go}, {n} ticks, {len(seen)} pictures, unchanged {same}, state {g.race_state}", flush=True)


def keep(folder, name, *ticks):
    from PIL import Image
    from world_dump import Dump

    out = H + "/../../../rust/crates/fr3-play/tests/data/race_pictures/"
    os.makedirs(out, exist_ok=True)
    with open(f"{folder}/{name}.json") as f:
        head = json.load(f)
    head["last"], head["pictures"] = int(ticks[-1]) + 1, list(map(int, ticks))
    head["drives"] = [d for d in head["drives"] if d[0] + head["go"] < head["last"]]
    head["phases"] = {k: v for k, v in head.get("phases", {}).items() if k in ticks}
    with open(f"{out}/{name}.json", "w") as f:
        json.dump(head, f, separators=(",", ":"))
        f.write("\n")
    with open(f"{folder}/{name}.bin", "rb") as f:
        raw = zlib.decompress(f.read()[4:])
    at = 8

    def take(n):
        nonlocal at
        at += n
        return raw[at - n : at]

    def word():
        return struct.unpack("<I", take(4))[0]

    # runs that differ from the first state, over a copy of it
    d, first = Dump.__new__(Dump), None
    d.states = []
    for _ in range(word()):
        state, runs = take(word()).decode(), []
        for _ in range(word()):
            place, n = word(), word()
            runs.append((place, take(n)))
        if first is None:
            first = runs
            d.ranges = [(a, len(x)) for a, x in runs]
        data = [bytearray(x) for _, x in first]
        for place, x in runs:
            i = next(i for i, (a, n) in enumerate(d.ranges) if a <= place < a + n)
            b = place - d.ranges[i][0]
            data[i][b : b + len(x)] = x
        if state == "start" or state in ticks:
            d.states.append((state, [bytes(x) for x in data]))
    d.save(f"{out}/{name}.bin")
    for t in ticks:
        Image.open(f"{folder}/{name}_{t}.png").convert("RGB").point(lambda v: v >> 3).save(f"{out}/{name}_{t}.png", optimize=True)


def main():
    from navigate import Game

    a = sys.argv[1:]
    if a[:1] == ["keep"]:
        return keep(*a[1:])
    if a[:1] == ["list"]:
        return print(*SCENES)
    size = "640x480"
    if "--size" in a:
        i = a.index("--size")
        size = a[i + 1]
        del a[i : i + 2]
    out = os.path.abspath(a[1])
    os.makedirs(out, exist_ok=True)
    left = a[2:] or list(SCENES)
    while left:
        with Game(int(a[0]), size=size, ttl=6500) as g:
            g.unlock_all()
            while left:
                name = left.pop(0)
                begin = time.time()
                try:
                    capture(g, name, SCENES[name], out, size)
                    print(f"  {time.time() - begin:.0f} s", flush=True)
                except (RuntimeError, OSError, AssertionError) as x:
                    print("FAILED", name, repr(x)[:300], flush=True)
                    break
    return None


if __name__ == "__main__":
    main()
