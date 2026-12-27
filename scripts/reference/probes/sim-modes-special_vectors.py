#!/usr/bin/env python3
"""Test data of rust/crates/fr3-sim/tests/sim-modes-special.rs: the rules of OVERTAKE, DRAFTING, RACELINE, RELAY, DRIVING_SKILLS and SECONDS_OUT, called one by
one in the original on states that this script makes up, and inside whole races.
  ~/.local/share/fr3-tools/venv/bin/python sim-modes-special_vectors.py [overtake] [drafting] [raceline] [relay] [skills] [seconds] [races] [ribbon]     default: all
  ... ribbons SNAPSHOT...      the ribbons of other tracks, from snapshots of any races
Needs one snapshot at GO per mode in artifacts/reference/work/sim-modes-special/NAME, made by
  navigate.py N race TRACK --car CAR --mode MODE --difficulty D --wait go --snapshot DIR
  overtake OVAL1F FORD_GT OVERTAKE 2; drafting OVAL1F FORD_GT DRAFTING 1; raceline JAPBF COBRA RACELINE 1; relay JAPBF COBRA RELAY 3; skills JAPBF COBRA
  DRIVING_SKILLS 2; seconds JAPBF COBRA SECONDS_OUT 1.
Writes sim-modes-special_*.bin (states "N before" and "N after") and *.json (step N: what was called and what it said to HUD and sound)."""

import contextlib
import importlib.util
import json
import os
import random
import struct
import sys

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
sys.path.insert(0, R + "/scripts/reference")
from trace import Sim  # noqa: E402

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("standard", H + "/sim-modes_vectors.py")
V = importlib.util.module_from_spec(sp)
sp.loader.exec_module(V)
f = V.f

# another seed, other snapshots and another place for the files: more calls than the crate keeps (`SPECIAL_CALLS` of the Rust test compares them)
SEED = int(os.environ.get("SPECIAL_SEED", "0"))
SNAPS = os.environ.get("SPECIAL_SNAPS", R + "/artifacts/reference/work/sim-modes-special/").rstrip("/") + "/"
DATA = os.environ.get("SPECIAL_OUT", R + "/rust/crates/fr3-sim/tests/data/sim-modes-special_")
OVERTAKE, DRAFTING, RACELINE, RELAY, SKILLS, SECONDS = 4, 6, 7, 8, 9, 10
NAMES = {
    OVERTAKE: "overtake",
    DRAFTING: "drafting",
    RACELINE: "raceline",
    RELAY: "relay",
    SKILLS: "skills",
    SECONDS: "seconds",
}
# drawing functions of the HUD callbacks and the bytes that they take from the stack
DRAWING = {0x52FBB0: 0, 0x5308F0: 0, 0x5305D0: 8, 0x5306D0: 8}


class Rig(V.Rig):
    def __init__(s, snapshot):
        Sim.__init__(s, snapshot)
        # a snapshot of a race that is only loaded: on to GO
        while s._u(s._u(V.FLOW) + 0xC10) == 6:
            s.tick()
        e = s.e
        e.u.ctl_flush_tb()  # code that has run already would not see the hooks
        s.flow = s._u(V.FLOW)
        s.session = s._u(s._u(V.SESSION) + 4)
        s.gameplay = s._u(s._u(V.GAMEPLAY) + 4)
        s.grid = [s._u(c[1] + 0xC) for c in s.cars()]
        s.data = [s._u(c + 4) for c in s.grid]
        s.sounds, s.messages, s.records, s.layout = [], [], [], 0
        s.texts = {}
        e.hook(0x4F9630, s.text)
        e.hook(0x52D810, lambda e: setattr(s, "layout", e.reg("eax")))
        e.hook(0x531E70, lambda e: s.messages.append(f"banner {s.layout} {s.wide(e.reg('eax'))}"))
        e.hook(0x532090, lambda e: s.messages.append(f"banner2 {s.layout} {s.wide(e.reg('eax'))} {s.wide(e.reg('edx'))}"))
        e.hook(0x531B70, lambda e: s.messages.append(f"bonus {s.wide(e.reg('eax'))} {e.reg('edx'):x}"))
        e.hook(0x530570, lambda e: s.messages.append(s.wide(e.reg("eax"))))
        e.hook(0x51D600, lambda e: s.sounds.append(f"say {e.reg('eax'):x} {e.reg('edx')}"))
        e.hook(0x51CE20, lambda e: s.sounds.append(f"play {e.reg('eax')}"))
        e.hook(0x494030, lambda e: 1)
        e.hook(0x4940B0, s.loop, pop=4)
        e.hook(0x494130, lambda e: s.sounds.append("boost off") or 0)
        e.hook(0x51D140, lambda e: s.sounds.append(f"balance {e.reg('eax')}"))
        e.hook(0x51D3B0, lambda e: s.sounds.append("menu music"))
        e.hook(0x5327D0, s.record, pop=4)
        e.hook(0x498510, lambda e: s.sounds.append(f"feedback {e.reg('eax')} {e.reg('edx')}"))
        e.hook(0x4792E0, lambda e: None, pop=4)
        # cameras belong to another task
        e.hook(0x4E4E40, lambda e: None)
        e.hook(0x4E3390, lambda e: None)
        # the trigger of RELAY is in the snapshot; the test compares it with the one that the port adds
        e.hook(0x4EF490, lambda e: None, pop=16)
        s.metric = 0
        e.hook(0x4A1E80, lambda e: s.metric)
        e.hook(0x4A1520, lambda e: s._u(s.session + 0x7C))
        for a, pop in DRAWING.items():
            e.hook(a, lambda e: None, pop=pop)

    def text(s, e):
        n = e.reg("eax")
        if n not in s.texts:
            s.texts[n] = e.alloc(16)
            e.w(s.texts[n], f"<{n:x}>\0".encode("utf-16le"))
        return s.texts[n]

    def level(s, n):
        s.e.wu32(s.session + 0x7C, n)

    def targets(s, mode):
        """What the mode's init reads of the tables."""
        name = s.call(0x49C580).eax
        car = s._u(s.data[0] + 0x208)
        group, timed, level = s._u(car + 0x154), s._u(car + 0x158), s._u(s.session + 0x7C)

        def table(a, c):
            return s.call(a, eax=name, edx=c, ebx=level).st0

        def base(d):
            return s.call(0x4D1910, eax=s.call(0x523250, eax=name).eax, edx=timed, ebx=d).st0

        def k(n):
            return s.call(0x4D1700, eax=mode, edx=level, ebx=n).st0

        v = {
            OVERTAKE: lambda: [table(a, group) for a in (0x523F00, 0x523F20, 0x523F40, 0x523F60)],
            DRAFTING: lambda: [table(0x523EC0, group)],
            RACELINE: lambda: [base(3)],
            RELAY: lambda: [],
            SKILLS: lambda: [k(1), k(2), k(3), base(level), table(0x523E40, timed)],
            SECONDS: lambda: [k(1), k(2), base(3), table(0x523E20, timed)],
        }[mode]()
        return [f(x) for x in v]

    def dt(s, dt):
        s.e.wf32(0x8E3550, dt)

    def places(s):
        s.call(0x4DD2C0)

    def triggers(s):
        """(entity, data) in ascending lap fraction."""
        first = s._u(s.data[0] + 0x1FC)
        owner = s._u(s._u(first + 4))
        out, t = [], s._u(s._u(owner + 4))
        while t:
            out.append((t, s._u(t + 4)))
            t = s._u(s._u(t + 4) + 4)
        return out

    def tokens(s):
        out, t = [], s._u(s._u(s._u(0x8DB740 + 4) + 4))
        while t:
            out.append((t, s._u(t + 4)))
            t = s._u(s._u(t + 4) + 0x10)
        return out


class Steps(V.Steps):
    """States around calls, all from one snapshot."""

    def __init__(s, mode):
        s.snap = SNAPS + NAMES[mode]
        V.SNAP = s.snap
        super().__init__()

    def fresh(s):
        s.rig = Rig(s.snap)
        return s.rig

    def init(s, mode, humans=1, laps=3, cars=6):
        """The race of the snapshot again with new settings, and the rules' init."""
        r = s.rig
        if mode != RELAY:
            r.race(mode, humans, laps)
        for d in r.data:
            r.e.wu32(d + 0x1F4, 0)
        s.step("init", lambda: r.call(0x4EFEE0, eax=mode), targets=r.targets(mode))

    def update(s, **more):
        return s.step("update", s.rig.update, **more)

    def save(s, name):
        with contextlib.redirect_stdout(None):
            s.dump.save(DATA + name + ".bin")
        with open(DATA + name + ".json", "w") as out:
            out.write("[\n" + ",\n".join(json.dumps(x) for x in s.steps) + "\n]\n")


def overtake():
    rng = random.Random(SEED + 4)
    t = Steps(OVERTAKE)
    for n, (level, humans) in enumerate(((1, 1), (2, 1), (3, 1), (1, 2), (3, 1))):
        s = t.fresh()
        e = s.e
        s.level(level)
        t.init(OVERTAKE, humans)
        if n == 4:  # no time to lose
            e.wf32(0x8E123C, 0.9)
        # the cars stand in a queue, the player last; he overtakes one or two, and the overtaken ones come back at the head
        order = [i for i in range(6) if i]
        order.append(0)
        for k in range(400):
            s.dt(rng.choice([0.0166, 0.1, 0.25]))
            gone = [i for i in order if s.finish_of(i) == -2]
            if n != 4 and (k % 3 == 0 or n == 2):
                i = order.index(0)
                step = rng.choice([1, 1, 1, 1, 2]) if n != 2 else 1
                order.insert(max(0, i - step), order.pop(i))
            s.order(order, 1 + k // 60)
            if rng.random() < (0.08 if n != 2 else 0.0):
                for _ in range(rng.choice([1, 2, 5])):
                    s.queue(9, s.grid[0], s.grid[rng.randrange(1, 6)])
            passing = s.place_of(0) < 6 - s._u(0x8E1234)
            busy = s._u(s.gameplay + 0x18) or passing or rng.random() < 0.05
            (t.update if busy and len(t.steps) < 140 * (n + 1) else s.update)()
            if not s.running():
                break
            back = s._u(0x8E1234)
            call = lambda s=s: s.call(0x4F7520)  # noqa: E731
            # a fade that ends puts a car on the road again
            states = [s.rd(s._u(0x8E17A0 + 4 * i), 0x30) for i in range(15) if s._u(0x8E17A0 + 4 * i)]
            left = any(x[8] and x[9] and x[4] == 4 and struct.unpack_from("<f", x, 12)[0] <= s._f(0x8E3550) + 0.001 for x in states)
            t.step("faders", call) if left and back and len(t.steps) < 150 * (n + 1) else call()
            if s._u(0x8E1234) != back:
                head = [i for i in order if i and i not in gone]
                for i in head:  # the ones that were put in front again are first now
                    if s.rd(s._u(s.data[i] + 0xC0), 4) and s._f(s.data[i] + 0x64) > max(s._f(s.data[j] + 0x64) for j in range(6) if j != i):
                        order.remove(i)
                        order.insert(0, i)
        print("overtake", n, "steps", len(t.steps), "count", s._u(0x8E1224), "of", s._u(0x8E1228), "streak", s._u(0x8E1230), "running", s.running())
    t.save("overtake")


def drafting():
    rng = random.Random(SEED + 6)
    t = Steps(DRAFTING)
    for n, (level, humans) in enumerate(((1, 1), (2, 1), (3, 1), (1, 1), (2, 2))):
        s = t.fresh()
        e = s.e
        s.level(level)
        t.init(DRAFTING, humans)
        player = 0x8E1104
        if n in (0, 3):  # time enough to win, and nearly none
            e.wf32(0x8E10A0, 900.0 if n == 0 else 6.0)
        for k in range(6000 if n == 0 else 700):
            s.dt(rng.choice([0.0166, 0.0166, 0.05]))
            target = s._u(0x8E1100)
            hunter = s._u(player)
            m = s._u(s._u(hunter + 4) + 0xC0)
            e.wf32(m + 0xE4, rng.choice([0.0, 3.0, 12.0, 30.0]), rng.choice([0.0, 0.2, 0.26, 0.3, 0.9, 1.0]))
            wait = s._f(0x8E10B8) > 0
            special = rng.random()
            if target:
                at = s._f(s._u(target + 4) + 0x64)
                e.wf32(s._u(hunter + 4) + 0x64, at - rng.choice([0.01, 0.01, 0.01, 0.0999, 0.11, -0.02]))
            if target and special < 0.9:
                other = rng.choice([target] * 8 + [s.grid[-1]])
                s.queue(12, rng.choice([hunter] * 9 + [s.grid[2]]), other, rng.choice([0.24, 0.25, 0.6, 1.0]))
            if target and rng.random() < 0.02:
                pair = [hunter, target] if rng.random() < 0.5 else [target, hunter]
                s.queue(9, *pair) if rng.random() < 0.8 else s.queue(9, hunter, s.grid[3])
            near = s._f(0x8E10B0) <= 0.05 or s._f(0x8E10A0) <= 0.05
            record = near or (wait and rng.random() < 0.02) or rng.random() < (0.002 if n == 0 else 0.03)
            (t.update if record else s.update)()
            if not s.running():
                break
            draw = lambda s=s, humans=humans: [s.call(s._u(0x8FA760), eax=s.grid[p], edx=p) for p in reversed(range(humans))]  # noqa: E731
            due = s._f(0x8E10A4) <= 0
            if s._u(0x8E1100):
                s.metric = k % 2
                if due and k % 9 < (1 if n == 0 else 3) or rng.random() < 0.005:
                    t.step("hud", draw, dt=f(s._f(0x8E3550)), humans=humans, metric=k % 2)
                else:
                    draw()
        print("drafting", n, "steps", len(t.steps), "caught", s._u(0x8E1090), "running", s.running())
    t.save("drafting")


def raceline():
    rng = random.Random(SEED + 7)
    t = Steps(RACELINE)
    for n, (level, humans, laps) in enumerate(((1, 1, 1), (2, 1, 2), (3, 2, 1))):
        s = t.fresh()
        e = s.e
        s.level(level)
        t.init(RACELINE, humans, laps)
        held = [0, 0]
        on = 1.0
        for k in range(120 if n == 0 else 70):
            s.dt(0.0166 if rng.random() < 0.5 else 0.2)
            e.wf32(s.data[0] + 0x64, rng.choice([-0.01, 0.0, 0.3, 0.3, 0.3, 0.3]))
            c = s.cars()[0]
            if rng.random() < 0.2:
                s.place(c, rng.uniform(0.02, 0.98), 0.0, 0.0)
                on = rng.choice([0.2, 1.0, 1.8, 2.5, 3.5, 6.0])
            if rng.random() < 0.3:  # turned across the road
                e.wf32(s.data[0] + 0x34, *[rng.uniform(-1, 1) for _ in range(3)])
            e.wf32(s.data[0] + 0x100, rng.choice([-1, 1]) * on * rng.uniform(0.8, 1.1))
            e.wf32(s.data[0] + 0x10C, rng.choice([-1, 1]) * on * rng.uniform(0.8, 1.1))
            t.update() if k % 3 == 0 else s.update()
            for p in range(humans):
                if rng.random() < 0.15:
                    held[p] = not held[p]
                    what = "press" if held[p] else "release"
                else:
                    what = "held" if held[p] else "release"
                fn = {"press": 0x4F3B40, "held": 0x4F3B80, "release": 0x4F3BF0}[what]
                call = lambda s=s, fn=fn, p=p: s.call(fn, eax=s.grid[p])  # noqa: E731
                t.step(what, call, car=p) if rng.random() < 0.3 else call()
                if s._u(s.data[p] + 0xCC):
                    if s._u(s.data[p] + 0x27C) == 0:
                        e.wu32(s.data[p] + 0x27C, 1)  # the port says "off" also when nothing sounded
                    burn = lambda s=s, p=p: s.call(0x4F3C40, eax=s.grid[p])  # noqa: E731
                    t.step("burn", burn, car=p) if rng.random() < 0.2 else burn()
        cars = list(range(6))
        for lap in range(1, laps + 1):
            rng.shuffle(cars)
            s.order(cars, lap)
            for i in cars:
                e.wf32(s.data[i] + 0x1EC, rng.uniform(60, 90))
                s.queue(8, s.grid[i])
                if rng.random() < 0.6:
                    t.update()
                    s.places()
                if not s.running():
                    break
        if s.running():
            t.update()
        print("raceline", n, "steps", len(t.steps), "running", s.running())
    t.save("raceline")


def teams(s, humans=1):
    """The two teams that the menus make (0x526350); navigate.py starts the race with five ordinary rivals."""
    e = s.e
    e.wu32(s.flow + 0x20, humans)
    e.wu32(s.session + 0x4C, humans)
    second = [5, 6, 6] if humans == 2 else [1, 2, 2]
    for i, (control, team) in enumerate(zip([5, 6, 6, *second], [0, 0, 0, 1, 1, 1], strict=True)):
        e.wu32(s.data[i] + 0x11C, control)
        e.wu32(s.data[i] + 0x1DC, team)
        player = 0 if i == 0 else 1 if control == 5 else -1
        e.wu32(s._u(s.driver(s.grid[i]) + 4) + 0x28, player)
        if player >= 0:
            e.wu32(s.session + 0x1B4 + 4 * player, s.grid[i])


def relay():
    rng = random.Random(SEED + 8)
    t = Steps(RELAY)
    for n, humans in enumerate((1, 1, 1, 2, 2)):
        s = t.fresh()
        e = s.e
        teams(s, humans)
        t.init(RELAY, humans)
        trig = [a for a, d in s.triggers() if s._u(d + 0x3C) == 3][0]
        drafts = [rng.choice([True, False]) for _ in range(6)]
        turn = 0
        lap = [1, 1]
        while s.running() and turn < 9:
            for d in s.data:
                e.wf32(d + 0x1EC, rng.uniform(50, 90))
            for slot in rng.sample([0, 1], 2):
                runner = s._u(0x8E1354 + 4 * slot)
                if not runner or s._u(s._u(runner + 4) + 0x1F4) != 0:
                    continue
                d = s._u(runner + 4)
                e.wf32(d + 0xD4, rng.uniform(20, 70))
                e.wf32(d + 0x64, lap[slot] - 1 + rng.choice([0.4, 0.983, 0.983, 0.983]))
                e.wf32(d + 0x68, s._f(d + 0x64) % 1.0)
                s.queue(13, runner, trig)
                s.dt(0.0166)
                t.update()
                if s._u(0x8E1308 + 4 * slot) and rng.random() < 0.3:
                    s.queue(13, runner, trig)  # again: too early
                    t.update()
            # over the line; a partner can only be drafted behind it
            for slot in rng.sample([0, 1], 2):
                runner = s._u(0x8E1354 + 4 * slot)
                if s.running() and s._u(s._u(runner + 4) + 0x1F4) == 0 and s._f(0x8E1348 + 4 * slot) > lap[slot] - 0.6:
                    s.queue(8, runner)
                    lap[slot] += 1
                    t.update()
                    s.places()
            draft = drafts[turn % 6]
            for _ in range(800):
                if not (s._u(0x8E1308) or s._u(0x8E130C)) or not s.running():
                    break
                s.dt(rng.choice([0.0166, 0.0333, 0.2]))
                left = min(s._f(0x8E1338 + 4 * i) if draft else 99 for i in (0, 1))
                limit = min(s._f(0x8E1340 + 4 * i) if s._u(0x8E1308 + 4 * i) else 99 for i in (0, 1))
                for slot in (0, 1):
                    runner, partner = s._u(0x8E1354 + 4 * slot), s._u(0x8E135C + 4 * slot)
                    m = s._u(s._u(runner + 4) + 0xC0)
                    e.wf32(m + 0xE4, rng.uniform(0, 40), rng.uniform(0, 1))
                    if draft and partner and rng.random() < 0.8:
                        s.queue(12, *rng.choice([[runner, partner]] * 8 + [[partner, runner], [runner, s.grid[0]]]), 0.01)
                near = left <= s._f(0x8E3550) + 0.01 or limit <= s._f(0x8E3550) + 0.01
                (t.update if near or rng.random() < 0.02 else s.update)()
                call = lambda s=s: s.call(0x4F7520)  # noqa: E731
                t.step("faders", call) if rng.random() < 0.02 else call()
            turn += 1
        print("relay", n, "steps", len(t.steps), "turns", turn, "laps", lap, "running", s.running())
    t.save("relay")


def skills():
    rng = random.Random(SEED + 9)
    t = Steps(SKILLS)
    for n, (level, humans, clean) in enumerate(((1, 1, 0.8), (2, 1, 1.0), (3, 1, 0.5), (1, 1, 0.9), (2, 2, 0.9))):
        s = t.fresh()
        e = s.e
        s.level(level)
        if n == 4:
            e.wu32(s.flow + 0x18, rng.randrange(1, 60))
        t.init(SKILLS, humans, 1)
        gates = [(a, d) for a, d in s.triggers() if s._u(d + 0x3C) == 2]
        if n == 3:
            e.wf32(0x8E15AC, 2.0)
        for k in range(62):
            a, d = gates[k % len(gates)]
            offset, radius = s._f(d + 0x1C), s._f(d + 0x20)
            if rng.random() < clean:
                lateral = offset + radius * rng.uniform(-0.99, 0.99)
            else:
                lateral = offset + rng.choice([-1, 1]) * radius * rng.choice([1.0, 1.0, 1.3])
                if rng.random() < 0.6:
                    cone = s._u(s._u(d + 0x40 + 4 * rng.randrange(2)) + 4)
                    e.w(cone + 0xA8, bytes([s.rd(cone + 0xA8, 1)[0] | 4]))
                    lateral = offset
            line = rng.uniform(-3, 3)
            who = k % humans
            e.wf32(s.data[who] + 0x100, lateral - line, line)
            s.queue(13, s.grid[who], a)
            s.dt(rng.choice([0.0166, 0.1, 0.3]))
            e.wu32(s.data[0] + 0x1F4, 0 if rng.random() < 0.95 else -1)
            t.update() if n < 3 or k % 4 == 0 or s._f(0x8E15AC) < 0.4 else s.update()
            for _ in range(rng.choice([0, 0, 3])):
                s.dt(0.1)
                s.update()
            if not s.running():
                break
        e.wu32(s.data[0] + 0x1F4, 0)
        if s.running():
            s.queue(8, s.grid[humans - 1])
            t.update()
        print("skills", n, "steps", len(t.steps), "passed", s._u(0x8E15A4), "combos", s._u(0x8E15A8), "running", s.running())
    t.save("skills")


def seconds():
    rng = random.Random(SEED + 10)
    t = Steps(SECONDS)
    for n, (level, humans) in enumerate(((1, 1), (2, 1), (3, 2), (1, 1))):
        s = t.fresh()
        e = s.e
        s.level(level)
        tokens = s.tokens()
        for _, d in tokens:
            if rng.random() < 0.05:
                e.wu32(d + 0x18, rng.choice([2, 3]))
        t.init(SECONDS, humans, 1)
        if n == 3:
            e.wf32(0x8E1390, 1.5)
        rng.shuffle(tokens)
        if n == 2:  # good ones until none is missing
            tokens = [x for x in tokens if s._u(x[1] + 0x18) != 4]
        for k in range(70):
            if tokens:
                a = tokens.pop()[0]
                for _ in range(rng.choice([1, 1, 2, 3])):
                    s.queue(10, s.grid[k % humans], a)
            s.dt(rng.choice([0.0166, 0.1, 0.3]))
            e.wu32(s.data[0] + 0x1F4, 0 if rng.random() < 0.95 else -1)
            t.update() if k % 3 == 0 or n == 3 or s._u(0x8E1378) == 0 and k % 2 else s.update()
            if not s.running():
                break
        e.wu32(s.data[0] + 0x1F4, 0)
        if s.running():
            s.queue(8, s.grid[humans - 1])
            t.update()
        print("seconds", n, "steps", len(t.steps), "left", s._u(0x8E1378), "of", s._u(0x8E138C), "running", s.running())
    # the tokens turn; the car drives into them
    s = t.fresh()
    e = s.e
    tokens = s.tokens()
    hits = 0
    for k in range(60):
        s.dt(rng.choice([0.0166, 0.0333, 1.5]))
        t.step("turn", lambda: [s.call(0x4ED490, eax=a) for a, _ in tokens]) if k < 6 else None
        d = rng.choice(tokens)[1]
        i = rng.choice([0, 0, 0, 1]) if len(s.grid) > 1 else 0
        s.place(s.cars()[i], s._f(d + 0x24) + rng.uniform(-6, 6) / 4407.0, s._f(d + 0x20) + rng.uniform(-3, 3), 0.0)
        if rng.random() < 0.3:
            token = rng.choice(tokens)[1]
            e.wu32(token + 0x1C, rng.choice([1, 2, 3, 0]))
        slot = 0x8ECF88 + 0x31C * i
        e.wu32(slot + 0x2C8, 0 if rng.random() < 0.7 else 1)
        e.wu32(s.gameplay + 0x18, 0)
        t.step("contacts", lambda: s.call(0x506520))
        hits += s._u(s.gameplay + 0x18)
    print("tokens: events", hits)
    t.save("seconds")


def race(mode, most, limit, jump):
    """A race in the original's own ticks, driven by [`pilot`]. Pairs of states around 0x4f1940 of the ticks in which the queue holds something. `jump`: at
    this tick every car goes to shortly before the line."""
    t = Steps(mode)
    s = t.rig
    e = s.e
    if mode == RELAY:
        teams(s)
        s.call(0x4EFEE0, eax=mode)
    if mode == RACELINE:
        e.wu32(0x8E128C, 1)
    # particles and skid marks fill an image and mean nothing to the rules: those of the start stand in all states
    pool = s._u(0x590688)
    still = [(pool, 1500 * 0x50), (0x898000, 0x18000)]
    first = {a: s.rd(a, n) for a, n in still}

    def rd(a, n):
        b = bytearray(s.rd(a, n))
        for at, size in still:
            lo, hi = max(a, at), min(a + n, at + size)
            if lo < hi:
                b[lo - a : hi - a] = first[at][lo - at : hi - at]
        return bytes(b)

    limits = {5: 9, 8: 9, 9: 2, 10: 5, 12: 3, 13: 7}
    kept, last = {}, {}
    call = {"open": False}

    def enter(_e):
        count = s._u(s.gameplay + 0x18)
        kinds = {s._u(s.gameplay + 0x1C + 16 * i) for i in range(count)}
        keep = False
        for k in kinds:
            if k in limits and kept.get(k, 0) < limits[k] and s.n >= last.get(k, -99) + (60 if k in (9, 12) else 0):
                keep = True
                last[k] = s.n
                kept[k] = kept.get(k, 0) + 1
        if keep and len(t.steps) < most:
            s.flush()
            t.dump.state(f"{len(t.steps)} before", rd)
            call["open"] = True

    def leave(_e):
        if call["open"]:
            call["open"] = False
            t.dump.state(f"{len(t.steps)} after", rd)
            t.steps.append(dict(what="update", mode=mode, tick=s.n, **s.flush()))

    e.watch(0x4F1940, enter)
    e.watch(0x4D2140, leave)  # behind the call in the list walk 0x4d20f0
    after = 0
    while after < 3 and s.n < limit:
        human = next((i for i in range(len(s.grid)) if s._u(s.data[i] + 0x11C) == 5), None)
        if human is not None:
            pilot(s, human, mode)
        if s.n == jump:
            for n, c in enumerate(s.cars()):
                if s._u(s.data[n] + 0x11C) in (1, 5) and s._u(s.data[n] + 0x1F4) in (0, 0xFFFFFFFF):
                    s.place(c, 0.975 - 0.002 * n, -2.5 + 5 * (n % 2), 30.0)
                    e.wu32(s.data[n] + 0x1F4, 0)
        s.tick()
        after += s._u(s.flow + 0xC10) == 1
    print(NAMES[mode], "ticks", s.n, "steps", len(t.steps), "events", kept, "over", after > 0, flush=True)
    t.save("race_" + NAMES[mode])


def races():
    """Runs [`race`] for every mode in turn."""
    race(OVERTAKE, 10, 900, -1)
    race(DRAFTING, 10, 1500, -1)
    race(RACELINE, 8, 700, 300)
    race(RELAY, 12, 2400, 5)
    race(SKILLS, 12, 1300, 900)
    race(SECONDS, 12, 1300, 900)


def pilot(s, i, mode):
    """Drives the car of the player: towards the racing line, the next gate, the next good token or the car in front."""
    d = s.data[i]
    u, speed = s._f(d + 0x68), s._f(d + 0xD4)
    goal, top = s._f(d + 0x104), 45.0
    if mode == SKILLS:
        t = s._u(s._u(d + 0x1FC) + 4)
        if s._u(t + 0x3C) == 2:
            goal, top = s._f(t + 0x1C), 32.0
    elif mode == SECONDS:
        ahead = [(s._f(x + 0x24) - u, x) for _, x in s.tokens() if s._u(x + 0x1C) == 1 and 0 < s._f(x + 0x24) - u < 0.02]
        if ahead:
            goal = s._f(min(ahead)[1] + 0x20)
        top = 30.0
    elif mode in (OVERTAKE, DRAFTING, RELAY):
        top = 60.0
        if mode != OVERTAKE:
            target = s._u(0x8E1100) if mode == DRAFTING else s._u(0x8E135C)
            if target:
                x = s._u(target + 4)
                gap = (s._f(x + 0x64) - s._f(d + 0x64)) * s._f(s._u(0x8F9E30) + 0x48)
                if 0 < gap < 60:
                    goal = s._f(x + 0x100) + s._f(x + 0x104)
                    top = s._f(x + 0xD4) + max(-3.0, min(8.0, (gap - 9.0) * 0.8))
    # aim at a point on the road ahead
    q = s.scratch(64)
    look = (u + max(12.0, speed * 0.7) / s._f(s._u(0x8F9E30) + 0x48)) % 1.0
    node = s.call(0x5284D0, stack=[f(look), 0])[0]
    s.call(0x529440, stack=[f(look), node, f(goal), q])
    x, z = s._f(q) - s._f(d + 0x44), s._f(q + 8) - s._f(d + 0x4C)
    right = x * s._f(d + 0x14) + z * s._f(d + 0x1C)
    ahead = x * s._f(d + 0x34) + z * s._f(d + 0x3C)
    steer = max(-1.0, min(1.0, 2.5 * right / max(1.0, abs(ahead))))
    c = s.cars()[i]
    s.controls(c, 1.0 if speed < top else 0.0, 0.6 if speed > top + 4 else 0.0, 0, steer)


def drawings(s, places, seed):
    """What the original draws of the ribbon from some places."""
    e = s.e
    n = s._u(0x58FD58)
    buffer = e.alloc(48 * n + 4096)
    quads = []
    e.hook(0x41E260, lambda e: buffer)
    for a, pop in ((0x41E310, 0), (0x4165F0, 0), (0x416650, 0), (0x416C00, 0), (0x416620, 0), (0x4281B0, 0), (0x41DD80, 0), (0x416840, 0), (0x4168D0, 0), (0x416A10, 0)):
        e.hook(a, lambda e: None, pop=pop)
    e.hook(0x41DED0, lambda e: quads.append(e.reg("edx")))
    place = e.alloc(16)
    colours = [0xFF9B1734, 0xFF06AE06, 0xFF6B4725, 0xFFFFFFFF]
    rng = random.Random(seed)
    out = []
    for k in range(places):
        u = [0.0, 0.0005, 0.9999, 0.02, 0.98][k] if k < 5 else rng.random()
        node = s.call(0x5284D0, stack=[f(u), 0])[0]
        s.call(0x529440, stack=[f(u), node, f(rng.uniform(-4, 4)), place])
        e.wu32(0x897188, colours[k % 4])
        s.call(0x468B20, eax=place)
        count = quads.pop()
        words = e.ru32(buffer, 6 * count)
        out.append(dict(place=list(e.ru32(place, 3)), colour=colours[k % 4], count=count, digest=str(digest(words)), first=list(words[:24])))
    return out


def digest(words):
    d = 0
    for w in words:
        d = (d * 0x100000001B3 + w) & 0xFFFFFFFFFFFFFFFF
    return d


def segments(s):
    nodes = s._u(0x58FD54)
    out = []
    for i in range(s._u(0x58FD58)):
        count, first = s.e.ru32(nodes + 20 * i, 2)
        words = s.e.ru32(first, 7 * count)
        out.append([list(words[7 * j : 7 * j + 7]) for j in range(count)])
    return out


def ribbon():
    """The ribbon of the racing line as the original built it when it loaded the track, and what it draws from some places."""
    s = Rig(SNAPS + "raceline")
    out = dict(segments=segments(s), drawn=drawings(s, 12, 3))
    with open(DATA + "ribbon.json", "w") as o:
        json.dump(out, o, separators=(",", ":"))
    print("ribbon", len(out["segments"]), "segments", sum(len(x) for x in out["segments"]), "edges")


def ribbons(*snapshots):
    """Digests of the ribbons of the tracks in any snapshots of races: ribbons DIR..."""
    out = {}
    for d in snapshots:
        s = Sim(d)
        track = s.rd(s._u(V.FLOW), 16).split(b"\0")[0].decode()
        if track in out:
            continue
        parts = segments(s)
        words = [w for x in parts for edge in x for w in [len(x), *edge]]
        out[track] = dict(track=track, segments=len(parts), edges=sum(map(len, parts)), digest=str(digest(words)), drawn=drawings(s, 8, 5))
        print(track, len(parts), out[track]["edges"], flush=True)
    with open(DATA + "ribbons.json", "w") as o:
        o.write("[\n" + ",\n".join(json.dumps(x) for x in out.values()) + "\n]\n")


if __name__ == "__main__":
    if sys.argv[1:2] == ["ribbons"]:
        ribbons(*sys.argv[2:])
        sys.exit()
    for name in sys.argv[1:] or ["overtake", "drafting", "raceline", "relay", "skills", "seconds", "races", "ribbon"]:
        globals()[name]()
