#!/usr/bin/env python3
"""Test vectors for fr3-career from the original's code on snap_race0: opponents, liveries and grid (0x526350, 0x526fa0, 0x5262c0), all race files,
record inserts (0x5327d0), loading of damaged save files (0x4f84a0), time targets and tuning values (0x4d1910, 0x523f80).
Output: rust/crates/fr3-career/tests/data/{setup,records,damaged}.txt.  Run with ~/.local/share/fr3-tools/venv/bin/python"""

import contextlib
import glob
import io
import os
import random
import re
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(H + "/../../..")

OUT = R + "/rust/crates/fr3-career/tests/data/"
e = Emu(R + "/artifacts/reference/snap_race0")
u = e.ru32
rnd = random.Random(7)
e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx")))


def sprintf(e):  # (buffer, size, text)
    b, n, t = e.ru32(e.reg("esp") + 4, 3)
    s = e.r(t, 64).split(b"\0")[0]
    e.w(b, s + b"\0")
    return len(s)


e.hook(0x401AE0, sprintf)
W = e.u.mem_write  # the C library's sort pushes segments, which the emulator cannot
for a, b in (
    (0x53485A, b"\x50"),
    (0x53485B, b"\x50\x90"),
    (0x53485D, b"\x50\x90"),
    (0x534E31, b"\x58\x90"),
    (0x534E33, b"\x58\x90"),
    (0x534E35, b"\x58"),
):
    W(a, b)
cup = e.alloc(0xC0)
e.wu32(cup + 0x78, 5)
e.hook(0x527220, lambda e: cup)
G = u(0x5917B4)


def P(a):  # address in the plugin
    return a - 0x100014D0 + (0x4AB480 + 5 + u(0x4AB481)) % 2**32


e.hook(
    P(0x1000E0E0), lambda e: None
)  # looks for FR2PORT.TXT; the case sets its two numbers itself


def nodes(head):
    n = u(u(head) + 0x10)
    while n:
        yield n + 0x20
        n = u(n + 0x10)


CARS = list(nodes(0x594C90))
IDX = {r: i for i, r in enumerate(CARS)}
NAME = [e.r(r + 3, 32).split(b"\0")[0].decode() for r in CARS]
LIV = [[u(r + 0x60 + 20 * i) for i in range(e.r(r + 2, 1)[0])] for r in CARS]
CLS = [u(r + 0x154) for r in CARS]
e.save()


def truncates():  # DUEL's -20 m on this track; once a whole run of the emulator rounded to nearest in spite of its control word
    p = e.alloc(0x80)
    e.call(0x5267D0, eax=5, edx=p, ebx=1, ecx=6)
    return u(p + 0x5C) == 0xBB94B1FA


assert truncates()


class Race:
    def __init__(s, mode, fr2=False):
        e.wf32(P(0x100C97D4), *((15, 20) if fr2 else (20, 10)))
        s.r = e.alloc(0x48)
        e.w(s.r, b"JAPBF".ljust(0x48, b"\0"))
        e.wu32(s.r + 0x30, mode)

    def add(s, name, control, player, team, livery):
        p = e.alloc(64)
        e.w(p, name.encode() + b"\0")
        a = e.call(0x525CA0, eax=s.r, edx=p, ebx=control, ecx=player, stack=[team]).eax
        e.wu32(a + 0x4C, livery)

    def list(s, *fields):
        a = u(s.r + 0x44)
        o = []
        while a:
            v = [IDX[u(a + 0x64)]] + [
                struct.unpack("<i", e.r(a + f, 4))[0] for f in fields
            ]
            o.append(":".join(map(str, v)))
            a = u(a + 0x68)
        return " ".join(o)

    def finish(s, seed=None):
        if seed is not None:
            e.wu32(0x592620, seed)
        e.call(0x526FA0, eax=s.r)
        e.wu32(G + 0xB90, 2)
        e.wu32(G + 0xB98, 1)
        e.call(0x5262C0, eax=s.r)
        return u(0x592620), s.list(0x4C, 0x58, 0x54, 0x5C, 0x60)


out = [f"length {u(u(0x8F9E30) + 0x48):08x}"]
for _case in range(600):
    e.restore()
    e.heap = e.base + 0x1000
    mode = rnd.choice([1, 1, 2, 3, 4, 5, 6, 7, 8, 8, 9, 11])
    humans = rnd.choice([1, 1, 1, 2]) if mode != 7 else 1
    a = rnd.randrange(148)
    b = rnd.choice(
        [a, rnd.choice([i for i in range(148) if CLS[i] == CLS[a]]), rnd.randrange(148)]
    )
    seed = rnd.randrange(1 << 32)
    field = rnd.choice([1, 1, 2])
    count = (
        0
        if mode in (9, 11)
        else min(6 - humans, rnd.choice([-1, 0, 1, 2, 3, 4, 5]))
        if mode < 3
        else 6 - humans
    )
    fr2 = rnd.random() < 0.3
    r = Race(mode, fr2)
    p = [(c, rnd.choice(LIV[c])) for c in (a, b)[:humans]]
    for i, (c, livery) in enumerate(p):
        r.add(NAME[c], 5, i, i, livery)
    e.wu32(0x592620, seed)
    e.call(0x526350, eax=r.r, edx=count, ebx=field)
    mid = u(0x592620), r.list(0x4C, 0x44, 0x48, 0x50)
    end = r.finish()
    out.append(
        f"fill {mode} {count} {field} {seed} {int(fr2)}|{' '.join(f'{c}:{x}' for c, x in p)}|{mid[0]}|{mid[1]}|{end[0]}|{end[1]}"
    )
for f in sorted(glob.glob(R + "/game/DATA/ASCII/GAMEPLAY/*.DAT")):
    n = os.path.basename(f)[:-4]
    if n in ("RULES", "WORK_4"):  # WORK_4 crashes
        continue
    t = re.sub("//.*", "", open(f, encoding="latin1").read())
    mode = "- RACING RACING_BOOST ELIMINATION OVERTAKE DUEL DRAFTING RACELINE RELAY DRIVING_SKILLS SECONDS_OUT TIMEATTACK".split().index(
        re.search(r":GAMEPLAY\s+(\S+)", t)[1]
    )
    for seed in (1, 12345):
        e.restore()
        e.heap = e.base + 0x1000
        r = Race(mode)
        for q in t.split(":PARTICIPANT")[1:]:
            g = dict(re.findall(r":([A-Z_]+)\s+(\S+)", q))
            c = NAME.index(g["CAR"])
            k = "- AI_ACTIVE AI_INACTIVE NETWORK NONE PLAYER_ACTIVE PLAYER_INACTIVE".split().index(
                g["CONTROL"]
            )
            r.add(
                NAME[c],
                k,
                0 if "PLAYER_INDEX" in g else -1,
                int(g.get("TEAM", "0")),
                LIV[c][0] if k in (5, 6) else 0,
            )
        end = r.finish(seed)
        out.append(f"file {n} {seed}|{end[0]}|{end[1]}")
# tuning values and targets by class 1..7, level 1..3
T = {e.r(t + 1, 20).split(b"\0")[0].decode(): t for t in nodes(0x59522C)}
for n in rnd.sample(sorted(T), 40):
    p = e.alloc(32)
    e.w(p, n.encode() + b"\0")
    v = []
    for a in (
        0x523E20,
        0x523E40,
        0x523E60,
        0x523E80,
        0x523EA0,
        0x523EC0,
        0x523EE0,
        0x523F00,
        0x523F20,
        0x523F40,
        0x523F60,
    ):
        v += [
            e.f(e.call(a, eax=p, edx=c, ebx=k).st0)
            for c in range(1, 8)
            for k in (1, 2, 3)
        ]
    v += [
        e.f(e.call(0x4D1910, eax=T[n], edx=c, ebx=k).st0)
        for c in range(1, 8)
        for k in (1, 2, 3)
    ]
    out.append(f"tables {n}|" + " ".join(f"{x:x}" for x in v))
assert truncates()
open(OUT + "setup.txt", "w").write("\n".join(out) + "\n")

out = []
for _case in range(40):
    e.restore()
    t = e.alloc(800)
    e.w(t, (b"\0\0\0\xdd" + bytes(16)) * 40)
    ops = []
    for k in range(12):
        c, ms, car = (
            rnd.randrange(1, 8) if k % 3 else 2,
            rnd.choice([0, -5, 50000, 60000, rnd.randrange(40000, 90000)]),
            rnd.randrange(3000),
        )
        name = rnd.choice(["Tester", "A", "Al", "bob", "X-9 .", "AAA"])
        p = e.alloc(64)
        e.w(p, name.encode("utf-16le") + b"\0\0")
        ok = e.call(0x5327D0, eax=t, edx=p, ebx=car, ecx=c, stack=[ms]).eax
        ops.append(f"{c},{ms},{car},{name.replace(' ', '_')},{ok}")
    out.append(" ".join(ops) + "|" + e.r(t + 100, 700).hex())
open(OUT + "records.txt", "w").write("\n".join(out) + "\n")

with contextlib.redirect_stdout(
    io.StringIO()
):  # its emulator holds the writer and reader of save files
    import importlib.util

    sp = importlib.util.spec_from_file_location("chk", H + "/save-profile_check.py")
    K = importlib.util.module_from_spec(sp)
    sp.loader.exec_module(K)
out = []
N = len(K.C)
for _case in range(150):
    order = [str(k) for k in range(N)]
    for _ in range(rnd.randrange(1, 5)):
        i = rnd.randrange(len(order))
        w = rnd.randrange(6)
        if w == 0:
            del order[i : i + rnd.choice([1, 1, 2, 30])]
        elif w == 1:
            j = rnd.randrange(len(order))
            order[i], order[j] = order[j], order[i]
        elif w == 2:
            j = min(len(order) - 1, i + 1)
            order[i], order[j] = order[j], order[i]
        elif w == 3:
            order.insert(
                i,
                f"x{rnd.randrange(1, 99999)}:{rnd.choice([0, 4, 8, 16, 1000, 90000])}",
            )
        elif w == 4:
            order.insert(i, order[rnd.randrange(len(order))])
        else:
            order.insert(i, "x0:0")
        if len(order) < 5:
            break
    cut = rnd.choice([0, 0, 0, rnd.randrange(200000)])
    data = b"".join(
        K.C[int(t)]
        if t[0] != "x"
        else struct.pack("<iI", *map(int, t[1:].split(":")))
        + bytes(int(t.split(":")[1]))
        for t in order
    )
    data = K.good[:28] + data
    data = data[: len(data) - cut] if cut < len(data) - 40 else data
    ret, got = K.load(data)
    missing = sorted(set(range(N)) - set(got))
    # runs of consecutive chunks are written a-b
    runs = []
    for t in order:
        if (
            t[0] != "x"
            and runs
            and runs[-1][0] != "x"
            and int(runs[-1][1]) + 1 == int(t)
        ):
            runs[-1][1] = t
        else:
            runs.append([t, t] if t[0] != "x" else ["x", t])
    out.append(
        " ".join(a if a == b else b if a == "x" else f"{a}-{b}" for a, b in runs)
        + f"|{len(data)}|{ret}|"
        + " ".join(map(str, missing))
    )
open(OUT + "damaged.txt", "w").write("\n".join(out) + "\n")
print(
    [(f, os.path.getsize(OUT + f)) for f in ("setup.txt", "records.txt", "damaged.txt")]
)
