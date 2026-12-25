#!/usr/bin/env python3
"""Progression test vectors from the ORIGINAL code, offline on artifacts/reference/snap_race0.
Usage: ~/.local/share/fr3-tools/venv/bin/python progression_emu.py [profile|rating|points|rewards|records|cup|cheat|all]"""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

SNAP = os.path.join(
    os.path.dirname(os.path.abspath(__file__)),
    "../../../artifacts/reference/snap_race0",
)
P, PS, CUP, CS, GF = 0x8D9960, 0x1DC, 0x8F9C20, 0xAC, 0x5917B4
GOAL = "INVALID CHALLENGE_COUNT CHALLENGE_POSITION CHALLENGE_THEME COMPETITION_POSITION COMPETITION_ROUND_POSITION CUP_AND_TOKEN_COUNT INITIALISATION SHIELD_COUNT TOKEN_COUNT".split()
REW = "INVALID CAR CHALLENGE COMPETITION CUP GAMEMODE LIVERIES MOVIE PICTURE_PACK SHIELD TOKEN TRACK TROPHY".split()


class G:
    def __init__(s, prof=1):
        s.e = e = Emu(SNAP, fpcw=0x1E7F)
        s.g = s.u(GF)
        s.prof = prof
        s.w(0x8D9830, prof)
        e.hook(0x401B80, lambda e: 0)
        e.hook(0x40B7A0, lambda e: 0)
        e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx") + 32))
        e.hook(0x40A640, lambda e: print("ASSERT", hex(e.ru32(e.reg("esp")))))
        e.hook(0x40A580, lambda e: 0)
        e.hook(0x40A4E0, lambda e: 0)
        for a in (0x51CE00, 0x51D5D0):
            e.hook(a, lambda e: 0)

    def u(s, a):
        return s.e.ru32(a)

    def i(s, a):
        return struct.unpack("<i", s.e.r(a, 4))[0]

    def w(s, a, *v):
        s.e.u.mem_write(a, struct.pack("<%dI" % len(v), *[x & 0xFFFFFFFF for x in v]))

    def c(s, a, *r, stack=()):
        x = list(r) + [0] * 4
        return s.e.call(a, eax=x[0], edx=x[1], ebx=x[2], ecx=x[3], stack=stack).eax

    def str(s, a):
        return s.e.r(a, 64).split(b"\0")[0].decode("latin1")

    def lst(s, h):
        n = s.u(s.u(h) + 0x10)
        while n:
            yield n
            n = s.u(n + 0x10)

    def cars(s):
        return list(s.lst(0x594C90))

    def comps(s):
        return list(s.lst(0x594CB4))

    def carid(s, name):
        return next(s.e.r(n + 0x20, 1)[0] for n in s.cars() if s.str(n + 0x23) == name)

    def new(s):
        s.c(0x4A0A70, s.prof)  # create a fresh profile

    def pf(s, off):
        return P + s.prof * PS + off

    def unlocked(s, t):
        n = s.c(0x4989C0, t)
        return [i for i in range(n) if s.c(0x4988F0, t, i)]


def profile():
    g = G()
    g.new()
    print("fresh profile (offset from 0x8d9960 + i*0x1dc, nonzero dwords):")
    for o in range(0, PS, 4):
        v = g.u(g.pf(o))
        if v:
            print(
                f"  +{o:03x} {v:08x} {struct.unpack('<f', struct.pack('<I', v))[0]:.6g}"
            )
    for t in range(1, 13):
        u = g.unlocked(t)
        print(
            f"  {t:2} {REW[t]:13} size {g.c(0x4989C0, t):4}  set {len(u):4} count() {g.c(0x498940, t)}",
            u if len(u) < 30 else "",
        )


def theme_names(g):
    return {n: (g.str(n + 0x23), g.u(n + 0x17C)) for n in g.cars() if g.u(n + 0x17C)}


def rating():
    g = G()
    g.new()
    ch = [n for n in g.cars() if g.u(n + 0x17C)]
    print("challenges in database order (index, car, theme id, challenge file, token):")
    for n in ch:
        print(
            "  ",
            g.e.r(n + 0x20, 1)[0],
            g.i(n + 4),
            g.str(n + 0x23),
            g.u(n + 0x17C),
            "|",
            g.str(n + 0x53),
            "|",
            g.str(n + 0x43),
        )
    ids = [g.i(n + 4) for n in ch]

    def st():
        return f"points {g.c(0x4A1050)} rating {g.c(0x4A10A0)} bar% {g.c(0x4A10C0)} complete% {g.c(0x4A1140)}"

    print("start", st())
    g.c(0x4A22A0)
    print("recomputed", st())
    seq = [
        ("challenge", ids[0], 1),
        ("challenge", ids[0], 1),
        ("challenge", ids[0], 3),
        ("challenge", ids[0], 2),
        ("challenge", ids[1], 2),
        ("cup", 1, 3),
        ("cup", 1, 2),
        ("cup", 1, 1),
        ("cup", 1, 3),
        ("cup", 2, 5),
        ("cup", 2, 4),
        ("cup", 2, 1),
    ]
    for k, i, v in seq:
        g.c(0x4A2710 if k == "challenge" else 0x4A26D0, i, v)
        g.c(0x4A22A0)
        print(
            k,
            i,
            v,
            "->",
            st(),
            "stored",
            g.c(0x4A2750 if k == "challenge" else 0x4A2700, i),
        )
    for k in range(2, 15):
        g.c(0x4A26D0, k, 1)
        g.c(0x4A22A0)
        print("cup", k, "won ->", st())
    for i in ids:
        g.c(0x4A2710, i, 3)
        g.c(0x4A22A0)
        print("challenge", i, "HARD ->", st())
    print("bar percent and rating by points:")
    for p in (
        0,
        1,
        5,
        7,
        10,
        11,
        15,
        17,
        19,
        20,
        21,
        27,
        49,
        50,
        75,
        99,
        100,
        107,
        147,
        179,
        180,
        200,
        279,
        280,
    ):
        g.c(0x4A1020, p)
        r = g.c(0x4A2670)
        g.c(0x4A1070, r)
        print(f"  {p}: rating {r} bar {g.c(0x4A10C0)} complete {g.c(0x4A1140)}")


def points():
    g = G()
    print("points table", [g.c(0x527440, i) for i in range(1, 7)])
    for tag, tab in (
        ("A", [[1, 2, 3], [2, 1, 4], [3, 3, 1], [4, 4, 2], [5, 5, 5], [6, 6, 6]]),
        ("ties", [[2, 1, 6], [1, 2, 5], [3, 3, 4], [4, 4, 3], [5, 6, 2], [6, 5, 1]]),
        ("all equal", [[1, 6], [6, 1], [2, 5], [5, 2], [3, 4], [4, 3]]),
    ):
        b = CUP + g.prof * CS
        n = len(tab[0])
        g.w(b, 1, 1, 1, n)
        g.w(b + 0x18, g.comps()[0] + 0x20)
        for c in range(6):
            for r in range(6):
                g.w(b + 0x1C + c * 0x18 + r * 4, tab[c][r] if r < n else 0)
        g.c(0x527630)
        print(
            tag,
            "round positions by car",
            tab,
            "-> table (car, points)",
            [(g.u(0x8F9BF0 + 8 * i), g.u(0x8F9BF4 + 8 * i)) for i in range(6)],
            "player place",
            g.c(0x5276D0, 0),
        )


def goals(g):
    for o in g.lst(0x59176C):
        for n in g.lst(o + 0x40):
            yield o, n


def rewards():
    g = G()
    g.new()
    print(
        "objectives:",
        [
            (g.str(o + 0x20), len(list(g.lst(o + 0x40))), len(list(g.lst(o + 0x44))))
            for o in g.lst(0x59176C)
        ],
    )
    base = {t: set(g.unlocked(t)) for t in range(1, 13)}

    def diff():
        return {
            REW[t]: sorted(set(g.unlocked(t)) - base[t])
            for t in base
            if set(g.unlocked(t)) - base[t]
        }

    def rebase():
        base.update({t: set(g.unlocked(t)) for t in base})

    def give(t, a, b=0, c=0):
        g.c(0x499670, t, a, b, c, stack=[0])
        d = diff()
        rebase()
        return d

    car = g.cars()
    cid = lambda n: g.i(n + 4)
    ch = [n for n in car if g.u(n + 0x17C)]
    for lvl in (1, 2, 3):
        n = ch[0]
        g.w(g.g + 0xC24, n)
        print(
            "challenge won, difficulty",
            lvl,
            g.str(n + 0x23),
            "->",
            give(2, 0xFFFFFFFF, 1, lvl),
        )
    print("challenge lost ->", give(2, 0xFFFFFFFF, 6, 3))
    for t in (3, 4):
        n = next(n for n in ch if g.u(n + 0x17C) == 1)
        g.w(g.g + 0xC24, n)
        g.e.call(0x499670, eax=3, edx=1, ebx=t, ecx=4, stack=[0])
        print("theme 1,", t, "of 4 done ->", diff())
        rebase()
    for c, p in ((1, 1), (1, 1), (1, 2), (2, 4), (2, 3), (14, 4), (14, 3), (14, 1)):
        g.w(g.g + 0xC34, c)
        print("competition", c, "place", p, "->", give(4, c, p))
    print("shields 6", give(8, 6), "shields 7", give(8, 7))
    print(
        "cups 14 tokens 27",
        give(6, 14, 27),
        "| 13, 28",
        give(6, 13, 28),
        "| 14, 28",
        give(6, 14, 28),
    )


def records():
    g = G()
    g.new()
    tl = g.c(0x523650)
    n = g.u(tl + 0x10)
    k = 0
    while n and k < 200:
        if g.str(n + 0x20 + 1) in ("JAPBF", "ALASAF", "OVAL1F"):
            r = g.u(n + 0x70)
            print(g.str(n + 0x21), "location", g.u(n + 0x6C), "table", hex(r))
            for cl in range(8):
                print(
                    "   class",
                    cl,
                    [
                        (
                            g.e.r(r + cl * 100 + p * 20, 3).hex(),
                            g.i(r + cl * 100 + p * 20 + 4),
                            hex(g.u(r + cl * 100 + p * 20 + 8)),
                            g.e.r(r + cl * 100 + p * 20 + 12, 8)
                            .decode("utf-16le", "replace")
                            .split("\0")[0],
                        )
                        for p in range(5)
                    ],
                )
        n = g.u(n + 0x10)
        k += 1
    print("tracks", k)
    n = g.u(tl + 0x10)
    bad = 0
    while n:  # default table = HARD target of the class + i * step
        r = g.u(n + 0x70)
        for cl in range(1, 8):
            m = {6: 4, 7: 3}.get(cl, cl)
            t = g.e.rf32(n + 0x20 + m * 16 + 0x8C + 12)
            b = int(t * 1000)
            st = 2 * int(b * 0.009999999776482582)
            v = [g.i(r + cl * 100 + p * 20 + 4) for p in range(5)]
            if g.e.r(r + cl * 100, 1)[0] and v != [b + k * st for k in range(5)]:
                bad += 1
                print("  differs", g.str(n + 0x21), cl, t, v) if bad < 9 else 0
        n = g.u(n + 0x10)
    print("tables that are not target + k*step:", bad)
    # insertion: 0x5327d0(table, name, car, class, [stack] time ms)
    tb = g.e.alloc(800)
    nm = g.e.alloc(16)
    g.e.u.mem_write(tb, bytes(800))
    print("insert into an empty / filled table (class 2):")
    for ms in (90000, 95000, 80000, 90000, 99999, 70000, 100000, 85000, 0, -5):
        r = g.e.call(
            0x5327D0, eax=tb, edx=nm, ebx=7, ecx=2, stack=[ms & 0xFFFFFFFF]
        ).eax
        print(
            "  ",
            ms,
            "->",
            r,
            [
                (g.e.r(tb + 200 + p * 20, 3).hex(), g.i(tb + 204 + p * 20))
                for p in range(5)
            ],
        )


def cup():
    g = G()
    g.new()
    for n in g.comps():
        d = n + 0x20
        k = g.u(d + 0x7C)
        print(
            g.i(n + 4),
            g.str(d + 4),
            "icon",
            g.str(d + 0x24),
            "cup",
            g.str(d + 0x34),
            "title",
            hex(g.u(d + 0x44)),
            "speech",
            hex(g.u(d + 0xB4)),
            "diff",
            g.u(d + 0x98),
            "class",
            g.u(g.u(d + 0x48) + 0x154),
            "car",
            g.str(g.u(d + 0x48) + 3),
            "rivals",
            [g.str(g.u(d + 0x4C + 4 * i) + 3) for i in range(g.u(d + 0x78))],
            "rounds",
            [
                (
                    g.str(g.u(d + 0x60 + 4 * i) + 1),
                    g.u(d + 0x80 + 4 * i),
                    g.u(d + 0x9C + 4 * i),
                )
                for i in range(k)
            ],
        )


def cheat():
    g = G()
    g.new()
    g.c(0x4A0250)
    print(
        "after the cheat: points",
        g.c(0x4A1050),
        "rating",
        g.c(0x4A10A0),
        {REW[t]: g.c(0x498940, t) for t in range(1, 13)},
        "trophies",
        g.unlocked(12),
    )
    print(
        "  challenge results",
        sorted({g.c(0x4A2750, i) for i in range(g.c(0x4989C0, 2))}),
        "cup results",
        [g.c(0x4A2700, i) for i in range(1, 15)],
    )


if __name__ == "__main__":
    A = sys.argv[1:] or ["all"]
    F = dict(
        profile=profile,
        rating=rating,
        points=points,
        rewards=rewards,
        records=records,
        cup=cup,
        cheat=cheat,
    )
    for k in F if A == ["all"] else A:
        print("=====", k)
        F[k]()
