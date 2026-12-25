#!/usr/bin/env python3
"""Test vectors for the progression part of fr3-career from the original's code on snap_race0 (control word 0x1e7f): random careers played through the
gameflow's own functions (0x49b790 closes a module, 0x49a8e0 runs a stage, 0x4d05f0 opens DRIVER_RATING), with the shipped REWARD.DAT and with random
goal lists; rating of every number of points; cheat keys; orders, texts and samples.
  ~/.local/share/fr3-tools/venv/bin/python career-progression_vectors.py [RUNS [SEED [SLOT [TRIALS]]]]
Third file: random states of all three profiles (results, unlock bits, done bits, cups in progress), made by the same generator here and in the test;
then a few calls of the original on each, with profiles switched and reset in between.
Output: rust/crates/fr3-career/tests/data/career-progression_{runs,tables,states}.txt"""

import os
import random
import re
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
OUT = R + "/rust/crates/fr3-career/tests/data/career-progression_"
RUNS, SEED, SLOT, TRIALS = [int(a) for a in sys.argv[1:]] + [42, 11, 1, 400][
    len(sys.argv) - 1 :
]
e = Emu(R + "/artifacts/reference/snap_race0", fpcw=0x1E7F)
u = e.ru32
rnd = random.Random(SEED)
GF = u(0x5917B4)
PROFILE, CUP = 0x8D9960 + SLOT * 0x1DC, 0x8F9C20 + SLOT * 0xAC
CHAIN = 0x8D979C


def i32(a, n=1):
    v = struct.unpack(f"<{n}i", e.r(a, 4 * n))
    return v[0] if n == 1 else v


def signed(v):
    return (v ^ 1 << 31) - (1 << 31)


def nodes(head):
    n = u(u(head) + 0x10)
    while n:
        yield n
        n = u(n + 0x10)


def text(a, n=64):
    return e.r(a, n).split(b"\0")[0].decode("latin1")


def wide(a):
    b = b""
    while (c := e.r(a, 2)) != b"\0\0":
        b, a = b + c, a + 2
    return b.decode("utf-16le")


CARS, CUPS, TRACKS = (list(nodes(h)) for h in (0x594C90, 0x594CB4, 0x59522C))
CAR = {n + 0x20: i for i, n in enumerate(CARS)}
TRACK = {text(n + 0x21): i for i, n in enumerate(TRACKS)}
LETTERS = [[u(n + 0x80 + 20 * i) for i in range(e.r(n + 0x22, 1)[0])] for n in CARS]
CHALLENGES = [i for i, n in enumerate(CARS) if u(n + 0x17C)]

# ---------------------------------------------------------------- hooks
for a in (0x401B80, 0x40B7A0, 0x40A580, 0x40A4E0, 0x49FC70, 0x49FC80, 0x49A7F0, 0x4722C0, 0x4722E0, 0x499F60, 0x4A5FF0, 0x49CBB0, 0x51CE00, 0x477A90,
          0x477B80, 0x479B60, 0x479F30, 0x4A5C10, 0x4A61C0, 0x4A3670, 0x4B8680, 0x4D0810, 0x4F97F0,
          0x4A6060):  # fmt: skip
    e.hook(a, lambda e: 0)
for a in (0x49CA60, 0x49A450):
    e.hook(a, lambda e: 0)
e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx") + 32))
bad = []
e.hook(0x40A640, lambda e: bad.append(hex(u(e.reg("esp")))))
closing = [2]
e.hook(0x4A6050, lambda e: closing[0])
route = []


def set_stage(e):
    stage, module = e.reg("eax"), e.reg("edx")
    e.wu32(GF + 0xBA0, stage)
    if stage == 0x18:
        e.wu32(GF + 0xBA8, module)
    route.append(f"{stage:x}" + (f":{module:x}" if stage == 0x18 else ""))


e.hook(0x49C190, set_stage)
e.hook(0x49C360, lambda e: route.append("unload"))
e.hook(0x49C3F0, lambda e: route.append("save"))
samples = []
for a in (0x51D5D0, 0x51D600):
    e.hook(a, lambda e: samples.append(e.reg("eax")))
has_table = [1]  # TRACK RECORDS comes for some modes only
e.hook(0x49C4C0, lambda e: has_table[0])
value = [0]
e.hook(0x4A6210, lambda e: value[0])
boxes = []
e.hook(0x4B8020, lambda e: boxes.append(1))


def sprintf(e):  # (buffer, size, format, one %s)
    b, n, f, s = u(e.reg("esp") + 4, 4)
    t = e.r(f, 32).split(b"\0")[0]
    if b"%" in t:
        t = e.r(s, 64).split(b"\0")[0]
    e.w(b, t[: n - 1] + b"\0")
    return len(t)


e.hook(0x401AE0, sprintf)


def swprintf(e):  # %s and %d
    b, n, f = u(e.reg("esp") + 4, 3)
    at = [e.reg("esp") + 16]

    def one(m):
        v = u(at[0])
        at[0] += 4
        return wide(v) if m[0] == "%s" else str(v)

    t = re.sub("%[sd]", one, wide(f))[: n - 1]
    e.w(b, t.encode("utf-16le") + b"\0\0")
    return len(t)


e.hook(0x401B80, swprintf)
# one object for all of the screens' objects, with own methods in the tables of type 0
fake = e.alloc(0x40)
e.wu32(fake, 0)
stubs = e.alloc(256)
shown = []
table = [0]


def method(slot, at, fn):
    e.wu32(at, stubs + slot * 16)
    e.w(stubs + slot * 16, b"\xc3")
    e.hook(stubs + slot * 16, fn)


method(0, 0x8CAC30, lambda e: shown.append(wide(e.reg("edx"))))
method(1, 0x8CAA90, lambda e: 0)
method(2, 0x8C9B10, lambda e: CUPS[u(0x591BE0)] + 0x20)
method(3, 0x8C9B70, lambda e: e_unlocked(3, u(0x591BE0) + 1))
for k in range(14):
    e.wu32(0x8DA2F0 + 4 * k, fake)
e.wu32(0x8DA2E4, fake, fake)
e.hook(0x47D790, lambda e: fake)
e.hook(0x47D780, lambda e: fake)
lit = []
BARS = {0x8DB690: 0, 0x8DB6C0: 1, 0x8DB6B0: 2}
for a, k in BARS.items():
    e.wu32(a, 0x100 + k)
e.hook(0x4D0F10, lambda e: lit.append((e.reg("eax") - 0x100, e.reg("edx"))))
e.wu32(0x8D9830, SLOT)
e.wu32(GF + 0xB90, 2)
e.wu32(0x5917D8, 0)

bits = {t: u(e.call(0x42F0E0, eax=u(0x59170C), edx=t).eax + 0x48) for t in range(1, 13)}
sizes = {t: e.call(0x4989C0, eax=t).eax for t in range(1, 13)}


def e_unlocked(t, i):  # a hook cannot call: read the byte
    return e.r(bits[t] + i, 1)[0] >> SLOT & 1


# the cars of the snapshot's race with their drivers
SESSION = u(0x592278)
OBJ = []
o = e.call(u(u(SESSION) * 0x68 + 0x8DCA2C), eax=SESSION, edx=0x13).eax
while o:
    d = e.call(u(u(o) * 0x68 + 0x8DE8D0), eax=o, edx=4).eax
    OBJ.append((u(o + 4), u(d + 4)))
    o = e.call(u(u(o) * 0x68 + 0x8DD99C), eax=o, edx=0x13).eax
assert len(OBJ) == 6, OBJ
assert not bad, bad

# ---------------------------------------------------------------- state


def goals():
    """Goal nodes in the order of the file."""
    for o in reversed(list(nodes(0x59176C))):
        yield from reversed(list(goal_nodes(o)))


def goal_nodes(o, at=0x40):
    n = u(u(o + at) + 0x10)
    while n:
        yield n
        n = u(n + 0x10)


GOALS = [list(goals())]
last = {}


def packed(values):
    v = list(values)
    return f"{sum(b << i for i, b in enumerate(v)):x}"


def state():
    if len(logged) == 1:
        s = state_of(SLOT)
    else:
        s = {f"{k}.{name}": v for k in logged for name, v in state_of(k).items()}
    diff = " ".join(
        f"{k}={v.replace(' ', ',')}" for k, v in s.items() if last.get(k) != v
    )
    last.update(s)
    return diff


logged = [SLOT]  # profiles whose state goes into the file


def state_of(SLOT):
    PROFILE, CUP = 0x8D9960 + SLOT * 0x1DC, 0x8F9C20 + SLOT * 0xAC
    c = i32(CUP, 0xAC // 4)
    ch = i32(u(PROFILE + 0xB0), 148)
    s = {
        "cup": " ".join(map(str, c[:5] + c[7:])) if c[0] else "-",
        "challenges": " ".join(f"{i}:{v}" for i, v in enumerate(ch) if v)
        if len(set(ch)) > 1
        else f"all {ch[0]}",
        "cups": " ".join(map(str, i32(u(PROFILE + 0xAC) + 4, 14))),
        "rating": f"{i32(PROFILE + 0xBC)} {i32(PROFILE + 0xC0)}",
        "level": str(i32(PROFILE + 0x88)),
        "help": " ".join(map(str, i32(PROFILE + 0x90, 4))),
        "done": packed(e.r(g + 0x9C, 1)[0] >> SLOT & 1 for g in GOALS[0]),
        "changed": str(u(GF + 0xC98) >> 1 & 1),
    }
    for t in range(1, 13):
        s[f"open{t}"] = packed(b >> SLOT & 1 for b in e.r(bits[t], sizes[t]))
    return s


out = []


def log(op, result=""):
    assert not bad, (op, bad, out[-6:])
    out.append(f"{op}|{result}|{state()}")


def race():
    r = GF + 0x48
    a, p = u(r + 0x44), []
    while a:
        p.append(f"{CAR[u(a + 0x64)]}:{u(a + 0x4C)}:{i32(a + 0x44)}")
        a = u(a + 0x68)
    return f"{TRACK[text(r)]} {u(r + 0x30)} {u(r + 0x10)} {u(r + 0x34)} " + " ".join(p)


def take():
    r = " ".join(route)
    route.clear()
    return r


# ---------------------------------------------------------------- the gameflow


def item(p):
    if not p:
        return "-"
    a = e.alloc(8)
    e.call(0x499A20, eax=p, edx=a, ebx=a + 4)
    return f"{i32(a + 4)}:{i32(a)}"


def stages():
    """Runs 0x49a8e0 until the reward chain is over; gives each pass: '.' or what REWARDS shows."""
    o = []
    while True:
        s = u(GF + 0xBA0)
        if s == 0x18 and u(GF + 0xBA8) == 0x3B:
            o[-1] = "+".join(item(e.call(f).eax) for f in (0x49C6E0, 0x49C700))
            k = rnd.randrange(2)
            if "-" not in o[-1]:
                e.call(0x49C2A0, eax=k)
                o[-1] += f"/{k}"
            e.call(0x49B790, eax=0x3B)
            continue
        if s not in (2, 3, 4, 0x15, 0x17):
            take()
            return " ".join(o) + f" >{s:x}"
        e.call(0x49A8E0)
        o.append(".")


def close(module):
    route.clear()
    e.wu32(GF + 0xBA0, 0x18)
    e.wu32(GF + 0xBA8, module)
    e.call(0x49B790, eax=module)
    r = take()
    log(f"close {module:x}", r)
    return r.split()[0]


def rating_screen():
    lit.clear()
    e.call(0x4D05F0)
    on = [k for k, v in lit if v]
    log(
        "rating",
        f"{u(0x8DB6A4) + 1} {i32(0x8DB684)} "
        + "".join(str(int(k in on)) for k in range(3)),
    )
    if close(0xA) not in "23":
        raise SystemExit("route")


def chain():
    log("chain", stages())


def choose(k):
    value[0] = k
    p = e.alloc(0x60)
    e.wu32(p, 7, 1, 7)
    e.call(0x49D0B0, eax=p)
    log(f"choose {k}", race())


def retire():
    p = e.alloc(0x60)
    e.wu32(p, 0x47, 1, 0x37)
    e.call(0x49D160, eax=p)
    assert take() == "unload 18:7"
    log("retire", race())


def cup_round(places, finished):
    e.wu32(GF + 0xB98, 1)
    e.wu32(GF + 0xC48, finished)
    order = list(range(6))
    rnd.shuffle(order)
    for (car, driver), k in zip(OBJ, order, strict=True):
        e.wu32(driver + 0x2C, k, k)  # grid index and entrant; the player is 0 in both
        e.wu32(driver + 0x28, 0 if k == 0 else 0xFFFFFFFF)
        e.w(car + 0x1D8, bytes([places[k]]))
    if close(0x3A) != "18:44":
        raise SystemExit("route")
    now = {u(d + 0x30): e.r(c + 0x1D8, 1)[0] for c, d in OBJ}
    log(
        "places " + " ".join(f"{k}:{places[k]}" for k in order) + f" {finished}",
        " ".join(str(now[k]) for k in range(6)),
    )
    close(0x44)
    chain()
    t = i32(0x8F9BF0, 12)
    log("standings", " ".join(f"{t[2 * i]}:{t[2 * i + 1]}" for i in range(6)))
    if not e.call(0x527310).eax:
        if close(0x48) == "18:a":
            rating_screen()
        chain()


def challenge(car, level, won):
    e.wu32(GF + 0xB98, 2)
    e.wu32(GF + 0xC24, CARS[car])
    e.wu32(GF + 0xC44, won)
    e.call(0x4A14D0, eax=level)
    has_table[0] = rnd.randrange(2)
    log(f"challenge {car} {level} {won} {has_table[0]}")
    r = close(0x3A)
    if r == "18:16":
        r = close(0x16)
    if r == "18:a":
        rating_screen()
    chain()


def pages(k):
    e.wu32(0x591BE0, k - 1)
    e.wu32(GF + 0xC34, k)
    boxes.clear()
    e.call(0x4AF3A0, eax=0)
    shown.clear()
    e.call(0x4AF860)
    status = shown[-1].split("\n")[0]
    shown.clear()
    e.call(0x4AEA10, eax=0)
    log(f"page {k}", f"{len(boxes)} {status} # " + shown[-1].replace("\n", "\\"))


def cheat():
    e.call(0x4A0250)
    log("cheat")


def own_goals():
    """Random goal lists with every type of goal and reward, alternatives and goals without rewards."""
    ol = e.alloc(0x20)
    e.wu32(0x59176C, ol)
    words, prev = [], 0
    for _ in range(rnd.randrange(3, 9)):
        o, gl, rl = (e.alloc(0x60) for _ in range(3))
        e.wu32(o + 0x40, gl, rl)
        n = rnd.randrange(1, 40)
        rewards = []
        for _ in range(n):
            t = rnd.choice([1, 2, 2, 3, 4, 5, 6, 6, 9, 10, 11, 12])
            low = 1 if t in (3, 4, 5, 9, 12) else 0
            v = rnd.randrange(low, sizes[t])
            if t in (1, 2, 6, 10) and rnd.random() < 0.6:
                v = rnd.choice([62, *CHALLENGES[:4]])
            rewards.append((t, rnd.choice([-1, v, v])))
        r = 0
        for i, (t, v) in reversed(list(enumerate(rewards))):
            node = e.alloc(0x40)
            e.wu32(node + 4, i)
            e.wu32(node + 0x10, r)
            e.wu32(node + 0x20, t, v)
            r = node
        e.wu32(rl + 0x10, r)
        g, gw = 0, []
        for _ in range(rnd.randrange(1, 6)):
            t = rnd.choice([1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5, 6, 8, 9])
            v = {
                1: lambda: [rnd.randrange(4), 0, 0],
                2: lambda: [
                    rnd.choice([1, 1, 6]),
                    rnd.choice([-1, 1, 2, 3]),
                    rnd.choice([-1, -1, 5]),
                ],
                3: lambda: [rnd.choice([-1, 6, 4]), 0, 0],
                4: lambda: [
                    rnd.choice([1, 1, 2, 3, 4]),
                    rnd.choice([-1, -1, 1, 2]),
                    0,
                ],
                5: lambda: [
                    rnd.choice([1, 1, 2, 3, 4]),
                    rnd.choice([-1, -1, 1, 2]),
                    0,
                ],
                6: lambda: [rnd.randrange(3), rnd.randrange(3), 0],
                8: lambda: [rnd.randrange(3), 0, 0],
                9: lambda: [rnd.randrange(4), 0, 0],
            }[t]()
            w = rnd.random()
            if w < 0.12:
                blocks = [[]]
            elif w < 0.6 and n > 4:
                # the second reward is looked for behind the first in the list
                k = rnd.randrange(1, min(4, n - 1))
                m = rnd.randrange(k, n - 1)
                blocks = [
                    sorted(rnd.sample(range(m), k)),
                    sorted(rnd.sample(range(m, n), rnd.randrange(1, n - m + 1))),
                ]
            else:
                blocks = [sorted(rnd.sample(range(n), rnd.randrange(1, min(n, 6) + 1)))]
            node = e.alloc(0xC0)
            e.wu32(node + 0x10, g)
            e.wu32(node + 0x20, t)
            for b, rows in enumerate(blocks):
                for i in rows:
                    a = node + 0x24 + b * 4 + (i >> 5) * 0x14
                    e.wu32(a, u(a) | 1 << (i & 31))
            e.w(node + 0x9C, bytes([0, len(blocks)]))
            e.wu32(node + 0xA0, *v)
            g = node
            gw.append(
                f"{t},{v[0]},{v[1]},{v[2]}," + "/".join(".".join(map(str, b)) for b in blocks)
            )  # fmt: skip
        e.wu32(gl + 0x10, g)
        e.wu32(o + 0x10, prev)
        prev = o
        words.append(" ".join(gw) + ";" + " ".join(f"{t}:{v}" for t, v in rewards))
    e.wu32(ol + 0x10, prev)
    GOALS[0] = list(goals())
    return "&".join(words)


GOALS_SHIPPED = GOALS[0]
out.append(f"slot {SLOT}||")
out.append(f"current {u(u(GF + 0xC2C) + 4)} {TRACKS.index(u(GF + 0xC30))}||")
e.save()
for run in range(RUNS):
    e.restore()
    e.heap = e.base + 0x100000
    GOALS[0] = GOALS_SHIPPED
    last.clear()
    e.wu32(GF + 0xC98, 0)
    e.call(0x4A0A70, eax=SLOT)
    log("new")
    e.wu32(GF + 0xC24, CARS[CHALLENGES[0]])
    own = run % 3 == 2
    if own:
        log("goals " + own_goals())
    few = [0, 0.5, 0.95][run % 5 % 3]
    given = [
        (t, i, 1)
        for t in (4, 9, 10, 12)
        for i in (CHALLENGES if t == 10 else range(1, sizes[t]))
        if rnd.random() < few
    ]
    lock = 0.5 if own else 0.3 * (run % 4 == 3)
    given += [
        (t, i, 0) for t in (1, 2, 3, 6) for i in range(sizes[t]) if rnd.random() < lock
    ]
    for t, i, on in given:
        e.call(0x498870, eax=t, edx=SLOT, ebx=i, ecx=on)
        out.append(f"set {t} {i} {on}||")
    log("start")
    if own:
        e.call(0x499B00, eax=SLOT)
        log("choices")
    if run % 7 == 5:
        cheat()
    # few cups and cars, so that things repeat
    cups = rnd.sample(range(1, 15), 3) + [14]
    cars = rnd.sample(CHALLENGES, 3) + CHALLENGES[:1]
    if run % 2:
        theme = rnd.randrange(1, 8)
        cars = [c for c in CHALLENGES if u(CARS[c] + 0x17C) == theme]
    for _ in range(14):
        w = rnd.random()
        if w < 0.45:
            for c in cars if rnd.random() < 0.3 else [rnd.choice(cars)]:
                challenge(c, rnd.randrange(1, 4), int(rnd.random() < 0.8))
        elif w < 0.93:
            k = rnd.choice(cups)
            pages(k)
            choose(k)
            if rnd.random() < 0.5:
                c = rnd.randrange(148)
                x = rnd.choice(LETTERS[c])
                e.call(0x527240, eax=CARS[c] + 0x20)
                e.call(0x527290, eax=x)
                log(f"car {c} {x}")
            good = rnd.random() < 0.6
            for _ in range(rnd.choice([1, 6, 6])):
                if not e.call(0x527310).eax:
                    break
                e.call(0x49C550)
                e.call(0x527770)
                log("round", race())
                places = rnd.sample(range(1, 7), 6)
                if good:
                    j = places.index(1)
                    places[0], places[j] = places[j], places[0]
                cup_round(places, int(rnd.random() < 0.9))
            if rnd.random() < 0.1:
                retire()
        elif w < 0.96:
            e.call(0x499B00, eax=SLOT)
            log("choices")
        else:
            for k in range(1, 15):
                pages(k)
if RUNS:  # 0 leaves the file as it is
    open(OUT + "runs.txt", "w").write("\n".join(out) + "\n")

# ---------------------------------------------------------------- random states


class Gen:
    """The generator that the test has too."""

    def __init__(self, seed):
        self.x = seed

    def __call__(self, n):
        self.x = (self.x * 6364136223846793005 + 1442695040888963407) & (1 << 64) - 1
        return (self.x >> 33) % n


def use_slot(slot):
    global SLOT, PROFILE, CUP
    SLOT, PROFILE, CUP = slot, 0x8D9960 + slot * 0x1DC, 0x8F9C20 + slot * 0xAC
    e.wu32(0x8D9830, slot)


def random_state(seed):
    g = Gen(seed)
    lists = {t: bytearray(sizes[t]) for t in sizes}
    done = [0] * len(GOALS[0])
    for slot in range(3):
        use_slot(slot)
        for t in range(1, 13):
            density = [0, 1, 5, 9, 10][g(5)]
            for i in range(sizes[t]):
                lists[t][i] |= int(g(10) < density) << slot
        density = [0, 0, 3][g(3)]
        for i in range(len(done)):
            done[i] |= int(g(10) < density) << slot
        kind = g(4)
        r = [
            0
            if kind == 0 or kind != 2 and i not in CHALLENGES
            else 3
            if kind == 3
            else g(4)
            for i in range(148)
        ]
        e.wu32(u(PROFILE + 0xB0), *r)
        kind = g(3)
        r = [kind if kind < 2 else g(7) for _ in range(14)]
        e.wu32(u(PROFILE + 0xAC) + 4, *r)
        if g(3):
            e.call(0x4A22A0)
        else:  # points and rating that do not belong together
            e.wu32(PROFILE + 0xBC, g(900), 1 + g(6))
        e.wu32(PROFILE + 0x88, 1 + g(3))
        e.wu32(PROFILE + 0x90, *(g(2) for _ in range(4)))
        e.call(0x5271C0, eax=slot)
        if g(4):
            cup = g(14)
            car, record = g(148), CUPS[cup] + 0x20
            letter = LETTERS[car][g(len(LETTERS[car]))]
            raced = g(i32(record + 0x7C) + 1)
            e.wu32(CUP, 1, car, cup + 1, raced, letter, CARS[car] + 0x20, record)
            for n in range(raced):
                p = list(range(1, 7))
                for i in range(5, 0, -1):
                    j = g(i + 1)
                    p[i], p[j] = p[j], p[i]
                for k in range(6):
                    e.wu32(CUP + 0x1C + k * 0x18 + n * 4, p[k])
    for t, b in lists.items():
        e.w(bits[t], bytes(b))
    for n, d in zip(GOALS[0], done, strict=True):
        # rewards 192..199 of an objective share this byte with the done bits (INITIALISATION, always done)
        if u(n + 0x20) != 7:
            e.w(n + 0x9C, bytes([d]))
    e.wu32(GF + 0xC98, g(2) << 1)
    use_slot(g(3))


def select(k):
    e.wu32(GF + 0xC34, k)
    out.append(f"select {k}||")


def grant():
    c = rnd.choice(CHALLENGES + [0, 62, 147])
    e.wu32(GF + 0xC24, CARS[c])
    select(rnd.randrange(1, 15))
    t = rnd.choice([1, 2, 2, 3, 3, 4, 4, 4, 5, 5, 6, 7, 8, 9])
    a = {2: rnd.choice([-1, c]), 3: rnd.randrange(1, 8), 4: rnd.randrange(1, 15),
         5: rnd.randrange(1, 15), 6: 14, 8: 7}.get(t, rnd.randrange(30))  # fmt: skip
    b = {2: rnd.choice([1, 1, 6]), 3: 4, 6: rnd.choice([27, 28])}.get(
        t, rnd.randrange(1, 7)
    )
    v = {2: rnd.randrange(1, 4), 3: rnd.choice([3, 4])}.get(t, 0)
    block = rnd.choice([0, 0, 0, 1])
    e.call(0x499670, eax=t, edx=a & 0xFFFFFFFF, ebx=b, ecx=v, stack=[block])
    log(f"grant {c} {t} {a} {b} {v} {block}")


def results(flow, kind):
    """RACE_RESULTS of another kind of game closes."""
    e.wu32(GF + 0xB90, flow)
    e.wu32(GF + 0xB98, kind)
    has_table[0] = rnd.randrange(2)
    route.clear()
    e.wu32(GF + 0xBA0, 0x18)
    e.wu32(GF + 0xBA8, 0x3A)
    e.call(0x49B790, eax=0x3A)
    e.wu32(GF + 0xB90, 2)
    route.clear()


def network():
    n = rnd.randrange(1, 7)
    me, place = rnd.randrange(n), rnd.choice([-1, 1, 1, 2, 3, 4, 5, 6])
    e.wu32(0x5924E8, n)
    for i in range(n):
        p = place if i == me else rnd.choice([-1, 1, 2, 3, 4, 5, 6])
        e.wu32(0x8E1660 + i * 0x30, 100 + i, rnd.randrange(400), p & 0xFFFFFFFF)
    member, inner = e.alloc(0x20), e.alloc(0x200)
    e.wu32(0x591364, member)
    e.wu32(member + 0xC, inner)
    e.wu32(inner + 0x104, 100 + me)
    results(6, 0)
    log(
        f"network {place}",
        f"{' '.join(map(str, i32(PROFILE + 0xC8, 3)))} {i32(PROFILE + 0xC4)}",
    )


def step():
    w = rnd.random()
    if w < 0.12:
        grant()
    elif w < 0.17:
        network()
    elif w < 0.2:
        flow, kind = rnd.choice([(1, 0), (3, 0), (2, 3)])
        results(flow, kind)
        log(f"results {flow} {kind}")
    elif w < 0.29:
        use_slot(rnd.randrange(3))
        e.call(0x499B00, eax=SLOT)
        log(f"use {SLOT}")
    elif w < 0.31:
        k = rnd.randrange(3)
        e.call(0x4A0A70, eax=k)
        log(f"reset {k}")
    elif w < 0.33:
        cheat()
    elif w < 0.4:
        for k in rnd.sample(range(1, 15), 5):
            pages(k)
    elif w < 0.45:
        v = [e.call(f).eax for f in (0x4A10C0, 0x4A1140)]
        log("numbers", " ".join(str(signed(x)) for x in v))
    elif w < 0.5:
        # which challenges are won in the theme of a car
        c = rnd.choice(CHALLENGES)
        p = e.alloc(8)
        e.call(0x49C460, eax=u(CARS[c] + 0x17C), edx=p, ebx=p + 4)
        log(
            f"theme {u(CARS[c] + 0x17C)}",
            f"{i32(p)} {i32(p + 4)} "
            + " ".join(str(e.call(0x4A2760, eax=r).eax) for r in range(1, 4)),
        )
    elif w < 0.7:
        challenge(rnd.choice(CHALLENGES), rnd.randrange(1, 4), int(rnd.random() < 0.85))
    elif not i32(CUP) or w < 0.75:
        choose(rnd.randrange(1, 15))
    elif w < 0.8:
        select(i32(CUP + 8))
        retire()
    elif e.call(0x527310).eax:
        select(i32(CUP + 8))
        for _ in range(rnd.choice([1, 6])):
            if not e.call(0x527310).eax:
                break
            e.call(0x527770)
            log("round", race())
            cup_round(rnd.sample(range(1, 7), 6), int(rnd.random() < 0.8))
    else:  # loaded with all of its rounds raced
        select(i32(CUP + 8))
        e.call(0x527630)
        e.wu32(GF + 0xB98, 1)
        e.wu32(GF + 0xC24, u(CUP + 0x14) - 0x20)
        log("last")
        if close(0x48) == "18:a":
            rating_screen()
        chain()


e.hook(0x5324E0, lambda e: 0)  # default records: slow, compared by tests/save.rs
out = [out[1]]
logged[:] = [0, 1, 2]
for trial in range(TRIALS):
    e.restore()
    e.heap = e.base + 0x100000
    GOALS[0] = GOALS_SHIPPED
    last.clear()
    seed = SEED * 100000 + trial
    random_state(seed)
    log(f"random {seed}")
    for _ in range(6):
        step()
open(OUT + "states.txt", "w").write("\n".join(out) + "\n")

# ---------------------------------------------------------------- tables
e.restore()
use_slot(1)
GOALS[0] = GOALS_SHIPPED
out = []
for p in range(0, 1000):
    e.call(0x4A1020, eax=p)
    r = e.call(0x4A2670).eax
    e.call(0x4A1070, eax=r)
    out.append(f"points {p} {r} {signed(e.call(0x4A10C0).eax)} {e.call(0x4A1140).eax}")
e.call(0x4A1020, eax=0)
e.call(0x4A1070, eax=0)
out.append(f"points0 {e.call(0x4A10C0).eax} {e.call(0x4A1140).eax}")
for kind, name in ((2, "challenge"), (1, "cup")):
    e.wu32(GF + 0xB98, kind)
    for r in range(1, 6):
        e.wu32(0x8DB6A4, r - 1)
        e.call(0x4D1090)
        out.append(f"shares {name} {r} " + " ".join(f"{x:x}" for x in u(0x8DB6C4, 3)))
for r in range(1, 7):
    e.call(0x4A1070, eax=r)
    samples.clear()
    if r > 1:
        e.call(0x51DB30)
    out.append(f"rating {r} {u(r * 0x18 + 0x590D34)} {samples[0] if samples else '-'}")
for i in range(1, 8):
    e.wu32(0x591B88, i)
    out.append(f"theme_order {i} {e.call(0x4ACE70).eax}")
    samples.clear()
    e.call(0x51D7E0, eax=i)
    cars = [str(k) for k, n in enumerate(CARS) if u(n + 0x17C) == i]
    out.append(
        f"theme {i} {u(0x590BBC + i * 0x2C)} {samples[0]} {text(e.call(0x4A27F0, eax=9, edx=i).eax)} {' '.join(cars)}"
    )
e.call(0x4C7B40)
out.append("tokens " + " ".join(str(u(0x8DA98C + 12 * k)) for k in range(28)))
out.append("shields " + " ".join(map(str, u(0x4C5B28, 7))))
out.append("trophies " + " ".join(map(str, u(0x4C5B44, 3))))
for t in (1, 3, 4):
    out.append(f"trophy {t} {text(e.call(0x4A27F0, eax=12, edx=t).eax)}")
    text_id = {1: 0x4C19E0, 3: 0x4C1A77, 4: 0x4C1A6D}[t]
    out.append(f"trophy_text {t} {u(text_id)}")
for page, a in ((1, 0x4AC01B), (2, 0x4ADBF5), (3, 0x4AF16C), (4, 0x4ADB6A)):
    # mov eax, page; call 0x4a0db0; ..; mov eax, text; ..; mov eax, sample; call 0x51d5d0
    code = e.r(a, 64)
    values = [
        struct.unpack_from("<I", code, i + 1)[0] for i in range(48) if code[i] == 0xB8
    ]
    assert values[0] == page
    out.append("help " + " ".join(map(str, values)))
out.append("cup_points " + " ".join(str(e.call(0x527440, eax=p).eax) for p in range(1, 7)))  # fmt: skip
e.call(0x4A0A70, eax=SLOT)
for t in (5, 11, 12, 1):
    out.append(f"count {t} {e.call(0x498940, eax=t).eax} {sizes[t]}")
# cheat: C down (module), arrows, C up
CODES = {"U": 200, "D": 208, "L": 203, "R": 205}
GOOD = "UDLRLDURDU"
event = e.alloc(0x20)
hits = []
e.hook(0x4A0250, lambda e: hits.append(1))
for _ in range(300):
    keys = ""
    closing[0] = 4
    for _ in range(rnd.randrange(1, 5)):
        w = rnd.random()
        s = list(GOOD)
        if w < 0.5:
            i = rnd.randrange(10)
            s[i] = rnd.choice("UDLR")
        if w < 0.2:
            s = s[: rnd.randrange(10)]
        if rnd.random() < 0.8:
            s = [rnd.choice("CCCCXY")] + s
        if rnd.random() < 0.3:
            s.insert(rnd.randrange(len(s) + 1), "c")
        keys += "".join(s)
    result = ""
    e.wu32(0x591834, 0, 0, 0)
    for c in keys:
        hits.clear()
        if c in "CXY":  # C on the main menu, on another page, while the menu closes
            e.wu32(GF + 0xBA8, 0x2A if c == "X" else 0x13)
            closing[0] = 2 if c == "Y" else 4
            e.call(0x49FF10)
        elif c == "c":
            e.call(0x49FF80)
        elif u(0x591834):  # else the arrows are not bound to it
            e.wu32(event + 0x10, CODES[c])
            e.call(0x4A0100, eax=event)
        result += "!" if hits else "."
    out.append(f"cheat {keys} {result}")
assert not bad, bad
open(OUT + "tables.txt", "w").write("\n".join(out) + "\n")
print([os.path.getsize(OUT + f) for f in ("runs.txt", "states.txt", "tables.txt")])
