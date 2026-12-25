#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-modes.rs: the rules of RACING, RACING_BOOST, ELIMINATION, DUEL and TIMEATTACK, the faders, the pre-race
timer and the end of a race, called one by one in the original on states that this script makes up.
  ~/.local/share/fr3-tools/venv/bin/python sim-modes_vectors.py [rules] [duel] [races] [prerace]        default: all
SNAP = the clean snapshot artifacts/reference/work/numeric-oracle/snapA (JAPBF, COBRA, at GO).
Writes sim-modes_*.bin (states "N before" and "N after") and sim-modes_*.json (step N: what was called and what it said to HUD, sound and records)."""

import json
import os
import random
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
from trace import Sim  # noqa: E402
from world_dump import Dump  # noqa: E402

SNAP = os.environ.get("SNAP", R + "/artifacts/reference/work/numeric-oracle/snapA")
DATA = R + "/rust/crates/fr3-sim/tests/data/sim-modes_"
FLOW, SESSION, GAMEPLAY = 0x5917B4, 0x592278, 0x5924DC
RACING, BOOST, ELIMINATION, DUEL, TIMEATTACK = 1, 2, 3, 5, 11
# drawing functions of the HUD callbacks and the bytes that they take from the stack
DRAWING = {0x52FB00: 0, 0x52FC60: 0, 0x52FD00: 12, 0x52FF40: 16, 0x530B90: 0, 0x530950: 4, 0x530870: 0, 0x5306D0: 8}


def f(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


class Rig(Sim):
    def __init__(s):
        super().__init__(SNAP)
        e = s.e
        s.flow = s._u(FLOW)
        s.session = s._u(s._u(SESSION) + 4)
        s.gameplay = s._u(s._u(GAMEPLAY) + 4)
        s.grid = [s._u(c[1] + 0xC) for c in s.cars()]
        s.data = [s._u(c + 4) for c in s.grid]
        s.sounds, s.messages, s.records, s.layout = [], [], [], 0
        e.hook(0x4F9630, lambda e: e.reg("eax"))  # a text is its number here
        e.hook(0x52D810, lambda e: setattr(s, "layout", e.reg("eax")))
        e.hook(0x531E70, lambda e: s.messages.append(f"banner {s.layout} {e.reg('eax'):x}"))
        e.hook(0x532090, lambda e: s.messages.append(f"banner2 {s.layout} {e.reg('eax'):x} {s.wide(e.reg('edx'))}"))
        for a, n in ((0x530CF0, "eliminated"), (0x5311B0, "beaten"), (0x5314B0, "new")):
            e.hook(a, lambda e, n=n: s.messages.append(f"{n} {s.names(e)}"))
        e.hook(0x51D600, lambda e: s.sounds.append(f"say {e.reg('eax'):x} {e.reg('edx')}"))
        e.hook(0x51CE20, lambda e: s.sounds.append(f"play {e.reg('eax')}"))
        e.hook(0x494030, lambda e: 1)
        e.hook(0x4940B0, s.loop, pop=4)
        e.hook(0x494130, lambda e: s.sounds.append("boost off") or 0)
        e.hook(0x51D140, lambda e: s.sounds.append(f"balance {e.reg('eax')}"))
        e.hook(0x51D3B0, lambda e: s.sounds.append("menu music"))
        e.hook(0x5327D0, s.record, pop=4)
        e.hook(0x498510, lambda e: None)
        e.hook(0x4792E0, lambda e: None, pop=4)
        for a, pop in DRAWING.items():
            e.hook(a, lambda e: None, pop=pop)

    def wide(s, a):
        return s.rd(a, 64).decode("utf-16le").split("\0")[0]

    def names(s, e):
        n = e.reg("edx")
        cars = e.ru32(e.reg("eax"), n) if n > 1 else [e.ru32(e.reg("eax"))]
        return " ".join(str(s.grid.index(c)) for c in cars)

    def loop(s, e):
        place = [f"{x:08x}" for a in ("edx", "ebx") for x in e.ru32(e.reg(a), 3)]
        s.sounds.append("boost " + " ".join(place))
        return 1

    def record(s, e):
        time = struct.unpack("<i", e.r(e.reg("esp") + 4, 4))[0]
        s.records.append([e.reg("ebx"), e.reg("ecx"), time])

    def flush(s):
        out = s.sounds, s.messages, s.records
        s.sounds, s.messages, s.records = [], [], []
        return dict(zip(("sounds", "messages", "records"), out, strict=True))

    def race(s, mode, humans=1, laps=3, flow=1, single=0):
        """Settings of a race; the first `humans` cars belong to players."""
        e = s.e
        e.wu32(s.flow + 0x10, laps)
        e.wu32(s.flow + 0x20, humans)
        e.wu32(s.flow + 0x30, mode)
        e.wu32(s.flow + 0xB90, flow)
        e.wu32(s.flow + 0xB98, single)
        e.wu32(s.session + 0x4C, humans)
        for i, c in enumerate(s.grid):
            driver = s._u(s.driver(c) + 4)
            e.wu32(driver + 0x28, i if i < humans else -1)
            e.wu32(s.data[i] + 0x11C, 5 if i < humans else 1)
            if i < 2:
                e.wu32(s.session + 0x1B4 + 4 * i, c if i < humans else 0)

    def driver(s, c):
        return s.call(s._u(s._u(c) * 0x68 + 0x8DE8D0), eax=c, edx=4).eax

    def order(s, cars, lap):
        """Running order: progress, lap fraction and finish state decide the places (0x4dd2c0)."""
        for n, i in enumerate(cars):
            u = 0.9 - 0.05 * n
            s.e.wf32(s.data[i] + 0x64, lap - 1 + u)
            s.e.wf32(s.data[i] + 0x68, u)
        s.call(0x4DD2C0)

    def place_of(s, i):
        return s.rd(s.data[i] + 0x1D8, 1)[0]

    def finish_of(s, i):
        return struct.unpack("<i", s.rd(s.data[i] + 0x1F4, 4))[0]

    def queue(s, kind, a=0, b=0, value=0.0):
        s.call(0x4F0040, eax=kind, edx=a, ebx=b, stack=[f(value)])

    def update(s):
        s.call(0x4F1940)

    def running(s):
        return s._u(s.gameplay + 0x33C) != 0


class Steps:
    """Pairs of states around calls."""

    def __init__(s):
        s.steps = []
        s.dump = Dump(SNAP)
        s.dump.state("start", s.fresh().rd)

    def step(s, what, call, **more):
        n = len(s.steps)
        s.rig.flush()
        s.dump.state(f"{n} before", s.rig.rd)
        call()
        s.dump.state(f"{n} after", s.rig.rd)
        s.steps.append(dict(what=what, **more, **s.rig.flush()))
        return s.steps[-1]

    def fresh(s):
        """The race of the snapshot again."""
        s.rig = Rig()
        return s.rig

    def save(s, name):
        s.dump.save(DATA + name + ".bin")
        with open(DATA + name + ".json", "w") as out:
            out.write("[\n" + ",\n".join(json.dumps(x) for x in s.steps) + "\n]\n")


def lap_race(s, t, rng, mode, humans, laps, **settings):
    """A race in which the cars cross the line in changing orders until the rules end it."""
    e = s.e
    s.race(mode, humans, laps, **settings)
    for d in s.data:
        e.wu32(d + 0x1F4, 0)
    t.step("init", lambda: s.call(0x4EFEE0, eax=mode))
    if mode == TIMEATTACK and rng.random() < 0.7:
        # laps around the target, as a player of the level drives
        target = s._f(0x8E1620)
    else:
        target = 80.0
    cars = list(range(6))
    for lap in range(1, laps + 3):
        rng.shuffle(cars)
        if mode == DUEL and rng.random() < 0.8:
            cars.remove(0)
            cars.insert(0, 0)
        s.order(cars, lap)
        by_place = sorted(range(6), key=s.place_of)
        crossing = [i for i in by_place if s.finish_of(i) == 0]
        if mode == TIMEATTACK:
            crossing = [i for i in crossing if i < humans]
        while crossing:
            k = rng.choice([1, 1, 1, 2, 3])
            now, crossing = crossing[:k], crossing[k:]
            for i in now:
                time = rng.choice([target, target * rng.uniform(0.97, 1.08), target - 1 / 64])
                e.wf32(s.data[i] + 0x1EC, time)
                s.queue(8, s.grid[i])
            if rng.random() < 0.1:
                s.queue(rng.choice([9, 10, 11, 12, 13]), s.grid[0], s.grid[1], 3.0)
            t.step("update", lambda: s.call(0x4F1940))
            draw(s, t, rng, humans)
            if not s.running():
                # the queue still runs after the end, without rules
                s.queue(8, s.grid[2])
                t.step("update", lambda: s.call(0x4F1940))
                return
            s.call(0x4DD2C0)


def draw(s, t, rng, humans):
    """The HUD callback of each view, player 2 first (the later director stands at the head of the list)."""
    if not s._u(0x8FA760) or rng.random() < 0.3:
        return
    e = s.e
    if s._u(s.flow + 0x30) == DUEL and s._u(0x8E1128) and rng.random() < 0.6:
        s.call(0x4F2700)  # the list of the beaten opponents is over
    dt = rng.choice([0.0166, 0.0166, 0.4, 0.0])
    e.wf32(0x8E3550, dt)

    def call():
        for p in reversed(range(humans)):
            s.call(s._u(0x8FA760), eax=s.grid[p], edx=p)

    if s._u(0x8E11F0) or s._u(0x8E1114) or s._u(0x8E12C0) or rng.random() < 0.1:
        t.step("hud", call, dt=f(dt), humans=humans)
    e.wf32(0x8E3550, 0.0166)


def rules():
    rng = random.Random(1)
    t = Steps()
    for mode, rounds in ((RACING, 5), (BOOST, 4), (ELIMINATION, 6), (TIMEATTACK, 4)):
        for n in range(rounds):
            s = t.fresh()
            humans = [1, 1, 2, 1, 2][n % 5] if mode != TIMEATTACK else 1 + n % 4 // 3
            laps = 3 if mode == ELIMINATION else rng.choice([1, 2, 3, 9 if mode == TIMEATTACK else 4])
            settings = dict(flow=2, single=3) if mode == TIMEATTACK and n % 2 else {}
            lap_race(s, t, rng, mode, humans, laps, **settings)
    # boost: pressed in every state, burns to the end
    s = t.fresh()
    e = s.e
    s.race(BOOST)
    s.call(0x4EFEE0, eax=BOOST)
    e.wf32(0x5948C8, 0.0166)
    for state in (6, 3, 1):
        for boosts in (2, 1, 0):
            for left in (0.0, 3.0):
                e.wu32(s.flow + 0xC10, state)
                e.w(s.data[0] + 0x1D9, bytes([boosts]))
                e.wf32(s.data[0] + 0x1E4, left)
                t.step("press", lambda: s.call(0x4F4050, eax=s.grid[0]))
    e.wu32(s.flow + 0xC10, 3)
    for left, control in ((7.0, 5), (0.02, 5), (0.0166, 5), (0.01, 1), (0.0, 1)):
        e.wf32(s.data[0] + 0x1E4, left)
        e.wu32(s.data[0] + 0x11C, control)
        t.step("burn", lambda: s.call(0x4F40F0, eax=s.grid[0]))
    # before GO the events are dropped, but not all of them
    for kinds in ([], [8], [9], [8, 9], [8, 8, 8, 8, 8], [5], [8, 5]):
        s = t.fresh()
        e = s.e
        s.race(RACING)
        s.call(0x4EFEE0, eax=RACING)
        e.wu32(s.flow + 0xC10, 6)
        for i, k in enumerate(kinds):
            s.queue(k, s.grid[i % 6], s.grid[1])
        t.step("update", s.update)
    # more events than the queue holds
    s = t.fresh()
    e = s.e
    s.race(RACING)
    s.call(0x4EFEE0, eax=RACING)
    for i in range(52):
        s.queue(9 if i < 48 else 8, s.grid[i % 6], s.grid[1])
    t.step("update", lambda: s.call(0x4F1940))
    # cars out and in again with the faders, tick by tick
    s = t.fresh()
    e = s.e
    e.wf32(0x8E3550, 0.0166)
    for i, fade in ((1, 0.0), (2, 0.1), (3, 3.0), (0, 2.0), (4, 0.25)):
        t.step("out", lambda i=i, fade=fade: s.call(0x4F0C00, eax=s.grid[i], stack=[f(fade)]), car=i, fade=f(fade))
    for n in range(190):
        call = lambda: s.call(0x4F7520)  # noqa: E731
        t.step("faders", call) if n < 3 or n in (14, 15, 16, 119, 120, 121, 179, 180, 181) else call()
    for i, fade in ((3, 1), (1, 0)):
        t.step("in", lambda i=i, fade=fade: s.call(0x4F0B40, eax=s.grid[i], edx=fade, stack=[f(1.0)]), car=i, fade=fade)
    s.call(0x4F7310, eax=s.grid[5], edx=1, stack=[f(5.0), f(5.0), f(0.2), f(1.0), 0, 0])
    s.call(0x4F7310, eax=s.grid[1], edx=4, stack=[f(1.0), f(1.0), f(0.5), f(1.0), 0, 0])
    s.call(0x4F7310, eax=s.grid[2], edx=3, stack=[f(1.0), f(1.0), f(0.25), f(0.75), 0, 0])
    for n in range(260):
        t.step("faders", call) if n % 29 == 0 or n in (30, 31, 47, 48, 49, 192, 193, 194) else call()
    t.save("rules")


def duel():
    """Whole duels; the cars are put on the road each time, so the bodies move."""
    rng = random.Random(5)
    t = Steps()
    for n in range(5):
        s = t.fresh()
        for c in s.cars():
            s.place(c, rng.uniform(0.0, 0.99), rng.uniform(-5, 5), rng.uniform(0, 70))
        lap_race(s, t, rng, DUEL, 1 + n // 4, 3)
    t.save("duel")


def races():
    """Whole races in the original's own ticks: the AI drives all cars, the player's too. A lap is short: soon after its line crossing each car is put on the road
    again shortly before the line. Every tick in which a car completes a lap gives a pair of states around 0x4f1940."""
    t = Steps()
    for mode, laps in ((RACING, 2), (BOOST, 3), (ELIMINATION, 3), (DUEL, 3), (TIMEATTACK, 2)):
        s = t.fresh()
        e = s.e
        s.race(mode, 1, laps)
        s.call(0x4EFEE0, eax=mode)
        e.wu32(s.data[0] + 0x11C, 1)
        for n, c in enumerate(s.cars()):
            if s._u(s.data[n] + 0x11C) == 1 and not (mode == DUEL and n):
                s.place(c, -0.004 - 0.0023 * n, -2.5 + 5 * (n % 2), 20.0)
        if mode == ELIMINATION:
            # the director of this mode has a timer for the change to another car (+0x54); the snapshot's has none
            director = s._u(s._u(s._u(0x8DB740 + 16) + 4))
            e.wu32(s._u(director + 4) + 0x54, e.alloc(16))
        call = {"back": 0, "open": False}

        def enter(e, s=s, call=call):
            count = s._u(s.gameplay + 0x18)
            if any(s._u(s.gameplay + 0x1C + 16 * i) == 8 for i in range(count)):
                s.flush()
                t.dump.state(f"{len(t.steps)} before", s.rd)
                call["back"], call["open"] = e.ru32(e.reg("esp")), True

        def leave(_e, s=s, call=call, mode=mode):
            if call["open"]:
                call["open"] = False
                if not s.sounds + s.messages:
                    t.dump.states.pop()  # many cars pass without an effect; a pair of states is 100 KB
                    return
                t.dump.state(f"{len(t.steps)} after", s.rd)
                t.steps.append(dict(what="update", mode=mode, tick=s.n, **s.flush()))

        e.watch(0x4F1940, enter)
        e.watch(0x4D2140, leave)  # behind the call in the list walk 0x4d20f0
        after = 0
        while not after and s.n < 2500:
            s.tick()
            after += s._u(s.flow + 0xC10) == 1
            for n, c in enumerate(s.cars()):
                lap = s.rd(s.data[n] + 0x1DA, 1)[0]
                if s._u(s.data[n] + 0x1F4) == 0 and s._f(s.data[n] + 0x64) < lap - 0.5:
                    s.place(c, lap - 0.03 - 0.0015 * s.place_of(n), -2.5 + 5 * (n % 2), 30.0)
        print("mode", mode, "over after", s.n, "ticks", flush=True)
    t.save("races")


def prerace():
    """From the end of the intro over the countdown to GO; the end of a race before GO."""
    t = Steps()
    s = t.rig
    e = s.e
    s.race(RACING)
    s.call(0x4EFEE0, eax=RACING)
    e.wu32(s.flow + 0xC10, 6)
    e.wf32(s.session + 0x78, 2.25)
    e.wu32(s.session + 0x60, 2)
    e.wu32(0x5948A8, 1)
    e.wf32(0x8E3550, 0.0166)
    e.wu32(0x8FBB28, 0, 0)  # the snapshot still shows GO
    session = s._u(SESSION)
    shown, last = [], 0

    def front(n):
        """The present step of the countdown when it is a new one: floats as bits, sound, speech, colour, alignment, fades, callback."""
        nonlocal last
        p = s._u(0x8FBB2C)
        if p and p != last:
            scale = e.ru32(e.ru32(p + 0x30) + 4, 4)
            shown.append([n, *e.ru32(p + 0x10, 6), *scale[2:], *scale[:2], *e.ru32(p + 0x38, 2), e.ru32(p + 0x44), e.ru32(p + 0x40), *s.rd(p + 7, 2), e.ru32(p + 0x5C)])
        last = p

    t.step("timer", lambda: s.call(0x4EC900, eax=session))
    for n in range(1, 240):

        def call():
            s.call(0x4EC900, eax=session)
            s.call(0x52D1D0)

        t.step("tick", call, n=n) if n in (1, 134, 135, 136, 137, 194, 195, 196, 239) else call()
        front(n)
    t.steps[-1]["shown"] = shown
    for timer in (2.25, 1.0):
        s = t.fresh()
        e = s.e
        s.race(RACING)
        s.call(0x4EFEE0, eax=RACING)
        e.wu32(s.flow + 0xC10, 6)
        e.wf32(s.session + 0x78, timer)
        s.queue(5)
        t.step("update", s.update)
    t.save("prerace")


if __name__ == "__main__":
    for name in sys.argv[1:] or ["rules", "duel", "races", "prerace"]:
        globals()[name]()
