#!/usr/bin/env python3
"""Whole races of the special modes for rust/crates/fr3-sim/tests/sim-modes-special_whole.rs: from the loaded race over intro, countdown and GO to a second
after the end, in the original's own ticks, driven by a pilot whose controls are written down.

  PY=~/.local/share/fr3-tools/venv/bin/python
  $PY sim-modes-special_whole.py live N [NAME ...]    snapshots of the loaded races from the running game: artifacts/reference/work/sim-modes-special/NAME
                                                      (700 MB each: delete them when done)
  $PY sim-modes-special_whole.py run [NAME ...]       runs them in the emulator; writes tests/data/sim-modes-special_whole_NAME.bin and .json
  $PY sim-modes-special_whole.py thin NAME ...        leaves out most states of a file (for the crate): the loaded race, GO, two in the middle, the last three stay
  $PY sim-modes-special_whole.py check N [NAME ...]   the same controls in the running game, against the emulator: races without AI cars
States: "loaded", then tick numbers: ticks in which the rules counted something (a few), every 1500th, the end and a second later."""

import json
import os
import random
import struct
import sys
import zlib

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
WORK = R + "/artifacts/reference/work/sim-modes-special/"
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-modes-special_whole_"
OVERTAKE, DRAFTING, RACELINE, RELAY, SKILLS, SECONDS = 4, 6, 7, 8, 9, 10
FLOW = 0x5917B4

RACES = dict(
    overtake=dict(track="SANTA1F", car="MUSTANG_GTR", mode="OVERTAKE", ai=5, difficulty=3),
    overtake_easy=dict(track="OVAL2F", car="F150", mode="OVERTAKE", ai=5, difficulty=1),
    drafting=dict(track="ENGCR", car="GT90", mode="DRAFTING", ai=5, difficulty=2),
    raceline=dict(track="TOVAL1F", car="66_GT40", mode="RACELINE", laps=2, ai=5, difficulty=3),
    overtake_win=dict(track="OVAL2F", car="FORD_GT", mode="OVERTAKE", ai=5, difficulty=1),
    relay=dict(challenge="EURO_3"),
    drafting_win=dict(track="OVAL2F", car="MUSTANG_GTR", mode="DRAFTING", ai=5, difficulty=1),
    skills_win=dict(track="OVAL1F", car="FORD_GT", mode="DRIVING_SKILLS", laps=1, ai=0, difficulty=1),
    seconds_win=dict(track="OVAL1F", car="FORD_GT", mode="SECONDS_OUT", laps=1, ai=0, difficulty=1),
    skills=dict(track="JUNGB", car="F150", mode="DRIVING_SKILLS", laps=1, ai=0, difficulty=1),
    seconds=dict(track="TSCHILT", car="FORD_GT", mode="SECONDS_OUT", laps=1, ai=0, difficulty=2),
    relay_split=dict(split_relay=("TOVAL1F", "COBRA", "MUSTANG_GTR")),
    raceline_split=dict(track="ICEBF", car="F150", p2="COBRA", mode="RACELINE", laps=1, ai=4, flow=3, difficulty=2),
    # the original crashes at the banner of the first contact, which comes before there is a HUD: it is left out
    overtake_split=dict(track="OVAL1F", car="FORD_GT", p2="COBRA", mode="OVERTAKE", ai=4, flow=3, difficulty=2),
    drafting_split=dict(track="TSCHILT", car="COBRA", p2="FORD_GT", mode="DRAFTING", ai=4, flow=3, difficulty=1),
    skills_split=dict(track="OVAL1F", car="COBRA", p2="FORD_GT", mode="DRIVING_SKILLS", laps=1, ai=0, flow=3, difficulty=1),
    seconds_split=dict(track="OVAL1F", car="GT90", p2="COBRA", mode="SECONDS_OUT", laps=1, ai=0, flow=3, difficulty=3),
)


def relay_file(track, one, two):
    """A race file of two human teams, as the menus make them in split screen."""
    lines = [f":TRACK {track}", ":GAMEPLAY RELAY", ":NUMBER_OF_LAPS 3"]
    order = [(one, "PLAYER_ONE", 0), (two, "PLAYER_TWO", 1), (one, "", 0), (one, "", 0), (two, "", 1), (two, "", 1)]
    for car, player, team in reversed(order):
        lines += [":PARTICIPANT"] + ([f"\t:PLAYER_INDEX {player}"] if player else [])
        lines += [f"\t:TEAM {team}", f"\t:CAR {car}", f"\t:CONTROL {'PLAYER_ACTIVE' if player else 'PLAYER_INACTIVE'}"]
    path = WORK + "relay_split_race"
    os.makedirs(WORK, exist_ok=True)
    with open(path + ".DAT", "w", newline="\r\n") as f:
        f.write("\n".join([*lines, ":END", ""]))
    return path


def load(g, name):
    from navigate import DATA as GAME

    race = RACES[name]
    if "challenge" in race:
        g.challenge(race["challenge"], difficulty=2)
    elif "split_relay" in race:
        track, one, two = race["split_relay"]
        path = relay_file(track, one, two)
        g.race(track, car=one, flow=3, file=os.path.relpath(path, GAME + "/GAMEPLAY"), difficulty=2)
    else:
        if name == "overtake_split":
            g.patch(0x531E70, b"\xc3", g.rd(0x531E70, 1))
        g.race(**race)


def live(n, wanted):
    from navigate import Game

    with Game(n) as g:
        g.unlock_all()
        for name in wanted:
            load(g, name)
            print(name, g.snapshot(WORK + name), flush=True)


class Pilot:
    """Drives the car of a human. Steps of 1/32 for the wheel."""

    def __init__(p, s, mode, seed, win):
        p.s, p.mode, p.rng, p.win = s, mode, random.Random(seed), win
        p.boost = 0
        p.side = {}

    def goal(p, i):
        s, d = p.s, p.s.data[i]
        u = s._f(d + 0x68)
        length = s._f(s._u(0x8F9E30) + 0x48)
        goal, top = s._f(d + 0x104), 80.0 if p.win else 60.0
        own = s._f(d + 0x100) + s._f(d + 0x104)
        if p.mode == SKILLS:
            t = s._u(s._u(d + 0x1FC) + 4)
            if s._u(t + 0x3C) == 2:
                goal, top = s._f(t + 0x1C), 41.0 if p.win else 27.0
        elif p.mode == SECONDS:
            ahead = [(s._f(x + 0x24) - u, x) for x in s.tokens if s._u(x + 0x1C) == 1 and 0.0005 < s._f(x + 0x24) - u < 90 / length]
            good = [t for t in ahead if s._u(t[1] + 0x18) != 4]
            if good:
                goal = s._f(min(good)[1] + 0x20)
            top = 42.0 if p.win else 27.0
        elif p.mode in (DRAFTING, RELAY):
            target = s._u(0x8E1100) if p.mode == DRAFTING else s._u(0x8E135C + 4 * p.slot(i))
            if target:
                x = s._u(target + 4)
                gap = (s._f(x + 0x64) - s._f(d + 0x64)) * length
                if 0 < gap < 90:
                    goal = s._f(x + 0x100) + s._f(x + 0x104)
                    top = s._f(x + 0xD4) + max(-4.0, min(25.0 if p.win else 10.0, (gap - 11.0) * 0.6))
        elif p.mode == OVERTAKE:
            for x in s.data:
                if x == d or s._u(x + 0x1F4) not in (0, 0xFFFFFFFF):
                    continue
                gap = ((s._f(x + 0x68) - u) % 1.0) * length
                near = 110 if p.win else 55
                if gap < near:
                    other = s._f(x + 0x100) + s._f(x + 0x104)
                    side = p.side.setdefault(x, 1 if own > other else -1) if gap < near - 10 else (1 if own > other else -1)
                    if p.win and abs(other + 4.5 * side) > 6.0:
                        side = p.side[x] = -1 if other > 0 else 1
                    goal = other + 4.5 * side
                    top = 62.0 if p.win else 48.0
                    break
                p.side.pop(x, None)
        return goal, top

    def slot(p, i):
        return 0 if p.s._u(0x8E1354) == p.s.grid[i] else 1

    def drive(p, i):
        from emu import Emu

        f, s, d = Emu.f, p.s, p.s.data[i]
        u, speed = s._f(d + 0x68), s._f(d + 0xD4)
        length = s._f(s._u(0x8F9E30) + 0x48)
        goal, top = p.goal(i)
        q = s.scratch(64)
        look = (u + max(12.0, speed * 0.65) / length) % 1.0
        node = s.call(0x5284D0, stack=[f(look), 0])[0]
        s.call(0x529440, stack=[f(look), node, f(goal), q])
        x, z = s._f(q) - s._f(d + 0x44), s._f(q + 8) - s._f(d + 0x4C)
        right = x * s._f(d + 0x14) + z * s._f(d + 0x1C)
        ahead = x * s._f(d + 0x34) + z * s._f(d + 0x3C)
        gain = 2.5 * min(1.0, 14.0 / max(speed, 1.0))
        if p.mode == OVERTAKE and p.win:
            gain = min(0.8, 35.0 / max(speed, 1.0))
        steer = max(-1.0, min(1.0, gain * right / max(1.0, abs(ahead))))
        # slower where the road turns
        turn = abs(s._f(s._u(s._u(0x8F9E30) + 0x30) + 4 * s.call(0x5284D0, stack=[f((u + 1.6 * speed / length) % 1.0), 0])[0]))
        if 0 < turn < 3000:
            top = min(top, max(12.0, ((20.0 if p.win or p.mode == OVERTAKE else 12.0) * turn) ** 0.5))
        if p.mode == RACELINE:
            charge = s._f(0x8E12A0)
            p.boost = 1 if (charge > 1.5 or p.boost and s._f(0x8E12A0) > 0) and p.rng.random() > 0.004 else 0
            if p.rng.random() < 0.002:
                p.boost = 1
        return (
            1.0 if speed < top else 0.0,
            0.625 if speed > top + 4 else 0.0,
            round(steer * 32) / 32,
            p.boost,
        )


def tokens(s):
    out, t = [], s._u(s._u(s._u(0x8DB740 + 4) + 4))
    while t:
        out.append(s._u(t + 4))
        t = s._u(s._u(t + 4) + 0x10)
    return out


def targets(s, mode):
    """What the rules read of the tables when they are made, as bits."""
    from emu import Emu

    def number(a, **k):
        return Emu.f(s.call(a, **k).st0)

    track, level = s.call(0x49C580).eax, s.call(0x4A1520).eax
    # the class of player 1's car, and that of the first car of the session
    first = next(i for i, g in enumerate(s.grid) if s.call(0x4F0900, eax=0).eax == g)
    timed = s._u(s._u(s.data[first] + 0x208) + 0x158)
    group = s._u(s._u(s.data[0] + 0x208) + 0x154)
    times = s.call(0x523250, eax=track).eax

    def table(a, c):
        return number(a, eax=track, edx=c, ebx=level)

    def base(d):
        return number(0x4D1910, eax=times, edx=timed, ebx=d)

    def factor(n):
        return number(0x4D1700, eax=mode, edx=level, ebx=n)

    if mode == OVERTAKE:
        return [table(a, group) for a in (0x523F00, 0x523F20, 0x523F40, 0x523F60)]
    if mode == DRAFTING:
        return [table(0x523EC0, group)]
    if mode == RACELINE:
        return [base(3)]
    if mode == SKILLS:
        return [factor(1), factor(2), factor(3), base(level), table(0x523E40, timed)]
    if mode == SECONDS:
        return [factor(1), factor(2), base(3), table(0x523E20, timed)]
    return []


def run(name):
    from trace import Sim
    from world_dump import Dump

    # "raceline_slow": the snapshot of "raceline" with three substeps in a tick (22.5 frames per second)
    snapshot = WORK + name.removesuffix("_slow")
    s = Sim(snapshot, index=26 if name.endswith("_slow") else 13)
    e = s.e
    # a limit of instructions slows the emulator down for good
    whole = s.call
    s.call = lambda *a, **k: whole(*a, max_insn=0, **k)
    flow = s._u(FLOW)
    mode = s._u(flow + 0x30)
    s.grid = [s._u(c[1] + 0xC) for c in s.cars()]
    s.data = [s._u(c + 4) for c in s.grid]
    s.tokens = tokens(s) if mode == SECONDS else []
    said, texts, layout = [], {}, [0]

    def text(e):
        n = e.reg("eax")
        if n not in texts:
            texts[n] = e.alloc(16)
            e.w(texts[n], f"<{n:x}>\0".encode("utf-16le"))
        return texts[n]

    def wide(a):
        return e.r(a, 128).decode("utf-16le", "replace").split("\0")[0]

    def say(line):
        said.append([s.n + 1, line])

    e.hook(0x4F9630, text)
    e.watch(0x52D810, lambda e: layout.__setitem__(0, e.reg("eax")))
    e.hook(0x531E70, lambda e: s._u(flow + 0xC10) != 6 and say(f"banner {layout[0]} {wide(e.reg('eax'))}") or None)
    e.hook(0x532090, lambda e: say(f"banner2 {layout[0]} {wide(e.reg('eax'))} {wide(e.reg('edx'))}"))
    e.hook(0x531B70, lambda e: say(f"bonus {wide(e.reg('eax'))} {e.reg('edx'):x}"))
    e.watch(0x51D600, lambda e: say(f"say {e.reg('eax'):x} {e.reg('edx')}"))
    e.watch(0x51CE20, lambda e: say(f"play {e.reg('eax')}"))
    d = Dump(snapshot)
    d.state("loaded", s.rd)
    tables = targets(s, mode)
    pilots = [Pilot(s, mode, seed, "win" in name) for seed in (1, 2)]
    drives, last = [], {}
    kept, still, over, heard = 0, {}, 0, 0
    # what the rules counted: some of these ticks are kept as states
    counters = {OVERTAKE: (0x8E1224, 0x8E1234), DRAFTING: (0x8E1090,), RACELINE: (0x8E12B0,), RELAY: (0x8E1354, 0x8E1358, 0x8E1308, 0x8E130C)}
    counters = {**counters, SKILLS: (0x8E1598,), SECONDS: (0x8E1378,)}[mode]

    def key():
        return [s._u(a) for a in counters] + [s._u(x + 0x1F4) for x in s.data] + [s._u(flow + 0xC10)]

    was = key()
    most = 30000
    while over < 60 and s.n < most:
        for i, c in enumerate(s.cars()):
            if s._u(c[2] + 0x11C) != 5:
                continue
            player = s._u(s._u(s.call(s.e.ru32(0x8DE8D0 + 0x68 * s._u(s.grid[i])), eax=s.grid[i], edx=4).eax + 4) + 0x28)
            if s.n % 4 == 0 or i not in last:
                t, b, w, n = pilots[player].drive(i)
                if last.get(i) != [t, b, w, n]:
                    drives.append([s.n, i, t, b, w, n])
                last[i] = [t, b, w, n]
            t, b, w, n = last[i]
            s.controls(c, throttle=t, brake=b, steer=w, boost=n)
        s.tick()
        now = key()
        ended = now[-1] != was[-1]
        if ended or s.n % 1500 == 0 or now != was and kept < 6 and s.n > still.get("at", 0) + 200:
            if now != was and not ended:
                kept += 1
                still["at"] = s.n
            d.state(str(s.n), s.rd)
        was = now
        over += now[-1] == 1
        if s.n % 1500 == 0:
            print("  ", name, s.n, [hex(x) for x in now], [round(s._f(x + 0x64), 3) for x in s.data], [round(s._f(x + 0xD4)) for x in s.data], len(said) - heard, flush=True)
            heard = len(said)
    d.state(str(s.n), s.rd)
    d.save(DATA + name + ".bin")
    results = list(struct.unpack("<19i", s.rd(flow + 0xC44, 0x4C)))
    with open(DATA + name + ".json", "w") as f:
        json.dump(dict(mode=mode, row=s.index, targets=tables, ticks=s.n, drives=drives, said=said, results=results), f)
        f.write("\n")
    print(name, "ticks", s.n, "results", results, "drives", len(drives), "said", len(said), flush=True)


BLOCKS = {RELAY: (0x8E1300, 0x15), SKILLS: (0x8E1588, 0x21), SECONDS: (0x8E1370, 0x1C)}


def repeat(x, step, name):
    """The controls of a race again, in the emulator or in the running game: places, speeds and numbers of the rules every 50 ticks."""
    with open(DATA + name + ".json") as f:
        race = json.load(f)
    director = x._u(x._u(x._u(x._u(0x8DB740 + 16) + 4)) + 4)
    # ticks since the race was made
    age = round(x._f(director + 0x88) / x._f(0x8E3550))
    at, count = BLOCKS[race["mode"]]
    held, drives, out = {}, race["drives"], []
    first = START.setdefault(name, age)
    for _ in range(first - age):
        step()
    k = 0
    for n in range(race["ticks"]):
        while k < len(drives) and drives[k][0] == n:
            held[drives[k][1]] = drives[k][2:]
            k += 1
        for i, c in enumerate(x.cars()):
            if x._u(c[2] + 0x11C) == 5 and i in held:
                t, b, w, boost = held[i]
                x.controls(c, throttle=t, brake=b, steer=w, boost=boost)
        step()
        if (n + 1) % 50 == 0:
            cars = [struct.unpack("<8I", x.rd(c[2] + 0x44, 12) + x.rd(c[2] + 0x64, 8) + x.rd(c[2] + 0xD4, 4) + x.rd(c[2] + 0x1D8, 4) + x.rd(c[2] + 0x1EC, 4)) for c in x.cars()]
            words = struct.unpack(f"<{count}I", x.rd(at, 4 * count))
            # pointers to cars differ from run to run
            out.append([n + 1, cars, [w for w in words if not 0x10000 < w < 0x30000000], x._u(x._u(FLOW) + 0xC10)])
    return out


def thin(name):
    """States after the first are differences from it, so any of them can go."""
    path = DATA + name + ".bin"
    with open(path, "rb") as f:
        image = zlib.decompress(f.read()[4:])
    count, at = struct.unpack_from("<I", image, 8)[0], 12
    states = []
    for _ in range(count):
        first = at
        at += 4 + struct.unpack_from("<I", image, at)[0]
        segments = struct.unpack_from("<I", image, at)[0]
        at += 4
        for _ in range(segments):
            at += 8 + struct.unpack_from("<I", image, at + 4)[0]
        states.append(image[first:at])
    last = max(2, count - 3)
    keep = sorted({0, 1, (2 + last) // 3, 2 * (1 + last) // 3, *range(last, count)})
    out = image[:8] + struct.pack("<I", len(keep)) + b"".join(states[i] for i in keep)
    with open(path, "wb") as f:
        f.write(struct.pack("<I", len(out)) + zlib.compress(out, 9))
    print(name, count, "states, kept", len(keep), os.path.getsize(path), "bytes")


START = {}


def check(n, wanted):
    from navigate import Game
    from trace import Sim

    want = {}
    for name in wanted:
        s = Sim(WORK + name, index=13)
        whole = s.call
        s.call = lambda *a, **k: whole(*a, **{"max_insn": 0, **k})  # noqa: B023
        want[name] = repeat(s, s.tick, name)
    with Game(n) as g:
        g.unlock_all()
        for name in wanted:
            load(g, name)
            g.scripted()
            got = repeat(g, g.step, name)
            bad = [a[0] for a, b in zip(got, want[name], strict=True) if a != b]
            print(name, "live and emulated:", len(got), "states,", f"first difference at tick {bad[0]}" if bad else "equal", flush=True)
            if bad:
                print(*[(a, b) for a, b in zip(got, want[name], strict=True) if a != b][0], sep="\n")
            g.scripted(False)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    if sys.argv[1] == "live":
        live(int(sys.argv[2]), sys.argv[3:] or list(RACES))
    elif sys.argv[1] == "thin":
        for race_name in sys.argv[2:]:
            thin(race_name)
    elif sys.argv[1] == "check":
        check(int(sys.argv[2]), sys.argv[3:] or ["seconds_win", "skills_win", "relay_split"])
    else:
        for race_name in sys.argv[2:] or list(RACES):
            run(race_name)
