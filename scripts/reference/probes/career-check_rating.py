#!/usr/bin/env python3
"""Rating, points and stored results with numbers that no game stores (out of a damaged save file), from the original's code: results below and above their
tables, other numbers of challenges and cups (chunks 16 and 17 of a profile).
  ~/.local/share/fr3-tools/venv/bin/python career-check_rating.py > rust/crates/fr3-career/tests/data/career-check_rating.txt
Each line: counts | results as index:value | cup results | points, rating, bar, percent after 0x4a22a0 | car, level, result kept by 0x4a2710 |
cup, place, result kept by 0x4a26d0 | results left by a reset (0x4a21c0): how many challenges, how many cups are not 0"""

import os
import random
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
e = Emu(R + "/artifacts/reference/snap_race0", fpcw=0x1E7F)
rnd = random.Random(7)
u = e.ru32
SLOT = u(0x8D9830)
DATA = 0x8D9960 + SLOT * 0x1DC + 0xAC


def i32(a, n=1):
    v = struct.unpack(f"<{n}i", e.r(a, 4 * n))
    return v[0] if n == 1 else v


def put(a, values):
    e.w(a, struct.pack(f"<{len(values)}i", *values))


cups, cars = u(DATA), u(DATA + 4)
assert (i32(DATA + 8), i32(DATA + 12)) == (148, 15)
for case in range(120):
    # from 0x591840, one word before the table of cups, to 0x59189c, behind the thresholds
    results = [0] * 148
    for _ in range(rnd.choice((0, 3, 28))):
        results[rnd.randrange(148)] = rnd.choice((1, 2, 3, rnd.randint(-8, 11)))
    places = [rnd.choice((0, 1, 2, 3, 4, rnd.randint(-1, 18))) for _ in range(15)]
    counts = (148, 15) if case % 2 else (rnd.randint(-3, 148), rnd.randint(-3, 15))
    put(cars, results)
    put(cups, places)
    put(DATA + 8, counts)
    e.call(0x4A22A0)
    points, rating = i32(DATA + 16), i32(DATA + 20)
    bar, percent = (struct.unpack("<i", struct.pack("<I", e.call(f).eax))[0] for f in (0x4A10C0, 0x4A1140))
    car, level = rnd.randrange(148), rnd.randint(1, 3)
    if case % 3 == 0:
        car = next((i for i, r in enumerate(results) if not 0 <= r <= 3), car)
    e.call(0x4A2710, eax=car, edx=level)
    cup, place = rnd.randint(1, 14), rnd.randint(1, 6)
    e.call(0x4A26D0, eax=cup, edx=place)
    kept = i32(cars + 4 * car), i32(cups + 4 * cup)
    # the reset clears as many results as the counts say
    put(cars, [1] * 148)
    put(cups, [1] * 15)
    left = "- -"
    if min(counts) >= 0:
        e.call(0x4A21C0, eax=SLOT)
        left = f"{sum(i32(cars, 148))} {sum(i32(cups, 15))}"
    some = " ".join(f"{i}:{r}" for i, r in enumerate(results) if r)
    print(*counts, "|", some, "|", *places, "|", points, rating, bar, percent, "|", car, level, kept[0], "|", cup, place, kept[1], "|", left)
