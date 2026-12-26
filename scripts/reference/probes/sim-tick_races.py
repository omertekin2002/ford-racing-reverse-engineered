#!/usr/bin/env python3
"""Whole races for rust/crates/fr3-sim/tests/sim-tick.rs: every number of a trace (numeric-oracle.md 2) of every car, the poses of all props, race state, clock and game
generator on every tick, from the loaded race over the countdown to the end or a given tick.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-tick_races.py record N [-j JOBS] [NAME ...]   races of the running game N up to their loaded state, the rest in the emulator (JOBS at once); writes
                                                    to artifacts/reference/work/sim-tick (WORK): NAME.json, NAME.raw (all numbers), NAME.bin (images of the whole world)
  $PY sim-tick_races.py keep NAME ...               copies NAME.json into the crate: tests/data/sim-tick_NAME.json
  $PY sim-tick_races.py live N NAME ...             the same controls in the running game: cars and props against the numbers of the emulator
  $PY sim-tick_races.py stand N                     the cones of DRIVING_SKILLS and the tokens of SECONDS_OUT in the running game on the tracks where some of them
                                                    have no ground: tests/data/sim-tick_stand.json
  $PY sim-tick_races.py list
A NAME like r17 is a race drawn by lot with the seed 17 (`by_lot`): any track, cars, mode, level and laps, one or two players, manual gears, a changing row of the frame
table, cars that are thrown about or put somewhere else, a race that is ended early. A NAME like ch_OLD_1 is the race of a challenge, cup_3_2 the second round of cup 3,
t_JAPBF a race drawn by lot on that track.
A pilot drives the humans in one of several styles; what he does is written down and repeated by the test. The hash of a tick goes on from that of the tick before;
its low 16 bits are kept for each tick. `FR3_RACES=WORK cargo test --release -p fr3-sim --test sim-tick by_hand` compares
all races of the folder, with their images."""

import importlib
import importlib.util
import json
import multiprocessing
import os
import random
import shutil
import struct
import sys
import time
import traceback
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(HERE + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
sys.path.insert(0, HERE)
WORK = R + "/artifacts/reference/work/sim-tick/"
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-tick_"
FLOW, SESSION, TRACK, PROPS = 0x5917B4, 0x592278, 0x8F9E30, 0x8DB740 + 36
SKIP_INTRO, GO, OVER = 0x49EE70, 3, 1
COUNTDOWN = 1  # flag of the session
BATCH = 8


def race(track, car, mode="RACING", level=1, style="clean", laps=1, ai=5, most=14000, row=13, before=None, **more):
    out = dict(race=dict(track=track, car=car, mode=mode, laps=laps, ai=ai, difficulty=level, **more), style=style, most=most, row=row)
    return dict(out, before=before) if before else out


# a style is a list of parts "NAME:TICKS"; the last one goes on. most: ticks after GO
RACES = dict(
    # to the finish: classes, modes, levels, places, results
    town=race("DTOWN1F", "MUSTANG_GTR", level=2),
    rally=race("ALASCR", "FOCUS_WRC", level=3),
    vintage=race("OVAL2F", "46_CONVERTIBLE", level=1),
    classic_boost=race("NTOWN1R", "BOSS_429", "RACING_BOOST", 2, "boost"),
    two_laps=race("OVAL2F", "AUDI_R8", level=3, laps=2),
    out=race("OVAL3", "GT90", "ELIMINATION", 3, "slow", laps=4),
    duel=race("HWOOD1F", "SHELBY_GT500", "DUEL", 2, ai=["GT90"]),
    line=race("BEACH3F", "2006_FORD_GT", "RACELINE", 1, "boost"),
    clock=race("TMONZA", "F1_1948", "TIMEATTACK", 1, ai=0),
    split=race("SUN1F", "FALCON_XR8", level=2, p2="LIGHTNING_SVT", ai=3, flow=3),
    split_boost=race("RIVER1F", "FR100", "RACING_BOOST", 3, "boost", p2="RANGER", ai=4, flow=3),
    big_field=race("TSPRING", "MCLAREN_F1_GTR", level=3, ai=["F350", "MODEL_T", "FOCUS_WRC", "CHAMP_CAR", "MIGHT350"]),
    slow_machine=race("SANTA1R", "RS200", level=2, row=26),
    fast_machine=race("TOPAN1F", "FPV_BOSS_290", level=3, row=1),
    # walls, contacts, props, jumps, water, falls, resets
    walls=race("NTOWN2F", "COBRA", level=2, style="wild", most=4000),
    walls_oval=race("OVAL1F", "FORD_GT", level=3, style="wild", laps=3, most=3500),
    pile_up=race("ENGAF", "F350SD", level=3, style="block", laps=3, most=4000),
    head_on=race("JAPCF", "BRONCO", level=2, style="clean:900,back", laps=2, most=3500),
    rammer=race("THOCKEN", "EXPEDITION_98", level=1, style="ram", most=4500),
    rammer_split=race("BEACH1R", "F150FX4", level=2, style="ram", p2="MODEL_A", ai=2, flow=3, most=3500),
    props_florida=race("FLORA", "SUPERCHIEF", level=2, style="props", most=4500),
    props_desert=race("DESB", "BRONCO_66", level=3, style="props", laps=2, most=4000),
    props_town=race("DTOWN2R", "TAURUS_STOCK_A", "ELIMINATION", 2, "props", laps=3, most=4000),
    jungle=race("JUNGC", "EXPLORER_ADR", "RACING_BOOST", 3, "boost_wild", most=4500),
    pacific=race("PACCR", "RANGER", level=1, style="wild", most=4500),
    pacific_boost=race("PACBF", "MIGHT350", "RACING_BOOST", 2, "boost_wild", most=4500),
    snow=race("ALASAF", "F250SD", level=2, style="wild", most=4000),
    ice=race("ICECR", "ESCORT_RS2000_73_RALLY", level=3, style="wild", most=4000),
    river=race("WATCF", "EQUATOR", level=1, style="wild", most=4500),
    desert_jumps=race("DESDF", "PUMA_RALLY", level=3, style="wild", most=4000),
    skid_pan=race("SKID2F", "THUNDERBIRD", level=2, style="spin", laps=2, most=3000),
    slow_walls=race("BAYB", "RANCH_1972", level=2, style="wild", most=2500, row=23),
    boost_wall=race("TOVAL1R", "INDIGO", "RACING_BOOST", 3, "boost_wild", laps=3, most=3500),
    duel_ram=race("TSILVER", "GT70_OFFROAD", "DUEL", 3, "ram", ai=["RS200_EVOLUTION"], most=3500),
    overtake_wild=race("TROCK", "SHELBY_GR1", "OVERTAKE", 2, "wild", most=3500),
    # after RACELINE the button of RACING_BOOST ends the burn; elsewhere it burns what was left. Only because `leave_race` ends the race before without the
    # result callback, which would take the buttons away, as an abandoned network race does
    after_line=race("JAPBF", "COBRA", "RACING_BOOST", 2, "boost", laps=2, most=1500, before=race("BEACH3F", "FORD_GT", "RACELINE", ai=1)),
    after_line_elimination=race("JAPBF", "COBRA", "ELIMINATION", 2, "boost", laps=2, most=1500, before=race("BEACH3F", "FORD_GT", "RACELINE", ai=1)),
    line_ended=race("JAPBF", "COBRA", "RACING_BOOST", 2, "boost", laps=2, most=900, before=dict(race("BEACH3F", "FORD_GT", "RACELINE", ai=1), ended=True)),
    after_boost=race("JAPBF", "COBRA", "RACING", 2, "boost", laps=2, most=600, before=race("JAPBF", "FORD_GT", "RACING_BOOST", ai=1)),
    line_wild=race("DESAR", "STORMER", "RACELINE", 3, "boost_wild", most=3500),
    draft_ram=race("OVAL2", "FR500", "DRAFTING", 2, "ram", laps=3, most=3000),
    # two players in the modes that are made for one, to the end (OVERTAKE crashes)
    split_out=race("OVAL1F", "FORD_GT", "ELIMINATION", 2, laps=3, p2="GT90", ai=4, flow=3),
    split_duel=race("BEACH2F", "COBRA", "DUEL", 1, p2="SHELBY_GT500", ai=4, flow=3),
    split_draft=race("OVAL1F", "FORD_GT", "DRAFTING", 1, laps=3, p2="FORD_GT", ai=4, flow=3),
    split_line=race("BEACH3F", "2006_FORD_GT", "RACELINE", 1, "boost", p2="GT90", ai=4, flow=3),
    split_relay=race("OVAL1F", "FORD_GT", "RELAY", 2, laps=3, p2="GT90", ai=0, flow=3),
    split_skills=race("BAYAF", "FORD_GT", "DRIVING_SKILLS", 1, p2="GT90", ai=0, flow=3),
    split_tokens=race("JAPBF", "COBRA", "SECONDS_OUT", 1, p2="COBRA", ai=0, flow=3),
    split_attack=race("OVAL1F", "FORD_GT", "TIMEATTACK", 1, laps=3, p2="GT90", ai=0, flow=3),
    # player 2 (index 0) is put before the line twice and ends the race
    split_tokens_two=dict(race("JAPBF", "COBRA", "SECONDS_OUT", 1, p2="COBRA", ai=0, flow=3, most=1500), events=[[200, "place", 0, 0.984375, 0.0, 40.0], [420, "place", 0, 1.984375, 0.0, 40.0]]),
)


def oracle():
    """The cases of numeric-oracle_selftest.py, with the script that they have there."""
    spec = importlib.util.spec_from_file_location("selftest", HERE + "/numeric-oracle_selftest.py")
    selftest = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(selftest)
    out = {}
    for name, (args, ticks, script, row, _) in selftest.CASES.items():
        hand = name in ("all_ai", "finish")
        out["case_" + name] = dict(race=dict(dict(difficulty=1), **args), style="script", script=script, hand=hand, most=ticks, row=row)
    return out


def by_lot(seed):
    """A race drawn by lot. events: [tick after GO, kind, ...], see `happen`."""
    from navigate import names

    rng = random.Random(seed)
    files = R + "/game/DATA/ASCII/"
    # DTOWN3 crashes the original; FR3TPF is not a race track
    tracks = [t for t in names("tracks") if not t.startswith("DTOWN3") and t != "FR3TPF"]
    cars = names("cars")
    mode = rng.choice("RACING RACING RACING_BOOST RACING_BOOST ELIMINATION OVERTAKE DUEL DRAFTING RACELINE RELAY DRIVING_SKILLS SECONDS_OUT TIMEATTACK".split())
    own = {"DRIVING_SKILLS": "GATE/MAIN/", "SECONDS_OUT": "BONUS/"}.get(mode)
    if own:
        tracks = [t for t in tracks if os.path.exists(f"{files}{own}{t}.DAT")]
    track, car = rng.choice(tracks), rng.choice(cars)
    alone = mode in ("DRIVING_SKILLS", "SECONDS_OUT", "TIMEATTACK")
    two = not alone and rng.random() < 0.3
    most = {"DUEL": 1, "RELAY": 5}.get(mode, 5) - two
    ai = 0 if alone else max(0, most if mode in ("DUEL", "RELAY", "OVERTAKE", "DRAFTING", "ELIMINATION") else rng.randint(1, most))
    more = dict(p2=rng.choice(cars), flow=3) if two else {}
    manual = rng.random() < 0.3
    style = rng.choice("clean boost wild boost_wild ram props spin block".split())
    ticks = 1600
    out = race(track, car, mode, rng.randint(1, 3), style, rng.randint(1, 3), [rng.choice(cars) for _ in range(ai)], ticks, manual=manual, **more)
    events, n = [], 1 + two + ai
    t = rng.randrange(40, 200)
    while t < ticks:
        k = rng.random()
        i = rng.randrange(n) if rng.random() < 0.5 else 0
        if k < 0.25:
            events.append([t, "row", rng.choice([1, 1, 5, 11, 13, 13, 13, 16, 20, 23, 26, 28, 31])])
        elif k < 0.7:
            # speeds in m/s, momentum in kg m2/s: tumbling in the air, on the roof, over the wall
            events.append([t, "throw", i, *(rng.randrange(-16, 17) * 1.0 for _ in "x"), rng.randrange(0, 13) * 1.0, *(rng.randrange(-12, 13) * 1000.0 for _ in "xyzw")])
        elif k < 0.95:
            events.append([t, "place", i, rng.choice([-0.75, -0.0625, 0.0, 0.03125, 0.25]), rng.randrange(-40, 41) * 1.0, rng.randrange(0, 50) * 1.0])
        elif t > 900:
            events.append([t, "end"])
        t += rng.randrange(30, 330)
    return dict(out, events=events)


def on_track(track):
    """A shorter race drawn by lot on a track of one's choice. The cars go through the whole list from track to track, so that all tracks together use every car."""
    from navigate import names

    tracks, cars = names("tracks"), names("cars")
    k = tracks.index(track)
    alone = "DRIVING_SKILLS SECONDS_OUT TIMEATTACK".split()
    spec = next(s for s in (by_lot(n) for n in range(1000 + 100 * k, 1100 + 100 * k)) if s["race"]["mode"] not in alone and len(s["race"]["ai"]) > 2)
    line = iter(cars[(6 * k + j) % len(cars)] for j in range(7))
    r = spec["race"]
    r["track"], r["car"] = track, next(line)
    if "p2" in r:
        r["p2"] = next(line)
    r["ai"] = [next(line) for _ in r["ai"]]
    return dict(spec, most=900, events=[e for e in spec["events"] if e[0] < 900])


def challenge(file):
    return race("JAPBF", "COBRA", most=1500, style="boost", file=file, flow=2, fr_type=2)


def cup(number, round_):
    more = dict(cup=number, round=round_, flow=2, fr_type=1, difficulty=1)
    return dict(race=more, style="boost", most=1200, row=13)


def lookup(name):
    if name[:1] == "r" and name[1:].isdigit():
        return by_lot(int(name[1:]))
    if name.startswith("t_"):
        return on_track(name[2:])
    if name.startswith("ch_"):
        return challenge(name[3:])
    if name.startswith("cup_"):
        return cup(*map(int, name.split("_")[1:]))
    return dict(RACES, **oracle())[name]


def down(x):
    """The next f32 toward zero, as the processor of the original stores it."""
    v = struct.unpack("<f", struct.pack("<f", x))[0]
    return struct.unpack("<f", struct.pack("<I", f32(v) - 1))[0] if abs(v) > abs(x) else v


CAMERA_KEYS = dict(view=0x4EBA00, behind=0x4EB970, other=0x4EBB00)


def happen(x, numbers, event):
    """Something that no player can do, before a tick. kinds: row R; throw CAR vx vy lx ly lz vz; place CAR laps lateral speed (CAR -1: the one that a
    human drives now, if any), at CAR .. the same with the progress itself; end. And the camera keys, through their
    handlers: view PLAYER; behind PLAYER 0|1; other."""
    _, kind, *a = event
    offline = hasattr(x, "e")
    more = dict(max_insn=0) if offline else {}
    if kind == "row":
        if offline:
            x.index = a[0]
        else:
            # the gate has written the index of this pass already
            x.w32(0x8FDC34, a[0])
            x.w32(0x592C10, a[0])
    elif kind == "end":
        x.call(0x4F0530, **more)
    elif kind in CAMERA_KEYS:
        # the event of the key: player at +0, value at +0x14
        q = x.scratch(64)
        player, value = (*a, 1)[:2] if a else (0, 1)
        x.wr(q, struct.pack("<5If", player, 0, 0, 0, 0, value))
        x.call(CAMERA_KEYS[kind], eax=q, **more)
    elif kind == "throw":
        i, vx, vy, lx, ly, lz, vz = a
        body = numbers.cars[i][2]
        x.wr(body + 0x5D0, struct.pack("<3f", vx, vy, vz / 1000))
        x.wr(body + 0x4E0, struct.pack("<3f", lx, ly, lz))
    elif kind in ("place", "at"):
        i, laps, lateral, speed = a
        if i < 0:
            i = next((i for i, _ in humans(x)), None)
            if i is None:
                return
        m, _, _, c = numbers.cars[i]
        laps = laps if kind == "at" else down(x._f(c + 0x64) + laps)
        q = x.scratch(64)
        u = laps
        while not 0 <= u < 1:
            u = down(u - 1 if u >= 1 else u + 1)
        node = x.call(0x5284D0, stack=[f32(u), 0], **more)[0]
        x.call(0x5296E0, stack=[f32(u), node, q], **more)
        x.wr(q + 16, struct.pack("<4f", *(down(v * speed) for v in x._f(q, 3)), 0.0))
        x.call(0x50B1F0, eax=m, stack=[f32(laps), f32(lateral), q, q + 16 if speed else 0], **more)
    else:
        raise ValueError(kind)


# ---- numbers
def f32(v):
    return struct.unpack("<I", struct.pack("<f", v))[0]


class Numbers:
    """The words of a tick, in the order of `words` in the test."""

    def __init__(n, x):
        n.x = x
        cars = x.cars()
        n.cars = [(m, p, x._u(p + 0x2C), c) for m, p, c, _ in cars]
        n.points = [x._u(p + 0x9C) for _, p, _, _ in n.cars]
        n.wheels = [[x._u(q + i * 0x10C + 0x100) for i in range(4)] for q in n.points]
        n.props, e = [], x._u(x._u(x._u(PROPS) + 4))
        while e:
            d = x._u(e + 4)
            n.props.append(d)
            e = x._u(d + 4)

    def car(n, i):
        x, (m, _, b, c) = n.x, n.cars[i]
        B, M, C = x.rd(b, 0x5E0), x.rd(m, 0x160), x.rd(c, 0x210)

        def signed(d, o):
            return struct.pack("<i", struct.unpack_from("<b", d, o)[0])

        def byte(d, o):
            return struct.pack("<I", d[o])

        out = [B[0x580:0x58C], B[0x5D0:0x5DC], B[0x530:0x53C], B[0:12], B[16:28], B[32:44]]
        out += [M[0x30:0x40], M[0x44:0x48], M[0xCC:0xD0], signed(M, 0x11), M[0x8C:0x90], M[0x88:0x8C], M[0xA8:0xB0], M[0x74:0x78], M[0x50:0x54], M[0x154:0x158]]
        out += [C[0x11C:0x120], C[0x64:0x68], C[0xD4:0xD8], byte(C, 0x1D8), byte(C, 0x1DA), byte(C, 0x1D9), C[0x1F4:0x1F8], C[0x1E0:0x1E4], C[0x1EC:0x1F0]]
        out += [C[0x100:0x108], C[0xEC:0xF0], C[0x1F8:0x1FC]]
        W = [x.rd(w + 0xC4, 0x18) for w in n.wheels[i]]
        P = [x.rd(n.points[i] + 0x10C * k, 0x10C) for k in range(4)]
        out += [w[:4] for w in W] + [w[0x14:] for w in W] + [p[4:8] for p in P] + [byte(p, 0xFC) for p in P] + [byte(p, 0x106) for p in P]
        return b"".join(out)

    def prop(n, d):
        b = n.x.rd(d + 0x14, 0x95)
        return b[0:12] + b[16:28] + b[32:44] + b[48:60] + struct.pack("<I", b[0x94])

    def tick(n):
        x = n.x
        world = struct.pack("<II", x._u(x._u(FLOW) + 0xC10), x._u(0x592620)) + x.rd(0x5917C4, 4)
        return [world, *(n.car(i) for i in range(len(n.cars))), b"".join(n.prop(d) for d in n.props)]


def clocks(x, numbers):
    """What goes on from race to race, and how many ticks the race is old."""
    director = x._u(x._u(x._u(x._u(0x8DB740 + 16) + 4)) + 4)
    out = dict(age=round(x._f(director + 0x88) / 0.0166), rng=x._u(0x592620), game_time=x._u(0x5917C4))
    # functions of the boost buttons and what RACELINE has left for them
    out["boost"] = [x._u(a) for a in (0x8D8C0C, 0x8D8C14, 0x8D8C10, 0x8E1280, 0x8E12A0, 0x8E12B0)]
    # the letters of the car pages: player 2's stays after a race of two players
    out["menu_liveries"] = [x._u(x._u(FLOW) + a) for a in (0xC08, 0xC0C)]
    if len(numbers.props) <= 10:
        out["segments"] = [x._u(x._u(x._u(0x8DB7A0 + 4 * i) + 4) + 0x10) for i in range(10)]
    return out


def listen(s):
    """What the race says and plays: [tick, kind, id, hash of place, velocity and volume]."""
    heard = []

    def place(e):
        v = e.r(e.reg("edx"), 12) + e.r(e.reg("ebx"), 12) + e.r(e.reg("esp") + 4, 4)
        heard.append([s.n + 1, "place", e.reg("eax"), zlib.crc32(v)])

    s.e.watch(0x51D600, lambda e: heard.append([s.n + 1, "say", e.reg("eax"), e.reg("edx")]))
    s.e.watch(0x51CE20, lambda e: heard.append([s.n + 1, "play", e.reg("eax"), 0]))
    s.e.watch(0x493F80, place)
    return heard


# ---- pilot
class Grid:
    """What a human does during 3, 2, 1: the engine speed at GO decides about a super start, a good one, too few or too many revolutions."""

    def __init__(p, seed):
        rng = random.Random(seed)
        # seconds before GO at which he steps on the pedal, lets go and steps on it again
        p.plans = [(rng.uniform(0.0, 3.0) if rng.random() < 0.3 else rng.uniform(0.0, 0.9), rng.uniform(0.0, 1.0), rng.uniform(0.0, 0.6), rng.choice([1.0, 1.0, 0.75, 0.5])) for _ in "12"]
        p.other = [(rng.randrange(-32, 33) / 32, rng.random() < 0.2, rng.random() < 0.2, rng.random() < 0.3, rng.uniform(0.0, 3.0)) for _ in "12"]

    def at(p, i, left):
        on, off, again, pedal = p.plans[i % 2]
        steer, brake, hand, boost, when = p.other[i % 2]
        down = left < on and not off * on > left > off * on * again
        near = left < when
        return [pedal * down, 1.0 * (brake and near), steer * near, int(boost and near), int(hand and near), int(near and left > when - 0.1), 0]


class Helper:
    """Lets the human win, whom a pilot alone never takes far: puts him in front of the others, into the slipstream of his target, before gates and tokens. The events
    go into the recording."""

    def __init__(p, s, numbers, seed):
        p.s, p.numbers, p.rng = s, numbers, random.Random(seed)
        p.length = s._f(s._u(TRACK) + 0x48)
        p.parts = seed.startswith("parts")  # against objects of several parts, one after the other

    def tokens(p):
        s, e = p.s, p.s._u(p.s._u(p.s._u(0x8DB740 + 4) + 4))
        while e:
            d = s._u(e + 4)
            yield s._u(d + 0x18), s._u(d + 0x1C), s._f(d + 0x20), s._f(d + 0x24)
            e = s._u(d + 0x10)

    def aside(p, q):
        """Metres from the centre of the road to a prop. (Its own number is 0 until it is hit.)"""
        s, u = p.s, p.s._u(q + 0x68)
        node = s.call(0x5284D0, stack=[u, 0], max_insn=0)[0]
        o = s.scratch(64)
        x = []
        for metres in (0.0, 1.0):
            s.call(0x529440, stack=[u, node, f32(metres), o], max_insn=0)
            x.append(s._f(o, 3))
        return sum((s._f(q + 0x44 + 4 * i) - x[0][i]) * (x[1][i] - x[0][i]) for i in (0, 2))

    def events(p, t):
        s, rng = p.s, p.rng
        mode = s._u(s._u(FLOW) + 0x30)
        me = next((i for i, _ in humans(s)), None)
        every = {4: 90, 5: 90, 6: 45, 8: 50, 9: 40, 10: 40}.get(mode, 200)
        every = 80 if p.parts else every
        if me is None or t % every or t < 60:
            return []
        car = p.numbers.cars[me][3]
        total, u, speed = s._f(car + 0x64), s._f(car + 0x68), s._f(car + 0xD4)

        def at(progress, lateral, speed):
            return [[t, "at", me, down(progress), round(lateral * 8) / 8, round(max(speed, 5.0) * 4) / 4]]

        def lateral(c):
            return s._f(c + 0x100) + s._f(c + 0x104)

        others = [c for i, (_, _, _, c) in enumerate(p.numbers.cars) if i != me and s._u(s._u(c + 0xC4) + 0x70) & 1]
        if p.parts:
            whole = [q for q in p.numbers.props if (s._u(q + 0x7C) or s._u(q + 0x84)) and not s.rd(q + 0xA8, 1)[0] & 4]
            if not whole:
                return []
            q = rng.choice(whole)
            way = (s._f(q + 0x68) - u) % 1.0
            return at(total + way - 15 / p.length, p.aside(q) + rng.uniform(-1, 1), rng.choice([15.0, 30.0, 50.0]))
        if mode == 6:
            target = s._u(0x8E1080 + 0x80)
            c = next((c for _, phys, _, c in p.numbers.cars if s._u(phys + 0xC) == target), None)
            if not c:
                return []
            back = rng.choice([3.5, 6.0, 7.0, 8.0, 10.0])
            return at(s._f(c + 0x64) - back / p.length, lateral(c), s._f(c + 0xD4))
        if mode == 8:
            entity = s._u(p.numbers.cars[me][1] + 0xC)
            slot = next((k for k in range(2) if s._u(0x8E1300 + 0x54 + 4 * k) == entity), 0)
            partner = s._u(0x8E1300 + 0x5C + 4 * slot) if s._u(0x8E1300 + 8 + 4 * slot) else 0
            c = next((c for _, phys, _, c in p.numbers.cars if partner and s._u(phys + 0xC) == partner), None)
            if c:  # the partner waits for him: into his slipstream, or he lets the time run out
                back = rng.choice([4.0, 7.0, 9.0, 400.0])
                return at(s._f(c + 0x64) - back / p.length, lateral(c), s._f(c + 0xD4)) if back < 100 else []
        if mode in (4, 5):
            before = sorted((s._f(c + 0x64), c) for c in others if s._f(c + 0x64) > total)
            if before:
                return at(before[0][0] + 8 / p.length, rng.choice([-4.0, 4.0]), s._f(before[0][1] + 0xD4) + 3)
        if mode == 10:
            ahead = [((v - u) % 1.0, w) for kind, flags, w, v in p.tokens() if not flags & 2 and (kind != 4 or rng.random() < 0.1)]
            ahead = [a for a in ahead if a[0] * p.length > 25 and u + a[0] < 1]  # not over the line, where the race ends
            if ahead:
                way, w = min(ahead)
                return at(total + way - 12 / p.length, w, 25.0)
        gate, way = s._u(car + 0x1FC), 1.0
        if gate:
            d = s._u(gate + 4)
            way = (s._f(d + 0x28) - u) % 1.0
            if mode == 9 and s._u(d + 0x3C) == 2:
                if way * p.length < 25:
                    return []
                aside = rng.choice([0.0] * 8 + [1.0, 1.5]) * s._f(d + 0x20)
                return at(total + way - 12 / p.length, s._f(d + 0x1C) + aside, 25.0)
        best = max((s._f(c + 0x64) for c in others), default=0.0)
        if mode not in (9, 10, 11) and best > total and best < total + 0.9:
            step = best - total + 0.01
        else:
            step = 0.15
        step = min(step, way - 25 / p.length)
        if mode == 8 and t % 200:
            return []
        return at(total + step, 0.0, max(speed, 40.0)) if step > 0 else []


class Pilot:
    """Drives the car of a human in a style. Wheel in steps of 1/32."""

    def __init__(p, s, index, style, seed):
        p.s, p.i, p.rng = s, index, random.Random(seed)
        p.car = s.cars()[index][2]
        p.parts = [(q.partition(":")[0], int(q.partition(":")[2] or 1 << 30)) for q in style.split(",")]
        p.others = [c[2] for k, c in enumerate(s.cars()) if k != index]
        p.goal, p.until, p.what, p.length = 0.0, 0, "drive", s._f(s._u(TRACK) + 0x48)
        p.still = 0

    def gears(p, t, back):
        """Presses of the gear keys, for manual gears: neutral at GO, up and down by the engine speed, reverse to go back."""
        m = p.s.cars()[p.i][0]
        rpm, gear = p.s._f(m + 0x8C), struct.unpack("<b", p.s.rd(m + 0x11, 1))[0]
        if t % 12 or p.rng.random() < 0.1:
            return 0, 0
        if back:
            return 0, int(gear >= 0)
        return int(gear < 1 or rpm > 5200), int(gear > 1 and rpm < 2200)

    def style(p, t):
        for name, n in p.parts:
            if t < n:
                return name
            t -= n
        return p.parts[-1][0]

    def toward(p, u, lateral, speed):
        """Wheel position for a place on the track."""
        s = p.s
        q = s.scratch(64)
        node = s.call(0x5284D0, stack=[f32(u), 0], max_insn=0)[0]
        s.call(0x529440, stack=[f32(u), node, f32(lateral), q], max_insn=0)
        return p.steer(s._f(q), s._f(q + 8), speed)

    def steer(p, x, z, speed):
        s, d = p.s, p.car
        x, z = x - s._f(d + 0x44), z - s._f(d + 0x4C)
        right = x * s._f(d + 0x14) + z * s._f(d + 0x1C)
        ahead = x * s._f(d + 0x34) + z * s._f(d + 0x3C)
        if ahead < 0 and abs(right) < -ahead * 3:
            return 1.0 if right >= 0 else -1.0
        gain = 2.5 * min(1.0, 14.0 / max(speed, 1.0))
        return max(-1.0, min(1.0, gain * right / max(1.0, abs(ahead))))

    def drive(p, t):
        """-> throttle, brake, steer, boost, handbrake"""
        s, d, rng = p.s, p.car, p.rng
        u, speed, line = s._f(d + 0x68), s._f(d + 0xD4), s._f(d + 0x104)
        style = p.style(t)
        boost = int("boost" in style and rng.random() < 0.6)
        look = (u + max(12.0, speed * 0.65) / p.length) % 1.0
        turn = abs(s._f(s._u(s._u(TRACK) + 0x30) + 4 * s.call(0x5284D0, stack=[f32((u + 1.6 * speed / p.length) % 1.0), 0], max_insn=0)[0]))
        top = max(12.0, (16.0 * turn) ** 0.5) if 0 < turn < 3000 else 90.0
        if style == "slow":
            top = min(top, 26.0)
        # stuck: back and turn the other way
        p.still = p.still + 1 if speed < 1.5 and t > 60 else 0
        if p.still > 25:
            p.what, p.until, p.still, p.goal = "reverse", t + rng.randrange(60, 160), 0, rng.uniform(-1, 1)
        if p.what == "reverse":
            if t < p.until:
                # backwards with the wheel turned away from the road, so that the nose comes round to it
                way = p.toward(look, line, speed)
                return 0.0, 1.0, p.goal if abs(way) < 0.3 else -1.0 if way > 0 else 1.0, 0, 0
            p.what, p.goal, p.until = "drive", 0.0, t + 200
        if style in ("clean", "boost", "slow", "script"):
            return p.pedals(speed, top) + (p.toward(look, line, speed), boost, 0)
        if style in ("wild", "boost_wild"):
            if t >= p.until:
                p.until = t + rng.randrange(40, 260)
                p.what = rng.choice(["drive", "side", "side", "lane", "hand"])
                p.goal = rng.uniform(-1, 1)
            if p.what == "side":
                return 1.0, 0.0, p.goal, boost, 0
            if p.what == "hand":
                return 1.0, 0.0, p.goal, boost, int(p.until - t > 30)
            lateral = 25 * p.goal if p.what == "lane" else line
            return ((1.0, 0.0) if p.what == "lane" else p.pedals(speed, top)) + (p.toward(look, lateral, speed), boost, 0)
        if style == "props":
            near = p.near_prop(u)
            if near:
                return 1.0 if speed < 32 else 0.0, 0.0, p.steer(*near, speed), 0, 0
            return p.pedals(speed, min(top, 40)) + (p.toward(look, line, speed), 0, 0)
        if style == "spin":
            if t >= p.until:
                p.until, p.goal = t + rng.randrange(60, 200), rng.choice([-1.0, 1.0, 0.0])
            return 1.0, 0.0, p.goal, 0, int(p.goal != 0 and p.until - t < 40)
        if style == "back":
            back = (u - max(12.0, speed * 0.65) / p.length) % 1.0
            return p.pedals(speed, min(top, 30)) + (p.toward(back, line, speed), 0, 0)
        # the nearest car in the race
        best = None
        for x in p.others:
            if s._u(x + 0x1F4) not in (0, 0xFFFFFFFF):
                continue
            a, b = s._f(x + 0x44) - s._f(d + 0x44), s._f(x + 0x4C) - s._f(d + 0x4C)
            along = ((s._f(x + 0x68) - u + 0.5) % 1.0 - 0.5) * p.length
            best = min(best or (1e9,), (a * a + b * b, x, along))
        if style == "ram":
            if best and best[0] < 90**2 and best[2] > -15:
                x = best[1]
                lead = min(1.0, best[0] ** 0.5 / 40)
                v = s._f(x + 0x54), s._f(x + 0x5C)
                return 1.0, 0.0, p.steer(s._f(x + 0x44) + v[0] * lead, s._f(x + 0x4C) + v[1] * lead, speed), 0, 0
            if best and best[2] < -15 and speed > 8:
                return 0.0, 0.4, p.toward(look, line, speed), 0, 0
            return p.pedals(speed, top) + (p.toward(look, line, speed), 0, 0)
        assert style == "block", style
        # in front of the others, then across the road with the handbrake until they are there
        if best and best[2] < -6 and best[0] < 60**2 and t > 200:
            return 0.0, 1.0, 1.0 if t // 300 % 2 else -1.0, 0, int(speed > 6)
        if best and best[2] < -60:
            return 0.0, 0.6, p.toward(look, 0.0, speed), 0, 0
        return p.pedals(speed, top) + (p.toward(look, line, speed), 0, 0)

    def pedals(p, speed, top):
        return (1.0 if speed < top else 0.0), (0.625 if speed > top + 4 else 0.0)

    def near_prop(p, u):
        """The nearest prop within 60 m in front that still stands."""
        s, d, best = p.s, p.car, (1e9, None)
        for q in p.s.numbers.props:
            along = ((s._f(q + 0x68) - u + 0.5) % 1.0 - 0.5) * p.length
            if 3 < along < 60 and not s.rd(q + 0xA8, 1)[0] & 4 and abs(s._f(q + 0xB0)) < 14:
                a, b = s._f(q + 0x44), s._f(q + 0x4C)
                best = min(best, ((a - s._f(d + 0x44)) ** 2 + (b - s._f(d + 0x4C)) ** 2, (a, b)))
        return best[1]


def humans(x):
    return [(i, c) for i, c in enumerate(x.cars()) if x._u(c[2] + 0x11C) == 5]


def record(name, spec):
    """From the snapshot of the loaded race."""
    from trace import Sim, script
    from world_dump import Dump

    begin = time.time()
    s = Sim(WORK + name, index=spec["row"])
    # sine and cosine of tiny angles as the processor gives them
    importlib.import_module("sim-camera_data").hardware_sines(s.e)
    s.numbers = numbers = Numbers(s)
    heard = listen(s)
    d = Dump(WORK + name, fresh=True)
    flow = s._u(FLOW)
    head = dict(spec, **clocks(s, numbers))
    raw = open(WORK + name + ".raw", "wb")
    crc, low = 0, []

    def note():
        nonlocal crc
        rows = numbers.tick()
        for row in rows:
            crc = zlib.crc32(row, crc)
            raw.write(row)
        low.append(crc & 0xFFFF)
        if s.n % every == 0 or s.n < dense:
            d.state(str(s.n), s.rd)

    dense = 0  # the whole world on every tick up to this one
    every = spec.get("every") or (50 if spec["most"] < 1500 else 150)
    note()
    grid, before = Grid(spec["grid"]) if "grid" in spec else None, []
    intro = spec.get("intro", 0)  # the tick before which Enter ends it; -1: it runs to its end
    while s._u(flow + 0xC10) != GO:
        if s.n == intro:
            if s._u(s._u(s._u(SESSION) + 4) + 0x60) & COUNTDOWN:
                head["intro"] = -1  # over by itself: the key is not bound any more
            else:
                s.call(SKIP_INTRO, eax=s._u(SESSION), max_insn=0)
        session = s._u(s._u(SESSION) + 4)
        if grid and s._u(session + 0x60) & COUNTDOWN:
            for i, c in humans(s):
                now = grid.at(i, s._f(session + 0x78))
                if now != next((b[2:] for b in reversed(before) if b[1] == i), None):
                    before.append([s.n, i, *now])
                a, b, w, n, h, up, down_ = now
                s.controls(c, throttle=a, brake=b, steer=w, boost=n, handbrake=h, gear_up=up, gear_down=down_)
        s.tick()
        note()
    go = s.n
    if spec.get("hand"):
        s.handover()
    control = script(spec.get("script")) if spec["style"] == "script" else None
    pilots = {i: Pilot(s, i, spec["style"], i + 1) for i, _ in humans(s)}
    drives, last, over, seen = [[n - go, *more] for n, *more in before], {}, 0, {}
    events = list(spec.get("events", ()))
    resets = 0
    helper, helped = Helper(s, numbers, spec["help"]) if "help" in spec else None, []
    dense = s.n + spec.get("dense", 0)
    while s.n - go < spec["most"] and over < spec.get("after", 120):
        t = s.n - go
        if s._u(flow + 0xC10) == OVER:
            over += 1
            if over == 1:
                dense = max(dense, s.n + spec.get("dense", 0))
        if helper:
            events = helper.events(t)
            helped += events
        while events and events[0][0] == t:
            happen(s, numbers, events.pop(0))
            dense = max(dense, s.n + spec.get("dense", 0))
        for i, c in humans(s)[: 1 if control else 2]:
            if control:
                s.controls(c, **control(t))
                continue
            if i not in pilots:  # the partner of a RELAY has taken over
                pilots[i] = Pilot(s, i, spec["style"], i + 1)
            if t % 4 == 0 or i not in last:
                a, b, w, n, h = pilots[i].drive(t)
                now = [a, b, round(w * 32) / 32, n, h]
                if spec["race"].get("manual"):
                    back = pilots[i].what == "reverse"
                    now = [1.0 if back else a, 0.0 if back else b, *now[2:], *pilots[i].gears(t, back)]
                if last.get(i) != now:
                    drives.append([t, i, *now])
                last[i] = now
            a, b, w, n, h, *g = last[i]
            s.controls(c, throttle=a, brake=b, steer=w, boost=n, handbrake=h, **(dict(gear_up=g[0], gear_down=g[1]) if g else {}))
        for i, c in enumerate(s.cars()):
            up = s._f(numbers.cars[i][2] + 20)
            fader = s._u(c[0] + 0x104)
            key = (up < 0, fader)
            if fader not in (0, 0xFFFFFFFF) and seen.get(i, (0, fader))[1] != fader:
                resets += 1
            seen[i] = key
        try:
            s.tick()
        except RuntimeError as x:
            print(name, "STOPPED", x, flush=True)
            head["stopped"] = str(x)[:80]
            break
        note()
    if d.states[-1][0] != str(s.n):
        d.state(str(s.n), s.rd)
    d.save(WORK + name + ".bin")
    raw.close()
    cars = [c[2] for c in s.cars()]
    moved = sum(1 for q in numbers.props if s.rd(q + 0xA8, 1)[0] & 4)
    if helper:
        head["events"] = helped
    head.update(
        go=go,
        ticks=s.n,
        finish=[[s._u(c + 0x1E0), s.rd(c + 0x1D8, 1)[0], struct.unpack("<i", s.rd(c + 0x1F4, 4))[0]] for c in cars],
        results=list(struct.unpack("<19i", s.rd(flow + 0xC44, 0x4C))),
        drives=drives,
        heard=heard,
        crc=crc,
        hashes="".join(f"{v:04x}" for v in low),
    )
    with open(WORK + name + ".json", "w") as f:
        json.dump(head, f, separators=(",", ":"))
        f.write("\n")
    hits = [round(max(s._f(c + 0x64), 0), 2) for c in cars]
    print(f"{name}: GO {go}, ticks {s.n}, state {s._u(flow + 0xC10)}, resets {resets}, props touched {moved}/{len(numbers.props)}, progress {hits}, places {[f[1] for f in head['finish']]}, drives {len(drives)}, {time.time() - begin:.0f} s", flush=True)


def job(name, spec):
    try:
        record(name, spec)
    except Exception:
        traceback.print_exc()
        if (os.environ.get("KEEP") or "mix_" in name) and not os.path.exists(WORK + "failed"):
            os.rename(WORK + name, WORK + "failed")
    finally:
        shutil.rmtree(WORK + name, ignore_errors=True)


def settings(g, camera=(3, 3), controller=(1, 1), wheel_linearity=(0.8, 0.8), catch_up=1):
    """The options of the profile that a race reads, by default those of a new profile."""
    for i in range(2):
        g.setting(0xEC + 4 * i, camera[i])
        g.setting(0x1AC + 4 * i, controller[i])
        g.setting(0x1A0 + 4 * i, f32(wheel_linearity[i]))
    g.wr(0x8D9960 + g.profile * 0x1DC + 5, bytes([catch_up]))


def start(g, spec):
    if "before" in spec:  # another race first, which the AI drives for 20 s
        start(g, spec["before"])
        g.wait_go()
        g.handover()
        g.scripted()
        g.step(1200)
        if spec["before"].get("ended"):  # as END RACE does it: with the results of the mode
            g.call(0x4F0530)
            g.step(2)
        g.scripted(False)
    args = dict(spec["race"])
    g.w32(0x8FDC34, 13)
    settings(g, **spec.get("settings", {}))
    if "cup" in args:
        g.setting(0xE0, 0 if args.get("manual") else 1)  # what the race before has set stays
        return g.cup_race(args["cup"], args["round"])
    g.race(args.pop("track"), **dict(dict(manual=False), **args))


def main():
    a = sys.argv[1:]
    if len(a) < 2:
        sys.exit(__doc__ + "\n" + " ".join(dict(RACES, **oracle())))
    from navigate import Game

    jobs = 2
    if "-j" in a:
        jobs = int(a.pop(a.index("-j") + 1))
        a.remove("-j")
    if a[0] == "keep":
        for name in a[1:]:
            shutil.copy(WORK + name + ".json", DATA + name + ".json")
        return None
    names = a[2:] or list(dict(RACES, **oracle()))
    os.makedirs(WORK, exist_ok=True)
    if a[0] == "stand":
        return stand(Game, int(a[1]))
    if a[0] == "live":
        return live(Game, int(a[1]), names)
    # the game runs only while it makes snapshots
    for k in range(0, len(names), BATCH):
        with Game(int(a[1])) as g:
            g.unlock_all()
            made = [name for name in names[k : k + BATCH] if snapshot(g, name, lookup(name))]
        with multiprocessing.get_context("spawn").Pool(jobs, maxtasksperchild=1) as pool:
            pool.starmap(job, [(name, lookup(name)) for name in made], chunksize=1)


# where the port found no ground under a cone or a token
HOLES = dict(
    DRIVING_SKILLS="ALASAF ALASAR ALASBF ALASBR DTOWN2R FWAY1F FWAY1R ICECF ICEDF ICEDR PACAF PACAR PACBF PACBR PACCF PACCR SUN1R TOPAN1F TOPAN1R TOPAN2F TOPAN2R",
    SECONDS_OUT="FWAY1F FWAY1R JAPBR OVAL2F SUN1R TOPAN1F TOPAN2F TOPAN2R",
)


def stand(Game, n):
    """Pose of each cone or token when the race is loaded, before the first tick: the cones in the order in which they were made, the tokens in that of the file."""
    out = {}
    with Game(n, ttl=3000) as g:
        g.unlock_all()
        for mode, tracks in HOLES.items():
            for track in tracks.split():
                g.race(track, mode=mode, ai=0, laps=1, difficulty=1)
                found, e = [], g._u(g._u(g._u(0x8DB740 + (4 if mode == "SECONDS_OUT" else 36)) + 4))
                while e:
                    d = g._u(e + 4)
                    if mode == "SECONDS_OUT":
                        found.append(g.rd(d + 0x2C, 64))
                        e = g._u(d + 0x10)
                    else:
                        if g.rd(d + 0xA8, 1)[0] & 8:  # a cone of the mode
                            found.append(g.rd(d + 0x14, 64))
                        e = g._u(d + 4)
                rows = [b"".join(m[16 * i : 16 * i + 12] for i in range(4)) for m in found]
                if mode != "SECONDS_OUT":
                    rows.reverse()
                out[f"{mode} {track}"] = "".join(f"{zlib.crc32(r):08x}" for r in rows)
                print(mode, track, len(rows), flush=True)
    with open(DATA + "stand.json", "w") as f:
        json.dump(out, f, indent=0)
        f.write("\n")


def snapshot(g, name, spec):
    for _ in range(2):
        try:
            start(g, spec)
            g.snapshot(WORK + name)
            return True
        except (RuntimeError, OSError) as x:  # TimeoutError is an OSError
            print(name, "FAILED", repr(x)[:300], flush=True)
            shutil.rmtree(WORK + name, ignore_errors=True)
            g.stop()
            g.boot()
            g.unlock_all()
    return False


def live(Game, n, names):
    """Also writes WORK/live/NAME.json, .raw and .bin of what the running game did, for the test."""
    from world_dump import Dump

    os.makedirs(WORK + "live", exist_ok=True)
    with Game(n, ttl=5000) as g:
        g.unlock_all()
        for name in names:
            with open(WORK + name + ".json") as f:
                spec = json.load(f)
            start(g, spec)
            g.w32(0x8FDC34, spec["row"])
            g.w32(0x592C10, spec["row"])  # the gate has it for the first tick already
            g.snapshot(WORK + name + "_live")
            d = Dump(WORK + name + "_live", fresh=True)
            shutil.rmtree(WORK + name + "_live")
            numbers = Numbers(g)
            # the samples depend on the generator, and that on the races before
            head = dict(spec, heard=None, **clocks(g, numbers))
            first = numbers.tick()
            d.state("0", g.rd)
            g.scripted()
            intro = spec.get("intro", 0)
            size = [len(r) for r in first]
            crc, low = 0, []
            k, held, bad = 0, {}, None
            events = list(spec.get("events", ()))
            out = open(WORK + "live/" + name + ".raw", "wb")
            with open(WORK + name + ".raw", "rb") as raw:
                for tick in range(spec["ticks"] + 1):
                    t = tick - 1 - spec["go"]
                    if tick and tick - 1 == intro:
                        g.skip_intro()
                    while events and events[0][0] == t:
                        happen(g, numbers, events.pop(0))
                    while k < len(spec["drives"]) and spec["drives"][k][0] == t:
                        held[spec["drives"][k][1]] = spec["drives"][k][2:]
                        k += 1
                    if tick and held:
                        for i, c in humans(g):
                            a, b, w, m, h, *q = held[i]
                            g.controls(c, throttle=a, brake=b, steer=w, boost=m, handbrake=h, **(dict(gear_up=q[0], gear_down=q[1]) if q else {}))
                    if tick:
                        g.step()
                    want = [raw.read(q) for q in size]
                    got = numbers.tick() if tick else first
                    for row in got:
                        crc = zlib.crc32(row, crc)
                        out.write(row)
                    low.append(crc & 0xFFFF)
                    if got[0][:1] != b"\x06":
                        head.setdefault("started", tick)
                    # generator and clock go on from race to race
                    diff = [i for i in range(1, len(size)) if got[i] != want[i]]
                    if got[0][:4] != want[0][:4]:
                        diff.append(0)
                    if diff and tick and not bad:
                        bad = tick, diff
                    if tick and (tick % 600 == 0 or tick == spec["ticks"] or bad and tick < bad[0] + 3):
                        d.state(str(tick), g.rd)
            out.close()
            d.save(WORK + "live/" + name + ".bin")
            head.update(crc=crc, hashes="".join(f"{v:04x}" for v in low), results=list(struct.unpack("<19i", g.rd(g._u(FLOW) + 0xC44, 0x4C))))
            with open(WORK + "live/" + name + ".json", "w") as f:
                json.dump(head, f)
            g.scripted(False)
            print(name, f"live and emulator identical, {spec['ticks']} ticks" if bad is None else f"DIFFERENT from tick {bad}", flush=True)


if __name__ == "__main__":
    main()
