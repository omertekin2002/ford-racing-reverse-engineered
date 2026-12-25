#!/usr/bin/env python3
"""Live checks for save-profile.md: a save file written by save-profile_build.py is accepted; best lap offered by END RACE and RESTART, marks, saved row;
ESC on DRIVER_SELECT after CHANGE PROFILE; what happens when the file cannot be written.   usage: save-profile_live.py N OUTDIR exchange|race|nosave"""

import os
import struct
import sys
import time
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from navigate import Game

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("b", H + "/save-profile_build.py")
B = importlib.util.module_from_spec(sp)
sp.loader.exec_module(B)
n, out, what = int(sys.argv[1]), sys.argv[2], sys.argv[3]
os.makedirs(out, exist_ok=True)
g = Game(n)
t0 = time.time()
SV = g.game + "/SAVEDATA/AUTOSAVE/autosave"
NAMES = [(a, i) for a, z, i in B.chunks()]
P = 0x8D9960


def ix(name, i):
    return NAMES.index((name, i))


def say(*a):
    return print(f"{time.time() - t0:7.2f}", *a, flush=True)


def shot(t):
    return g.shot(f"{out}/{t}.png")


def row(slot, track, cls, rd=None):
    t = g._u(P + slot * 0x1DC + 0x1A8) + track * 800 + cls * 100
    return [
        (
            *g.rd(t + 20 * p, 3),
            struct.unpack("<iI", g.rd(t + 20 * p + 4, 8)),
            g.rd(t + 20 * p + 12, 8).decode("utf-16le").split("\0")[0],
        )
        for p in range(5)
    ]


def filerow(slot, track, cls):
    v = B.values(open(SV, "rb").read())[ix(B.DP + "high_score_database", slot)]
    return [
        (*v[o : o + 3], struct.unpack("<iI", v[o + 4 : o + 12]))
        for o in (track * 800 + cls * 100 + 20 * p for p in range(5))
    ]


def until(m, t=25):
    g.wait(lambda: g.module == m and g.ui == 4, t, hex(m))
    time.sleep(1.2)


def trail(secs, stop=()):  # log every change of module / ui state / dirty / file time
    e = time.time() + secs
    last = None
    while time.time() < e:
        m = (
            hex(g.module),
            g.ui,
            g.gf(0xC98) & 2,
            os.path.getmtime(SV) - t0 > 0 and round(os.path.getmtime(SV) - t0, 2)
            if os.path.exists(SV)
            else None,
        )
        if m != last:
            say(m)
            last = m
        if g.module in stop and g.ui == 4:
            break
        time.sleep(0.02)


def car():
    return g.cars()[0][2]


if what == "exchange":
    g.start(size="640x480", wait=0)
    g.stop()  # make the private copy, then replace its save
    v = B.values(open(SV, "rb").read())

    def w(name, i, b):
        return v.__setitem__(ix(name, i), b.ljust(len(v[ix(name, i)]), b"\0"))

    w("&game_settings.current_driver_profile", 0, struct.pack("<i", 1))
    u = "HANDMADE".encode("utf-16le")
    w(B.DP + "name", 1, u)
    w(B.DP + "high_score_name", 1, u)
    w("&" + B.DP + "volumes [volume_type_index]", 6 + 7 + 4, struct.pack("<f", 0.2))
    w(B.DR + "competition_results", 1, struct.pack("<4i", 0, 1, 2, 5))
    r = bytearray(v[ix(B.DP + "high_score_database", 1)])
    r[100:120] = (
        bytes([1, 1, 0, 0])
        + struct.pack("<iI", 12345, 53)
        + "HND".encode("utf-16le")
        + b"\0\0"
    )
    w(B.DP + "high_score_database", 1, bytes(r))
    data = B.build(v)
    s0 = Game.start

    def start(*a, **k):
        open(SV, "wb").write(data)
        return s0(*a, **k)

    g.start = lambda **k: start(g, **k)
try:
    g.boot()
    say("booted", g.where(), "profile", g.profile)
    if what == "exchange":
        say(
            "name",
            g.rd(P + 0x1DC + 6, 20).decode("utf-16le"),
            "effects volume",
            g._f(P + 0x1DC + 0x114),
            "cups",
            struct.unpack("<4i", g.rd(g._u(P + 0x1DC + 0xAC), 16)),
            "row",
            row(1, 0, 1)[0],
        )
        shot("exchange_main")
        g.key("Down", "Down", "Down", "Return")
        time.sleep(2)
        say("CHANGE PROFILE", g.where())
        if g.module == 0xC:
            shot("change_profile")
            g.key("Down")
            time.sleep(0.5)
            g.key("Escape")
            time.sleep(2)
            say("after ESC", g.where(), "profile", g.profile)
            shot("after_esc")
    if what == "race":
        slot = g.profile
        tk = "BAYAF"
        ti = 0
        g.setting(0, 1)
        for name, _how in (("quit", "Left"), ("restart", None)):
            g.race(tk, car="COBRA", mode="RACING", laps=2, ai=2)
            g.wait_go(freeze=False)
            c = car()
            cls = g._u(g._u(c + 0x208) + 0x154)
            say(name, "class", cls, "best lap so far", g._f(c + 0x1E8))
            say("before", row(slot, ti, cls))
            time.sleep(1)
            g.wf(c + 0x1E8, 40.0009 if name == "quit" else 41.5)
            for _ in range(8):
                g.key("Escape:.4")
                time.sleep(1)
                if g.module == 0x35:
                    break
            until(0x35)
            say("best lap now", g._f(c + 0x1E8))
            g.drawing(False)
            g.passes(60)
            g.key("Up" if name == "quit" else "Down")
            g.passes(60)

            def box():
                return g.call(0x4B8770)[0] != 0

            for _ in range(5):
                g.key("Return")
                try:
                    g.wait(box, 5)
                    break
                except TimeoutError:
                    pass
            g.passes(60)
            g.key("Left")
            g.passes(40)
            g.key("Return", gap=0)
            g.drawing()
            trail(12, (0x3A,))
            say("state", g.where())
            say("after", row(slot, ti, cls))
            if name == "quit":
                time.sleep(2)
                shot("results")
                for _ in range(6):
                    if g.module == 0x3A:
                        g.key("Return")
                        trail(3, (0x38,))
                say("in the file", filerow(slot, ti, cls))
                g.leave_race()
                say("left the race", row(slot, ti, cls)[:2])
    if what == "nosave":
        os.path.exists(SV) and os.remove(SV)
        os.mkdir(SV)
        say("file replaced by a directory", g.where())
        g.key("Return")
        until(0x3D)
        g.key("Up")
        time.sleep(0.6)
        shot("single")
        g.key("Return")
        try:
            trail(8)
        finally:
            shot("nosave")
            print(
                open(g.game + "/DEBUG.LOG", errors="replace").read()[-900:]
                if os.path.exists(g.game + "/DEBUG.LOG")
                else "no DEBUG.LOG"
            )
            print(open(g.dir + "/wine.log", errors="replace").read()[-600:])
finally:
    g.stop()
    if os.path.isdir(SV):
        os.rmdir(SV)
