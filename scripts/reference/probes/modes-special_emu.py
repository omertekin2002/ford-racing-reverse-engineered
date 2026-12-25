#!/usr/bin/env python3
"""Drive the ORIGINAL special-mode callbacks of fr3.exe (overtake, drafting, raceline, relay, skills, seconds) offline on
artifacts/reference/snap_race0 (JAPBF, 6 cars).  Usage: ~/.local/share/fr3-tools/venv/bin/python modes-special_emu.py [overtake|drafting|raceline|relay|skills|seconds|online ...]
Same x87 control word as the live game (0x1e7f). Builds on modes-standard_emu.py."""

import importlib.util
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import emu

H = os.path.dirname(os.path.abspath(__file__))

_E = emu.Emu


class E(_E):
    def __init__(s, snap=None, fpcw=0x1E7F):
        _E.__init__(s, snap, fpcw)


emu.Emu = E
sp = importlib.util.spec_from_file_location("std", H + "/modes-standard_emu.py")
std = importlib.util.module_from_spec(sp)
sp.loader.exec_module(std)
FRAME = 0x8E3550


class R(std.Race):
    """std.Race + helpers for tick / contact / draft events; place = car_reactivate_at (records distance)"""

    def __init__(s, mode, laps=3, diff=1, time=True):
        std.Race.__init__(s, mode, laps)
        e = s.e
        s.L = s.f(s.u(std.TRACK) + 0x48)
        s.wf(FRAME, 0.016)
        s.wf(std.DT, 0.016)
        e.hook(0x4A1520, lambda e: diff)
        s.w(s.d(s.u(std.SESSION)) + 0x7C, diff)
        e.hook(0x531B70, lambda e: s.say("bonus_banner"))
        e.hook(0x51A490, lambda e: s.say("wind", e.reg("eax"), e.reg("edx")))
        e.hook(0x51A4B0, lambda e: 0)
        e.hook(
            0x51A4F0,
            lambda e: s.say(
                "wind_strength", struct.unpack("<I", e.r(e.reg("esp") + 4, 4))[0]
            ),
            pop=4,
        )
        e.hook(
            0x4F7310,
            lambda e: s.say(
                "fader", e.reg("edx"), *struct.unpack("<6I", e.r(e.reg("esp") + 4, 24))
            ),
            pop=0x18,
        )
        e.hook(0x4EE650, s.msg)
        e.hook(0x524680, lambda e: 1)
        e.hook(0x4E6270, lambda e: s.say("to_ai"))
        s.placed = []
        e.hook(
            0x4F1400,
            lambda e: s.placed.append(
                (
                    s.name(e.reg("edx")),
                    *[
                        round(x, 6)
                        for x in struct.unpack("<4f", e.r(e.reg("esp") + 4, 16))
                    ],
                )
            ),
            pop=0x10,
        )

    def msg(s, e):
        (t,) = struct.unpack("<I", e.r(e.reg("esp") + 4, 4))
        s.say("EVENT", t)

    def tick(s, n=1):
        for _ in range(n):
            s.e.call(s.cb(0x340))

    def texts(s):
        return [tuple(x) for x in s.flush() if x[0] not in ("wind", "wind_strength")]

    def ais(s):
        return [c for c in s.cars if c != s.player]


def overtake():
    for diff in (1, 2, 3):
        r = R(4, diff=diff)
        r.init()
        print(
            "difficulty",
            diff,
            "time",
            r.f(0x8E123C),
            "S1",
            r.f(0x8E1244),
            "S2",
            r.f(0x8E1248),
            "needed",
            r.u(0x8E1228),
            "cars",
            r.u(0x8E1238),
        )
        p = r.f(r.d(r.player) + 0x64)
        print(
            "  session order",
            [r.name(c) for c in r.cars],
            "ahead m",
            [(a[0], round((a[1] - p) * r.L, 2), "lateral", a[3]) for a in r.placed],
        )
    r.flush()
    r.placed.clear()
    a = r.ais()

    def pos(k):  # player overtakes: order = k AIs behind
        s = a[k:] + [r.player] + a[:k]
        for i, c in enumerate(s):
            r.b(r.d(c) + 0x1D8, i + 1)

    for k, note in (
        (0, "last"),
        (1, "pass 1"),
        (1, "same"),
        (3, "pass 2 more in one frame"),
    ):
        pos(k)
        r.tick()
        print(
            note,
            "count",
            r.u(0x8E1224),
            "recycling",
            r.u(0x8E1234),
            "streak",
            r.u(0x8E1230),
            "time",
            round(r.f(0x8E123C), 4),
            r.texts(),
        )
    r.placed.clear()
    r.wf(r.d(a[1]) + 0x64, 1.5)
    r.wf(r.d(a[1]) + 0x68, 0.5)
    r.w(0x8E1254, a[1])
    r.wf(r.d(a[1]) + 0xD4, 30.0)
    q = r.u(0x8E1234)
    r.e.call(0x4F3480, eax=a[0])
    print(
        "recycle ahead of leader at 1.5 laps:",
        r.placed,
        "metres",
        round((r.placed[0][1] - 1.5) * r.L, 3),
        "recycling",
        q,
        "->",
        r.u(0x8E1234),
        r.texts(),
    )
    r.e.call(r.cb(0x354), eax=r.player, edx=a[0])
    print(
        "contact",
        "time",
        round(r.f(0x8E123C), 4),
        "cooldown",
        r.f(0x8E1240),
        "streak",
        r.u(0x8E1230),
        r.texts(),
    )
    r.e.call(r.cb(0x354), eax=r.player, edx=a[0])
    print("contact again", round(r.f(0x8E123C), 4), r.texts())
    r.w(0x8E1234, 0)
    r.w(0x8E1240, 0)
    pos(1)
    for _n in range(26):
        r.w(0x8E1234, 0)
        r.tick()
        t = r.texts()
        print(
            "overtake",
            r.u(0x8E1224),
            "streak",
            r.u(0x8E1230),
            "time",
            round(r.f(0x8E123C), 3),
            [x for x in t if x[0] != "fader"],
            [x for x in t if x[0] == "fader"][:1],
            "finished",
            r.u(0x8E1220),
        )
        if r.u(0x8E1220):
            break
    r.e.call(0x4F3210)
    std.res(r)
    p = r.g + 0xC44
    print("needed", r.u(p + 0xC), "done", r.u(p + 0x10), "time", r.f(p + 0x30))


def drafting():
    for diff in (1, 2, 3):
        r = R(6, diff=diff)
        r.init()
        p = r.f(r.d(r.player) + 0x64)
        print(
            "difficulty",
            diff,
            "time",
            r.f(0x8E10A0),
            "bonus",
            r.f(0x8E109C),
            "bar",
            r.f(0x8E10B0),
            "placed m",
            [(a[0], round((a[1] - p) * r.L, 2)) for a in r.placed],
        )
    r.w(FRAME, 0)
    r.wf(FRAME, 0.016)
    r.flush()
    cb = r.cb(0x35C)
    n = 0

    def draft(st):
        r.e.call(cb, eax=r.player, edx=r.u(0x8E1100), stack=[r.e.f(st)])

    for st in (0.3, 0.3, 0.24, 0.3):
        draft(st)
        print("strength", st, "bar", round(r.f(0x8E10B0), 5), "flag", r.u(0x8E1084))
    r.e.call(r.cb(0x354), eax=r.player, edx=r.u(0x8E1100))
    print("contact: bar", r.f(0x8E10B0), r.texts())
    for t in range(6):
        n = 0
        if not r.u(0x8E1100):
            break
        while r.u(0x8E1090) == t and n < 2000:
            r.tick()
            draft(0.5)
            n += 1
        print(
            "opponent",
            t + 1,
            "gone after",
            n,
            "ticks; time",
            round(r.f(0x8E10A0), 3),
            "next id",
            r.u(0x8E1098),
            "placed",
            r.placed[-1],
            "finished",
            r.u(0x8E1080),
            "winner",
            r.name(r.u(0x8E10FC)),
            r.texts(),
        )
        if r.u(0x8E1080):
            break
    r.e.call(0x4F1EF0)
    std.res(r)
    p = r.g + 0xC44
    print("opponents", r.u(p + 0xC), "drafted", r.u(p + 0x10), "time", r.f(p + 0x30))
    r = R(6)
    r.init()
    r.flush()
    r.wf(0x8E10A0, 0.02)
    r.tick()
    print(r.texts(), r.f(0x8E10A0))
    r.tick()
    print("time out", r.texts(), r.u(0x8E1080))


def raceline():
    r = R(7)
    r.init()
    d = r.d(r.player)
    print("width", r.f(0x8E1298), "length", r.f(0x8E129C), "laps", r.u(0x8E128C))
    r.e.hook(0x467F00, lambda e: r.say("line_colour", e.reg("eax")))
    r.wf(d + 0x64, 0.3)
    r.wf(d + 0x68, 0.3)
    r.flush()
    print("colours", hex(r.u(0x8FC2AC)), hex(r.u(0x8FC2CC)))
    for lat, n in ((0.0, 5), (0.0, 320), (r.f(0x8E1298) + 3, 5)):
        r.wf(d + 0x100, lat)
        r.wf(d + 0x10C, lat)
        r.tick(n)
        print(
            "offset",
            round(lat, 3),
            "ticks",
            n,
            "charge",
            round(r.f(0x8E12A0), 5),
            "on line",
            r.u(0x8E1284),
            "colour timer",
            round(r.f(0x8E12A8), 4),
            r.texts()[-2:],
        )
    for nm, a in (
        ("press", 0x4F3B40),
        ("hold", 0x4F3B80),
        ("hold", 0x4F3B80),
        ("car tick", 0x4F3C40),
        ("release", 0x4F3BF0),
        ("car tick", 0x4F3C40),
    ):
        r.e.call(a, eax=r.player)
        print(
            nm,
            "charge",
            round(r.f(0x8E12A0), 5),
            "car+1e4",
            round(r.f(d + 0x1E4), 5),
            "model+74",
            r.f(r.u(d + 0xC0) + 0x74),
            "state",
            r.u(0x8E12B0),
            r.texts(),
        )
    r.w(0x8E12A0, 0)
    r.e.call(0x4F3B40, eax=r.player)
    print("press empty", r.texts())
    r.e.call(0x4F3BF0, eax=r.player)
    print("state", r.u(0x8E12B0))
    a = r.ais()
    r.order([a[0], r.player] + a[1:])
    for c in (r.player, a[0]):
        for k in range(3):
            r.wf(r.d(c) + 0x1EC, 60 + k)
            r.lap(c)
            print(
                "lap", r.name(c), r.state(c), r.texts(), "winner", r.name(r.u(0x8E12B4))
            )
    r.e.call(0x4F3CD0)
    std.res(r)


def relay():
    r = R(8)  # four cars: two teams, control 5/6 and 1/2
    a = r.ais()
    t = {r.player: (0, 5), a[0]: (0, 6), a[1]: (1, 1), a[2]: (1, 2)}
    for c in r.cars:
        tm, ct = t.get(c, (9, 4))
        r.w(r.d(c) + 0x1DC, tm)
        r.w(r.d(c) + 0x11C, ct)
    r.w(r.g + 0x28, 6)
    r.e.hook(
        0x4F4B80,
        lambda e: r.placed.append(
            (
                r.name(e.reg("edx")),
                *[round(x, 6) for x in struct.unpack("<4f", e.r(e.reg("esp") + 4, 16))],
            )
        ),
        pop=0x10,
    )
    for x in (0x4E4E40, 0x4E3390, 0x4EBBB0, 0x50C760):
        r.e.hook(x, lambda e, x=x: r.say("camera", x))
    r.init()
    r.tick()
    k = [r.u(0x8E1354 + 4 * i) for i in (0, 1)].index(r.player)
    A, P = 0x8E1354 + 4 * k, 0x8E135C + 4 * k
    print(
        "active",
        [r.name(r.u(0x8E1354 + 4 * i)) for i in (0, 1)],
        "limit",
        r.f(0x8E1330),
        "laps",
        r.u(0x8E1318),
        "trigger u",
        r.f(0x8E1334),
        "= -",
        (1 - r.f(0x8E1334)) * r.L,
        "m",
    )
    r.flush()
    d = r.d(r.player)
    r.wf(d + 0x64, 0.4)
    r.e.call(r.cb(0x350), eax=r.player, edx=0)
    print("trigger at progress .4", r.texts(), r.placed)
    r.wf(d + 0x64, 0.97)
    r.wf(d + 0x68, 0.97)
    r.e.call(r.cb(0x350), eax=r.player, edx=0)
    print(
        "trigger at .97",
        r.texts(),
        r.placed,
        "partner",
        r.state(r.u(P)),
        "model+74",
        r.f(r.u(r.d(r.u(P)) + 0xC0) + 0x74),
    )
    n = 0
    while r.u(A) == r.player and n < 1000:
        r.e.call(r.cb(0x35C), eax=r.player, edx=r.u(P), stack=[r.e.f(0.01)])
        r.tick()
        n += 1
    print(
        "drafting: swapped after",
        n,
        "ticks",
        r.texts(),
        "now",
        r.state(r.u(A)),
        "old",
        r.state(r.player),
        "swap progress",
        r.f(0x8E1348 + 4 * k),
    )
    q = 1 - k
    o = r.u(0x8E1354 + 4 * q)
    r.wf(r.d(o) + 0x64, 0.97)
    r.wf(r.d(o) + 0x68, 0.97)
    r.e.call(r.cb(0x350), eax=o, edx=0)
    print("AI team trigger", r.texts(), r.placed[-1])
    n = 0
    while r.u(0x8E1354 + 4 * q) == o and n < 5000:
        r.tick()
        n += 1
    print(
        "AI without drafting: swapped after",
        n,
        "ticks",
        r.texts(),
        r.state(r.u(0x8E1354 + 4 * q)),
    )


def skills():
    for diff in (1, 2, 3):
        for g in (10, 20, 23):
            r = R(9, diff=diff)
            r.w(r.g + 0x18, g)
            r.init()
            print(
                "diff",
                diff,
                "gates",
                g,
                "time",
                r.f(0x8E15B0),
                "k",
                r.f(0x8E15B8),
                r.f(0x8E15BC),
                r.f(0x8E15C0),
            )
    r.flush()
    e = r.e
    trig, td, c1, c2, d1, d2 = [e.alloc(0x200) for _ in range(6)]
    r.w(trig, 0, td)
    r.wf(td + 0x1C, 1.0)
    r.wf(td + 0x20, 3.0)
    r.w(td + 0x40, c1, c2)
    r.w(c1 + 4, d1)
    r.w(c2 + 4, d2)
    d = r.d(r.player)
    r.w(d + 0x1F4, 0)

    def gate(off, h1=0, h2=0):
        r.wf(d + 0x100, off)
        r.wf(d + 0x104, 0.0)
        r.b(d1 + 0xA8, 4 * h1)
        r.b(d2 + 0xA8, 4 * h2)
        t = r.f(0x8E15AC)
        e.call(r.cb(0x350), eax=r.player, edx=trig)
        return (
            round(r.f(0x8E15AC) - t, 4),
            "streak",
            r.u(0x8E1598),
            "hit",
            r.u(0x8E159C),
            "missed",
            r.u(0x8E15A0),
            "passed",
            r.u(0x8E15A4),
            "combos",
            r.u(0x8E15A8),
            r.texts(),
        )

    for a in ((1.0,), (3.99,), (4.0,), (-1.99,), (-2.0,), (1.0, 1), (1.0, 0, 1)):
        print("gate centre 1 radius 3: offset, cones hit", a, gate(*a))
    for i in range(1, 57):
        x = gate(1.0)
        if i % 5 == 0 or i < 3:
            print("streak", i, x)
    r.lap(r.player)
    print("lap", r.texts(), "winner", r.name(r.u(0x8E1604)))
    r.e.call(0x4F5E40)
    std.res(r)
    r = R(9)
    r.init()
    r.w(r.d(r.player) + 0x1F4, 0)
    r.flush()
    r.wf(0x8E15AC, 0.01)
    r.tick()
    print("time out", r.texts(), r.u(0x8E158C))


def seconds():
    r = R(10)
    for diff in (1, 2, 3):
        for good in (10, 12, 15, 20):
            r = R(10, diff=diff)
            r.e.hook(
                0x4ED050, lambda e, good=good: {1: good, 4: 4}.get(e.reg("eax"), 0)
            )
            r.init()
            print(
                "diff",
                diff,
                "tokens",
                good,
                "needed",
                r.u(0x8E138C),
                "time",
                r.f(0x8E1394),
                "k",
                r.f(0x8E1398),
                r.f(0x8E139C),
            )
    e = r.e
    bon, bd, gfx = [e.alloc(0x200) for _ in range(3)]
    r.w(bon, 0, bd)
    r.w(bd + 0x80, gfx)
    r.w(r.d(r.player) + 0x1F4, 0)
    r.flush()

    def tok(k, flags=1):
        r.w(bd + 0x18, k)
        r.b(bd + 0x1C, flags)
        e.call(r.cb(0x358), eax=r.player, edx=bon)
        return (
            "type",
            k,
            "flags",
            flags,
            "left",
            r.u(0x8E1378),
            "collected",
            r.u(0x8E137C),
            "bad",
            r.u(0x8E1380),
            "flags after",
            r.b(bd + 0x1C),
            r.texts(),
        )

    print(*tok(4))
    print(*tok(1))
    print(*tok(2))
    print(*tok(4))
    print(*tok(1, 3))
    print(*tok(1, 0))
    r.w(0x8E1378, 0)
    print(*tok(1))
    r.lap(r.player)
    print("lap, left 0", r.texts(), "winner", r.name(r.u(0x8E13E0)))
    r.e.call(0x4F5720)
    std.res(r)


if __name__ == "__main__":
    for k in sys.argv[1:] or [
        "overtake",
        "drafting",
        "raceline",
        "relay",
        "skills",
        "seconds",
    ]:
        print("##########", k)
        globals()[k]()
