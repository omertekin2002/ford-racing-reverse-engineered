#!/usr/bin/env python3
"""TIMEATTACK ghost car in the running original: QRACE_1 of the instance's own copy becomes a time attack; drive over the line, then
write the player's stored progress to 0.97 so the per-substep projection walks him over the line again (lap 1 kept as the ghost), put him
back near the line and photograph the ghost.   track-progress_ghost_live.py INSTANCE OUTDIR"""

import os
import sys
import time
import struct
import signal
import shutil

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

r = Ref(sys.argv[1])
out = sys.argv[2] + "/"
os.makedirs(out, exist_ok=True)
T0 = time.time()


def log(*a):
    print(f"{time.time() - T0:7.1f}", *a, flush=True)


def F(a, k=1):
    return struct.unpack(f"<{k}f", r.mem(a, 4 * k))


Q = r.game + "/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"
if not os.path.exists(Q):
    r.start(size="640x480", wait=1)
    r.stop()


def wait(cond, t, step=0.02):
    e = time.time() + t
    while time.time() < e:
        try:
            if cond():
                return True
        except Exception:
            pass
        time.sleep(step)
    return False


def body():
    for i in range(10):
        n = r.u32(r.u32(0x8ECF40 + 4 * i) + 0x10)
        while n:
            b = n + 0x20
            if (
                r.mem(b + 1, 1)[0] == 5
                and r.u32(r.u32(r.u32(b + 0xC) + 4) + 0x11C) == 5
            ):
                return r.u32(b + 0x2C)
            n = r.u32(n + 0x10)


try:
    os.remove(Q)
    open(Q, "w").write(
        ":TRACK JAPBF\n\n:GAMEPLAY TIMEATTACK\n\n:NUMBER_OF_LAPS 3\n\n:PARTICIPANT\n\t:PLAYER_INDEX PLAYER_ONE\n\t:CAR COBRA\n\t:CONTROL PLAYER_ACTIVE\n\n:END\n"
    )
    r.start(size="640x480", wait=13)
    for k in ("Return:.15", "Return:.15", "Up:.15", "Return:.15"):
        r.key(k)
        time.sleep(2)

    def st():
        return r.get(r.get(0x5917B4) + 0xC10)

    log("grid", wait(lambda: st() == 6, 60))
    r.key("Return")
    log("race", wait(lambda: st() == 3, 60))
    c = r.u32(r.u32(r.u32(0x592278) + 4) + 0x1B4)
    v = r.u32(c + 4)
    g = r.u32(v + 0x88)
    G = r.u32(g + 4)
    log(
        "mode",
        r.get(r.get(0x5917B4) + 0x30),
        "ghost class",
        r.u32(g),
        "start total",
        F(v + 0x64),
        "ghost +144",
        F(G + 0x144),
        "best time",
        F(G + 0x134),
        "have",
        r.u32(G + 0x124),
    )
    r.xdo("keydown", "Up")
    log(
        "line",
        wait(lambda: r.get(v + 0x1F4, "i32") == 0, 60),
        F(v + 0x64),
        F(G + 0x138),
    )
    time.sleep(1)
    s = body()
    m0 = r.mem(s, 48)
    p0 = r.mem(s + 0x580, 12)
    time.sleep(4)
    T = r.u32(0x8F9E30)
    n = r.u32(T + 0x94)
    node = int(0.97 * n)
    os.kill(r.pid(), signal.SIGSTOP)
    log(
        "before",
        "samples",
        r.u32(G + 0x128),
        "lap time",
        F(G + 0x138),
        "pos",
        F(v + 0x44, 3),
        "u",
        F(v + 0x68),
    )
    r.write(v + 0x12, struct.pack("<H", node))
    r.write(v + 0x64, struct.pack("<4f", 0.97, 0.97, 0.97, 0.97))
    os.kill(r.pid(), signal.SIGCONT)
    log("kept", wait(lambda: r.u32(G + 0x124) == 1, 10, 0.003), "total", F(v + 0x64))
    k = r.u32(G + 0x12C)
    log(
        "best",
        F(G + 0x134),
        "samples-1",
        k,
        "times",
        F(G + 0x86DC, k + 1),
        "pos",
        [F(G + 0x485C + 16 * i, 3) for i in range(k + 1)],
    )
    r.xdo("keyup", "Up")
    r.write(s, m0)
    r.write(s + 0x580, p0)
    r.write(s + 0x5D0, bytes(12))
    r.write(s + 0x4E0, bytes(12))
    last = -1
    shots = 0
    e = time.time() + 40
    while time.time() < e:
        os.kill(r.pid(), signal.SIGSTOP)
        mat = r.u32(G + 0xAC)
        play, i, pt = r.u32(G + 0x120), r.u32(G + 0x130), F(G + 0x13C)[0]
        gp, pp = F(G + 0x44, 3), F(v + 0x44, 3)
        vis = r.u32(mat + 0x70) & 1
        os.kill(r.pid(), signal.SIGCONT)
        if pt - last > 0.1 or not play:
            last = pt
            d = sum((a - b) ** 2 for a, b in zip(gp, pp, strict=False)) ** 0.5
            log(
                f"play {play} idx {i} t {pt:.3f} ghost {gp} dist {d:.2f} visible {vis} player u {F(v + 0x68)[0]:.5f}"
            )
            if vis and shots < 14:
                r.shot(f"{out}ghost{shots:02d}_{pt:.2f}.png")
                shots += 1
        if not play:
            break
        time.sleep(0.01)
    r.shot(out + "after.png")
finally:
    r.stop()
    shutil.copy(H + "/../../../game/DATA/ASCII/GAMEPLAY/QRACE_1.DAT", Q)
    log("stopped")
