#!/usr/bin/env python3
"""Drive the ORIGINAL mode callbacks of fr3.exe offline on the race snapshot (artifacts/reference/snap_race0).
Usage: ~/.local/share/fr3-tools/venv/bin/python modes-standard_emu.py [grid|racing|boost|elimination|duel|timeattack|aiboost|targets]
HUD, sound, speech, fade and physics-list helpers are hooked so every call is printed."""

import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

SNAP = os.path.join(
    os.path.dirname(os.path.abspath(__file__)),
    "../../../artifacts/reference/snap_race0",
)
G, SESSION, TRACK, DT, FRAME = 0x5917B4, 0x592278, 0x8F9E30, 0x5948C8, 0x8E3550


class Race:
    def __init__(s, mode, laps=2):
        s.e = e = Emu(SNAP, fpcw=0x1E7F)
        s.g = s.u(G)
        s.w(s.g + 0x30, mode)
        s.w(s.g + 0x10, laps)
        s.w(s.g + 0xC10, 3)
        s.log = []
        H = {
            0x531E70: "banner",
            0x532090: "banner2",
            0x51D600: "speech",
            0x51CE20: "sfx",
            0x4F7310: "fade",
            0x501600: "collide",
            0x5311B0: "duel_list",
            0x5314B0: "duel_new",
            0x530CF0: "elim_list",
            0x515290: "alpha",
            0x512860: "reset_model",
            0x498510: "pad",
            0x50C760: "reset_input",
            0x4792E0: "rumble",
            0x52D810: "hud_select",
            0x4F7390: "fade2",
        }
        pops = {0x4F7310: 0x18, 0x515290: 4, 0x4792E0: 4, 0x4940B0: 4}
        for a, n in H.items():
            e.hook(
                a,
                (
                    lambda n: (
                        lambda e: s.say(n, *[e.reg(r) for r in ("eax", "edx", "ebx")])
                    )
                )(n),
                pop=pops.get(a, 0),
            )
        for a in (0x494030, 0x4940B0, 0x494130):
            e.hook(a, lambda e: 0, pop=pops.get(a, 0))

        # Unicorn mishandles the segment pushes in the C library's qsort and printf: qsort is replaced (its only comparator here, 0x4f0a00, orders by race position), printf skipped
        def qsort(e):
            assert e.reg("ecx") == 0x4F0A00
            a, n = e.reg("eax"), e.reg("edx")
            v = sorted(
                (s.u(a + 4 * i) for i in range(n)), key=lambda c: s.b(s.d(c) + 0x1D8)
            )
            s.w(a, *v)

        e.hook(0x534858, qsort)
        e.hook(0x401B80, lambda e: 0)
        e.hook(
            0x52DD90,
            lambda e: s.say(
                "format_time", struct.unpack("<I", e.r(e.reg("esp") + 4, 4))[0]
            ),
            pop=8,
        )
        e.hook(
            0x40B6E0, lambda e: e.alloc(e.reg("edx") + 32) + 16
        )  # 0x4f2b00 reads list[-1]
        e.hook(
            0x4EE650,
            lambda e: s.say(
                "message", struct.unpack("<I", e.r(e.reg("esp") + 4, 4))[0]
            ),
        )
        s.cars = []
        ses = s.u(SESSION)
        c = e.call(s.u(s.u(ses) * 0x68 + 0x8DCA2C), eax=ses, edx=0x13).eax
        while c:
            s.cars.append(c)
            c = e.call(s.u(s.u(c) * 0x68 + 0x8DD99C), eax=c, edx=0x13).eax
        s.player = next(c for c in s.cars if s.u(s.d(c) + 0x11C) == 5)

    def u(s, a):
        return struct.unpack("<I", s.e.r(a, 4))[0]

    def f(s, a):
        return struct.unpack("<f", s.e.r(a, 4))[0]

    def w(s, a, *v):
        s.e.u.mem_write(a, struct.pack("<%dI" % len(v), *[x & 0xFFFFFFFF for x in v]))

    def wf(s, a, *v):
        s.e.u.mem_write(a, struct.pack("<%df" % len(v), *v))

    def b(s, a, v=None):
        if v is None:
            return s.e.r(a, 1)[0]
        s.e.u.mem_write(a, bytes([v]))

    def d(s, c):
        return s.u(c + 4)

    def say(s, *a):
        s.log.append((a[0], *[hex(x) for x in a[1:]]))

    def name(s, c):
        return (
            "none"
            if not c
            else "PLAYER"
            if c == s.player
            else "ai%d" % [x for x in s.cars if x != s.player].index(c)
        )

    def init(s):
        return s.e.call(0x4EFEE0, eax=s.u(s.g + 0x30))

    def cb(s, off):
        return s.u(s.d(s.u(0x5924DC)) + off)

    def lap(s, c):
        return s.e.call(s.cb(0x348), eax=c)

    def order(s, cs):
        for i, c in enumerate(cs):
            s.b(s.d(c) + 0x1D8, i + 1)
            s.wf(s.d(c) + 0x64, 1 - 0.01 * i)

    def flush(s):
        l, s.log = s.log, []
        return l

    def state(s, c):
        d = s.d(c)
        return dict(
            car=s.name(c),
            pos=s.b(d + 0x1D8),
            boost=s.b(d + 0x1D9),
            lap=s.b(d + 0x1DA),
            control=s.u(d + 0x11C),
            fin=struct.unpack("<i", s.e.r(d + 0x1F4, 4))[0],
            best=round(s.f(d + 0x1E8), 4),
            cur=round(s.f(d + 0x1EC), 4),
            last=round(s.f(d + 0x1F0), 4),
            boost_t=round(s.f(d + 0x1E4), 4),
        )


def show(r, title, cars=None):
    print("--", title)
    for l in r.flush():
        print("   ", *l)
    for c in cars or []:
        print("   ", r.state(c))


def grid():
    r = Race(1)
    L = r.f(r.u(TRACK) + 0x48)
    # the ASI redirects the CALL at 0x5267f6 to a stub that stores (spacing, first) = (20, 10), or (15, 20) for tracks with FR2PORT.TXT, then runs 0x5268f0
    r.e.u.mem_write(0x5267F7, bytes.fromhex("f5000000"))
    r.e.u.mem_write(0x5268FC, bytes.fromhex("d80dd8045800d805dc045800"))
    for mode in range(1, 12):
        for n in (6, 2, 1):
            out = []
            for idx in range(n):
                p = r.e.alloc(0x6C)
                r.w(p + 0x58, idx)
                r.e.call(0x5267D0, eax=mode, edx=p, ebx=1, ecx=n)
                out.append((round(r.f(p + 0x5C) * L, 3), r.f(p + 0x60)))
            print("mode", mode, "cars", n, out)


def racing(boost=0):
    r = Race(1 + boost, 2)
    r.init()
    show(r, "init", r.cars)
    r.order(
        [c for c in r.cars if c != r.player][:2]
        + [r.player]
        + [c for c in r.cars if c != r.player][2:]
    )
    for lap in (1, 2):
        for c in sorted(r.cars, key=lambda c: r.b(r.d(c) + 0x1D8))[:3]:
            r.wf(r.d(c) + 0x1EC, 60.0 - lap)
            r.lap(c)
            show(r, f"lap {lap} crossed by {r.name(c)}", [c])
    if boost:
        r = Race(2, 3)
        r.init()
        r.flush()
        r.wf(DT, 1 / 60)
        r.wf(FRAME, 1 / 60)
        r.e.call(0x4F4050, eax=r.player)
        show(r, "press boost", [r.player])
        n = 0
        while r.u(r.d(r.player) + 0xCC):
            r.e.call(0x4F40F0, eax=r.player)
            n += 1
        show(r, f"burn ended after {n} ticks of 1/60 s", [r.player])
        r.e.call(0x4F4050, eax=r.player)
        r.e.call(0x4F4050, eax=r.player)
        show(r, "press twice", [r.player])
        r.w(r.d(r.player) + 0x1E4, 0)
        r.e.call(0x4F4050, eax=r.player)
        show(r, "press when empty", [r.player])


def elimination():
    for who in ("win", "out1", "out2", "second"):
        r = Race(3, 3)
        r.init()
        r.flush()
        ai = [c for c in r.cars if c != r.player]
        p = {"win": 0, "out1": 4, "out2": 2, "second": 1}[who]
        o = ai[:p] + [r.player] + ai[p:]
        r.order(o)
        print("=====", who, [r.name(c) for c in o])
        done = False
        alive = o
        for lap in (1, 2, 3):
            for c in alive:
                if r.u(r.d(c) + 0x1F4) == 0xFFFFFFFE or done:
                    continue
                r.wf(r.d(c) + 0x1EC, 50.0)
                r.lap(c)
                l = r.flush()
                r.e.call(r.cb(0x344))
                print(
                    f"lap {lap} {r.name(c)} crosses:",
                    l,
                    "out=",
                    [r.name(x) for x in o if r.u(r.d(x) + 0x1F4) == 0xFFFFFFFE],
                    "winner",
                    r.name(r.u(0x8E1204)),
                )
                done = any(x[0] == "message" for x in l)
            alive = [c for c in o if r.u(r.d(c) + 0x1F4) != 0xFFFFFFFE]
        r.e.call(0x4F2A90)
        res(r)


def duel():
    for win in (1, 0):
        r = Race(5, 3)
        made = []
        r.e.hook(
            0x4F1270,
            lambda e: (
                r.say("spawn"),
                made.append(
                    (
                        e.reg("edx"),
                        struct.unpack("<f", e.r(e.reg("esp") + 4, 4))[0]
                        * r.f(r.u(TRACK) + 0x48),
                        struct.unpack("<I", e.r(e.reg("esp") + 8, 4))[0],
                    )
                ),
                r.cars[0] if r.cars[0] != r.player else r.cars[1],
            )[2],
            pop=8,
        )
        r.init()
        print("init spawns (participant, metres ahead, fade)", made)
        r.flush()
        for lap in (1, 2, 3):
            made.clear()
            r.wf(r.d(r.player) + 0x1EC, 50.0 - lap)
            r.b(r.d(r.player) + 0x1D8, 1)
            c = (
                r.player
                if win or lap == 1
                else r.cars[0]
                if r.cars[0] != r.player
                else r.cars[1]
            )
            if c != r.player:
                r.b(r.d(r.player) + 0x1D8, 2)
                r.b(r.d(c) + 0x1D8, 1)
            r.lap(c)
            show(
                r,
                f"lap {lap} {r.name(c)} crosses first; spawns {[(a, round(m, 3), f) for a, m, f in made]}",
                [r.player],
            )
            print(
                "    beaten",
                r.u(0x8E1128),
                "opponents now",
                r.u(0x8E1118),
                "finished",
                r.u(0x8E1110),
                "winner",
                r.name(r.u(0x8E1190)),
            )
            if not win and lap == 2:
                break
        r.e.call(0x4F25B0)
        res(r)


def timeattack():
    r = Race(11, 3)
    r.init()
    t = r.f(0x8E1620)
    print("target", t, "record mode", r.u(0x8E1614))
    r.flush()
    for i, x in enumerate((t + 1.25, t, t - 0.5)):
        r.wf(r.d(r.player) + 0x1EC, x)
        r.lap(r.player)
        show(r, f"lap {i + 1} = {x:.3f}", [r.player])
        print(
            "    best",
            r.f(0x8E1628),
            "finished",
            r.u(0x8E1610),
            "winner",
            r.name(r.u(0x8E162C)),
        )
    r.e.call(0x4F6820)
    res(r)
    r = Race(11, 9)
    r.w(r.g + 0xB90, 2)
    r.w(r.g + 0xB98, 3)
    r.init()
    t = r.f(0x8E1620)
    print("RECORD MODE target", t, "record mode", r.u(0x8E1614))
    r.flush()
    for i in range(10):
        x = t + 3 - i * 0.5
        r.wf(r.d(r.player) + 0x1EC, x)
        r.lap(r.player)
        show(r, f"lap {i + 1} = {x:.3f}")
        print(
            "    target",
            r.f(0x8E1620),
            "best",
            r.f(0x8E1628),
            "finished",
            r.u(0x8E1610),
        )


def targets():
    # the time targets the running game computed from TIME.DAT and TIMEATTA.DAT, via the original lookup FUN_004d1910(track, class, difficulty)
    r = Race(11)
    print("multipliers", [r.f(0x8DB728 + 4 * i) for i in range(4)])
    for t in (
        "JAPBF",
        "JAPCF",
        "ALASAF",
        "ALASAR",
        "ENGAF",
        "OVAL1F",
        "BAYAF",
        "PACAF",
    ):
        p = r.e.alloc(32)
        r.e.w(p, t.encode() + b"\0")
        rec = r.e.call(0x523250, eax=p).eax
        if rec:
            print(
                t,
                {
                    c: [r.f(rec + 0x8C + k * 16 + 4 * d) for d in (1, 2, 3)]
                    for k, c in enumerate(
                        ("", "CLASSIC", "MODERN", "OFFROAD", "PERFORMANCE", "VINTAGE")
                    )
                    if k
                },
            )


def res(r):
    p = r.g + 0xC44
    print(
        "results: won",
        r.u(p),
        "finished",
        r.u(p + 4),
        r.u(p + 8),
        "numhumans",
        r.u(p + 0x14),
        "beaten",
        r.u(p + 0x20),
        "pos",
        r.u(p + 0x28),
        "target",
        r.f(p + 0x34),
        "best",
        r.f(p + 0x3C),
        "winner idx",
        struct.unpack("<i", r.e.r(p + 0x48, 4))[0],
    )


def aiboost():
    r = Race(2, 3)
    r.init()
    r.wf(FRAME, 1 / 60)
    a = next(c for c in r.cars if c != r.player)
    L = r.f(r.u(TRACK) + 0x48)
    pd = r.d(r.player)
    d = r.d(a)
    for pb in (0.0, 2.0):
        r.wf(r.u(pd + 0xC0) + 0x74, pb)
        for gap in (-120, -80, -60, -30, 0, 30, 49, 60, 100, 200):
            for lapd, frac in ((0.4, 0.4), (0.9, 0.9), (2.95, 0.95)):
                r.w(d + 0x10, 0)
                r.b(d + 0x1D9, 2)
                r.w(r.u(d + 0xC0) + 0x74, 0)
                r.wf(d + 0x64, lapd)
                r.wf(d + 0x68, frac)
                r.wf(pd + 0x64, lapd - gap / L)
                r.wf(d + 0x200, 0.0)
                v = r.e.call(0x4EA1E0, eax=a).eax
                print(
                    f"player_boosting {pb > 0} ai ahead by {gap:5} m lap {lapd:.2f}: rate/s {r.f(d + 0x200) * 60:.4f} fire {v & 0xFF}"
                )


if __name__ == "__main__":
    for k in sys.argv[1:] or [
        "grid",
        "racing",
        "boost",
        "elimination",
        "duel",
        "timeattack",
        "aiboost",
        "targets",
    ]:
        print("##########", k)
        racing(1) if k == "boost" else globals()[k]()
