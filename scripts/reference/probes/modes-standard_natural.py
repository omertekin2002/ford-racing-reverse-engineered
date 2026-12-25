#!/usr/bin/env python3
"""Whole races of the ORIGINAL to their natural end: the player's car is handed to the AI after GO (control type 1), nothing else is forced.
modes-standard_natural.py INSTANCE OUTDIR MODE:TRACK:LAPS:CARS[:human] ...   Logs every change of race state, laps, places, boosts and the mode's own variables.
AI='car ...' and ME=car in the environment choose the cars (slow rivals: the player wins).
':human' leaves the car standing. RACING_BOOST first presses boost three times: Wine cannot send right Ctrl, so the key's idle handler (0x4971ae) is made to set the
'newly pressed' bit 0x400 until the car reacts."""

import os
import shutil
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])
out = sys.argv[2] + "/"
T0 = time.time()


def log(*a):
    print(f"{time.time() - T0:7.2f}", *a, flush=True)


def g(o=0):
    return r.get(0x5917B4) + o


NAMES = {1: "RACING", 2: "RACING_BOOST", 3: "ELIMINATION", 5: "DUEL", 11: "TIMEATTACK"}
AI = os.environ.get("AI", "FR500 FR100 MUSTANG_GTR GT90 VISOS").split()
ME = os.environ.get("ME", "COBRA")
STATE = {
    1: (0x8E12C0, 13),
    2: (0x8E12C0, 13),
    3: (0x8E11D0, 19),
    5: (0x8E1110, 45),
    11: (0x8E1610, 9),
}
Q = r.game + "/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"


def cars():
    c = r.get(r.get(r.get(0x592278) + 4) + 8)
    found = []
    while c:
        found.append(c)
        c = r.get(r.get(c + 4) + 0xAC)
    return found


def pid(c):
    return r.get(r.get(r.get(r.get(c + 4) + 0xB4) + 4) + 0x2C)


def st(c):
    d = r.get(c + 4)
    m = r.get(d + 0xC0)
    return dict(
        id=pid(c),
        pos=r.get(d + 0x1D8, "u8"),
        lap=r.get(d + 0x1DA, "u8"),
        ctl=r.get(d + 0x11C),
        fin=r.get(d + 0x1F4, "i32"),
        boost=r.get(d + 0x1D9, "u8"),
        burning=r.f32(d + 0x1E4) > 0,
        m74=r.f32(m + 0x74),
        best=round(r.f32(d + 0x1E8), 4),
        last=round(r.f32(d + 0x1F0), 4),
    )


def wait(cond, t):
    e = time.time() + t
    while time.time() < e:
        try:
            if cond():
                return True
        except Exception:
            pass
        time.sleep(0.02)
    return False


def part(c, ctl, one=""):
    return f":PARTICIPANT\n{one}\t:CAR {c}\n\t:CONTROL {ctl}\n\n"


if not os.path.exists(Q):
    r.start(size="640x480", wait=1)
    r.stop()
try:
    for spec in sys.argv[3:]:
        m, track, laps, n, *human = spec.split(":")
        m = int(m)
        n = int(n)
        os.path.exists(Q) and os.remove(Q)
        open(Q, "w").write(
            f":TRACK {track}\n\n:GAMEPLAY {NAMES[m]}\n\n:NUMBER_OF_LAPS {laps}\n\n"
            + part(ME, "PLAYER_ACTIVE", "\t:PLAYER_INDEX PLAYER_ONE\n")
            + "".join(part(c, "AI_ACTIVE") for c in AI[: n - 1])
            + ":END\n"
        )
        log("=====", spec, "pid", r.start(size="640x480", wait=13))
        for k in ("Return:.15", "Return:.15", "Up:.15", "Return:.15"):
            r.key(k)
            time.sleep(2)
        ok = wait(lambda: r.get(g(0xC10)) == 6, 90)
        L = r.f32(r.get(0x8F9E30) + 0x48)
        p = r.get(r.get(r.get(0x592278) + 4) + 0x1B4)
        log(
            "pre-race",
            ok,
            "track length",
            L,
            "difficulty",
            r.get(r.get(r.get(0x592278) + 4) + 0x7C),
        )
        q = r.get(g(0x44))
        while q:
            log(
                "  participant",
                r.get(q, "str", 20),
                "grid",
                r.get(q + 0x58),
                "ctl",
                r.get(q + 0x48),
            )
            q = r.get(q + 0x68)
        for c in cars():
            d = r.get(c + 4)
            md = r.get(d + 0xC0)
            log(
                "  session car",
                st(c),
                "metres",
                round(r.f32(d + 0x64) * L, 2),
                "lateral",
                round(r.f32(d + 0x100), 2),
                "super",
                r.get(md + 0x50),
                "charge",
                r.f32(d + 0x200),
            )
        if m == 5:
            log(
                "  duel ids",
                r.get(0x8E1130, "u32", 7),
                "opponent",
                pid(r.get(0x8E1198)),
            )
        r.key("Return")
        log("go", wait(lambda: r.get(g(0xC10)) == 3, 90))
        d = r.get(p + 4)
        if m == 2:
            r.xdo("keydown", "Up")
            time.sleep(3)
            for k in range(3):
                n0 = r.get(d + 0x1D9, "u8")
                r.write(0x4971AE, bytes.fromhex("80480504"))
                wait(lambda d=d, n0=n0: r.get(d + 0x1D9, "u8") != n0, 2)
                r.write(0x4971AE, bytes.fromhex("806005f3"))
                log(
                    "press",
                    k + 1,
                    st(p),
                    "left",
                    round(r.f32(d + 0x1E4), 3),
                    "speed",
                    round(r.f32(d + 0xD4), 2),
                )
                time.sleep(1)
                log(
                    "  left",
                    round(r.f32(d + 0x1E4), 3),
                    "model",
                    r.f32(r.get(d + 0xC0) + 0x74),
                )
                r.shot(f"{out}boost{k}.png")
                wait(lambda d=d: r.f32(d + 0x1E4) == 0, 60)
                time.sleep(0.5)
                log("burn over", st(p))
            r.xdo("keyup", "Up")
        if not human:
            r.write(d + 0x11C, struct.pack("<I", 1))
            log("player handed to the AI")
        old = {}
        end = time.time() + 780
        a, k = STATE[m]
        while time.time() < end:
            try:
                rs = r.get(g(0xC10))
                now = {"state": (rs, r.get(g(0xBA0)))}
                now["mode"] = r.get(a, "u32", k)
                if rs in (3, 1):
                    now.update({c: st(c) for c in cars()})
            except Exception as e:
                log("read", e)
                time.sleep(0.2)
                continue
            for c, v in now.items():
                if old.get(c) != v:
                    if c == "mode":
                        log("  mode vars", [hex(x) if x > 9999 else x for x in v])
                    elif c == "state":
                        log("  race state, stage", v)
                    else:
                        log("  PLAYER" if c == p else "  car   ", v)
                    if c == "mode" and old:
                        r.shot(f"{out}m{m}_{time.time() - T0:.0f}.png")
            old.update(now)
            if rs != 3:
                break
            time.sleep(0.1)
        log(
            "ended",
            "won/fin/..",
            r.get(g(0xC44), "i32", 13),
            "times",
            r.f32(g(0xC78), 5),
            "winner",
            r.get(g(0xC8C), "i32"),
            "module",
            hex(r.get(g(0xBA8))),
        )
        time.sleep(1.5)
        r.shot(f"{out}m{m}_end.png")
        r.stop()
finally:
    r.stop()
    shutil.copy(
        os.path.join(
            os.path.dirname(os.path.abspath(__file__)),
            "../../../game/DATA/ASCII/GAMEPLAY/QRACE_1.DAT",
        ),
        Q,
    )
    log("stopped")
