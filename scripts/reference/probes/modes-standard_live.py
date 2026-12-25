#!/usr/bin/env python3
"""Live check of the standard modes: one start per mode with a rewritten QRACE_1.DAT (in the instance's own copy),
injects lap events into the gameplay queue and prints state + screenshots.  modes-standard_live.py INSTANCE OUTDIR MODE..."""

import os
import shutil
import signal
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])
out = sys.argv[2] + "/"
modes = [int(x) for x in sys.argv[3:]]
T0 = time.time()


def log(*a):
    print(f"{time.time() - T0:7.1f}", *a, flush=True)


def g(o=0):
    return r.get(0x5917B4) + o


def st():
    b = g()
    return dict(
        stage=r.get(b + 0xBA0),
        screen=hex(r.get(b + 0xBA8)),
        state=r.get(b + 0xC10),
        mode=r.get(b + 0x30),
        laps=r.get(b + 0x10),
    )


def carlist():
    # the elimination list / racing human pointer give car handles; walk the class-4 list through the session's human pointer instead
    ses = r.get(0x592278)
    return r.get(r.get(ses + 4) + 0x1B4)


def car(c):
    d = r.get(c + 4)

    def f(o):
        return round(r.f32(d + o), 4)

    return dict(
        pos=r.get(d + 0x1D8, "u8"),
        boost=r.get(d + 0x1D9, "u8"),
        lap=r.get(d + 0x1DA, "u8"),
        ctl=r.get(d + 0x11C),
        fin=r.get(d + 0x1F4, "i32"),
        prog=f(0x64),
        lat=f(0x100),
        best=f(0x1E8),
        cur=f(0x1EC),
        last=f(0x1F0),
        race=f(0x1E0),
        boost_t=f(0x1E4),
    )


def inject(c):
    d = r.get(r.get(0x5924DC) + 4)
    n = r.get(d + 0x18)
    r.write(d + 0x1C + 16 * n, struct.pack("<4I", 8, c, 0, 0))
    r.write(d + 0x18, struct.pack("<I", n + 1))


def duel(p, k):
    # laps 1 and 2: the player leads at the line (position forced); lap 3: the opponent does
    os.kill(r.pid(), signal.SIGSTOP)
    c = p if k < 2 else r.get(0x8E1198)
    for x in (p, r.get(0x8E1198)):
        r.write(r.get(x + 4) + 0x1D8, bytes([1 if x == c else 2]))
    inject(c)
    os.kill(r.pid(), signal.SIGCONT)
    time.sleep(0.6)
    L = r.f32(r.get(0x8F9E30) + 0x48)
    pp = r.f32(r.get(p + 4) + 0x64)
    log(
        "duel",
        dict(beaten=r.get(0x8E1128), stage=r.get(0x8E1118), finished=r.get(0x8E1110)),
        "opponents (m ahead, lateral, speed)",
        [
            (
                round((r.f32(r.get(o + 4) + 0x64) - pp) * L, 1),
                round(r.f32(r.get(o + 4) + 0x100), 2),
                round(r.f32(r.get(o + 4) + 0xD4), 1),
            )
            for o in r.get(0x8E1198, "u32", 4)
            if o
        ],
        "v",
        round(r.f32(r.get(p + 4) + 0xD4), 1),
    )


def wait(cond, t, step=0.05):
    e = time.time() + t
    while time.time() < e:
        try:
            if cond():
                return True
        except Exception:
            pass
        time.sleep(step)
    return False


NAMES = {1: "RACING", 2: "RACING_BOOST", 3: "ELIMINATION", 5: "DUEL", 11: "TIMEATTACK"}
TRACK = os.environ.get("TRACK", "JAPBF")


def part(c, ctl, one=""):
    return f":PARTICIPANT\n{one}\t:CAR {c}\n\t:CONTROL {ctl}\n\n"


Q = r.game + "/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"
if not os.path.exists(Q):
    r.start(size="640x480", wait=1)
    r.stop()


def script(m):
    os.path.exists(Q) and os.remove(Q)
    ai = (
        []
        if m == 11
        else [
            part(c, "AI_ACTIVE")
            for c in ("FR500", "FR100", "MUSTANG_GTR", "GT90", "VISOS")
        ]
    )
    open(Q, "w").write(
        f":TRACK {TRACK}\n\n:GAMEPLAY {NAMES[m]}\n\n:NUMBER_OF_LAPS 3\n\n"
        + part("COBRA", "PLAYER_ACTIVE", "\t:PLAYER_INDEX PLAYER_ONE\n")
        + "".join(ai)
        + ":END\n"
    )


try:
    for m in modes:
        r.stop()
        script(m)
        log("pid", r.start(size="640x480", wait=13))
        for k in ("Return:.15", "Return:.15", "Up:.15", "Return:.15"):
            r.key(k)
            time.sleep(2)
        ok = wait(lambda: r.get(g(0xC10)) == 6, 60)
        p = carlist()
        log("mode", m, "pre-race", ok, st(), car(p))
        r.shot(f"{out}m{m}_grid.png")
        r.key("Return")
        t = time.time()
        ok = wait(lambda: r.get(g(0xC10)) == 3, 60)
        log("racing", ok, "after", round(time.time() - t, 1), car(p))
        r.shot(f"{out}m{m}_go.png")
        r.xdo("keydown", "Up")
        ok = wait(lambda p=p: r.get(r.get(p + 4) + 0x1F4, "i32") == 0, 60)
        log("over the line", ok, car(p))
        time.sleep(3)
        log(car(p))
        r.shot(f"{out}m{m}_race.png")
        if m == 2:
            [
                (r.key(k), log("key", k, car(p)))
                for k in (
                    "space",
                    "Control_L",
                    "Shift_L",
                    "Alt_L",
                    "b",
                    "z",
                    "x",
                    "c",
                    "Control_R",
                    "Shift_R",
                    "Return",
                    "a",
                    "s",
                )
                if r.get(r.get(p + 4) + 0x1D9, "u8") == 2
            ]
            r.shot(out + "m2_burn.png")
        for k in range(4):
            if r.get(g(0xC10)) != 3:
                break
            duel(p, k) if m == 5 else inject(p)
            time.sleep(0.7)
            log("lap event", k + 1, car(p), st())
            r.shot(f"{out}m{m}_lap{k + 1}.png")
            time.sleep(2)
        r.xdo("keyup", "Up")
        t = time.time()
        wait(lambda: r.get(g(0xC10)) != 3, 10)
        log(
            "ended",
            st(),
            "results",
            r.get(g(0xC44), "u32", 19),
            r.get(g(0xC78), "f32", 5),
        )
        for k in range(4):
            r.shot(f"{out}m{m}_end{k}.png")
            log(st())
            time.sleep(1.5)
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
