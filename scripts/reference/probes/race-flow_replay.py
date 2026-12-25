#!/usr/bin/env python3
"""Does a replay follow the race it recorded? Live: quick race from the main menu (boots an instance, or uses the running one at the START screen),
pause during the countdown, drive, END RACE, VIEW REPLAY, then RETRY; logs the flow and compares all six cars tick by tick.
  race-flow_replay.py N OUTDIR [SECONDS]"""

import sys
import os
import time
import struct
import subprocess
import threading
import pickle

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])
W = sys.argv[2]
SEC = float(sys.argv[3]) if len(sys.argv) > 3 else 15
if not r.pid():
    r.start(size="320x240")
M = os.open(f"/proc/{r.pid()}/mem", os.O_RDONLY)


def mem(a, n):
    return os.pread(M, n, a)


def u(a):
    return struct.unpack("<I", mem(a, 4))[0]


def f(a):
    return struct.unpack("<f", mem(a, 4))[0]


t0 = time.time()


def log(*a):
    return print(f"{time.time() - t0:8.3f}", *a, flush=True)


runs = []
stop = False


def flow():
    g = u(0x5917B4)
    o = dict(
        stage=hex(u(g + 0xBA0)),
        mod=hex(u(g + 0xBA8)),
        state=u(g + 0xC10),
        uimod=u(0x591A84),
        scale=round(f(0x8E3544), 2),
        frozen=u(0x5948A8),
    )
    p = u(0x595260)
    o.update(rreq=u(p + 8), rmode=u(p + 12))
    s = u(0x592278)
    if s:
        s = u(s + 4)
        if s:
            o.update(paused=u(s + 0x50), cd=u(s + 0x60) & 1, hum=u(s + 0x4C))
    return o


def cars():
    """car data pointers of the six cars, in list order (+0xac next, +0xb0 previous)"""
    s = u(u(0x592278) + 4)
    c = u(s + 0x1B4)
    L = [c]
    while (p := u(u(L[0] + 4) + 0xB0)) and u(p) == 4 and p not in L:
        L.insert(0, p)
    while (p := u(u(L[-1] + 4) + 0xAC)) and u(p) == 4 and p not in L:
        L.append(p)
    return [u(c + 4) for c in L]


def sampler():
    prev = {}
    cur = None
    lastT = None
    ph = 0
    while not stop:
        try:
            o = flow()
            ch = {k: v for k, v in o.items() if prev.get(k) != v}
            T = f(0x5917C4)
            if ch:
                log(ch, "T=%.4f" % T, "rng", u(0x592620))
                prev = o
            x = f(0x591D38)
            if x != ph:
                ph = x
                phases.append((round(time.time() - t0, 3), x))
            if o.get("cd") and (
                cur is None or cur["s"] != u(0x592278) or T < cur["T0"]
            ):
                cur = dict(s=u(0x592278), T0=T, mode=o["rmode"], S={}, L=cars())
                runs.append(cur)
                log("run", len(runs), "T0", T, "cars", len(cur["L"]))
            if not o.get("cd"):
                cur = None
            if cur and T != lastT:
                b = [mem(p + 0x44, 12) for p in cur["L"]]
                if f(0x5917C4) == T:
                    cur["S"][round((T - cur["T0"]) / 0.0166)] = (
                        o["state"],
                        [struct.unpack("<3f", x) for x in b],
                    )
                lastT = T
            time.sleep(0.001)
        except (OSError, struct.error, TypeError):
            prev = {}
            cur = None
            time.sleep(0.005)


phases = []


def wait(c, t=60, quiet=False):
    e = time.time() + t
    while time.time() < e:
        try:
            if c(flow()):
                return True
        except (OSError, struct.error, TypeError):
            pass
        time.sleep(0.01)
    if not quiet:
        log("TIMEOUT")
    return False


def passes(n):
    """wait for n passes of the main loop (0x8e3548 = start time of the frame): the machine may be slow"""
    for _ in range(n):
        x = u(0x8E3548)
        e = time.time() + 3
        while u(0x8E3548) == x and time.time() < e:
            time.sleep(0.002)


def key(k, gap=0, until=None):
    """hold for three passes, release for five; repeated until the condition holds"""
    for _ in range(8):
        log("KEY", k)
        r.xdo("keydown", k)
        passes(3)
        r.xdo("keyup", k)
        passes(5)
        time.sleep(gap)
        if until is None or wait(until, 2, quiet=True):
            return


def yellow(x, y):
    """is the highlight bar at this point of the 320x240 screen?"""
    b = subprocess.run(
        ["import", "-window", "root", "-depth", "8", "rgb:-"],
        env=r.env,
        capture_output=True,
    ).stdout
    i = (y * 320 + x) * 3
    return len(b) == 230400 and min(b[i], b[i + 1]) > b[i + 2] + 45


def cursor(k, x, y):
    for _ in range(12):
        if yellow(x, y):
            log("cursor at", x, y)
            return
        log("KEY", k)
        r.xdo("keydown", k)
        passes(1)
        r.xdo("keyup", k)
        passes(6)
        time.sleep(0.4)
    raise SystemExit("cursor not reached")


def ticks(n):
    T = f(0x5917C4) + n * 0.0166
    while f(0x5917C4) < T:
        time.sleep(0.003)


def shot(n):
    r.shot(f"{W}/{n}.png")
    log("SHOT", n)


if __name__ == "__main__":
    th = threading.Thread(target=sampler, daemon=True)
    th.start()
    try:
        key("Return", 1, lambda o: o["mod"] == "0xc")
        key("Return", 1, lambda o: o["mod"] == "0x13")
        log("rng at the main menu", u(0x592620))
        cursor("Up", 300, 97)
        shot("menu")
        key("Return", 0, lambda o: o["stage"] != "0x18")
        wait(lambda o: o["state"] == 6)
        passes(5)
        key("Escape")
        log("Escape in the intro:", flow())
        wait(lambda o: o.get("cd"), 90)
        ticks(20)
        key("Escape", 0, lambda o: o.get("paused"))
        a = f(0x5917C4), f(0x8E3550)
        shot("pause_cd")
        log("T", a, f(0x5917C4))
        key("Escape")
        log("Escape in the pause menu:", flow())
        key("Return", 0, lambda o: not o.get("paused"))
        wait(lambda o: o["state"] == 3, 120)
        r.xdo("keydown", "Up")
        for _ in range(int(SEC * 60 / 90)):
            ticks(30)
            r.xdo("keydown", "Left")
            ticks(8)
            r.xdo("keyup", "Left")
            ticks(40)
            r.xdo("keydown", "Right")
            ticks(12)
            r.xdo("keyup", "Right")
        r.xdo("keyup", "Up")
        key("Escape", 0, lambda o: o.get("paused"))
        log("paused")
        time.sleep(3)
        cursor("Down", 300, 169)  # END RACE
        shot("pause_end")
        key("Return", 2)
        shot("confirm")
        cursor("Left", 75, 193)
        shot("confirm2")
        key("Return", 0, lambda o: o["state"] == 1)
        shot("results")
        log("results")
        key("Return", 1, lambda o: o["mod"] == "0x38")
        shot("race_end")
        time.sleep(2)
        cursor("Up", 300, 115)
        shot("race_end2")
        key("Return", 0.1, lambda o: o["stage"] != "0x18" or o["state"] != 1)
        for i in range(3):
            shot(f"replay{i}")
        wait(lambda o: o["rmode"] == 3)
        wait(lambda o: o["rmode"] != 3, 200)
        wait(lambda o: o["mod"] == "0x38")
        time.sleep(1)
        shot("after_replay")
        time.sleep(2)
        cursor("Down", 300, 128)
        shot("race_end3")
        key("Return", 2)
        shot("retry_confirm")
        cursor("Left", 75, 193)
        key("Return", 0, lambda o: o["state"] != 1)
        for i in range(4):
            shot(f"retry{i}")
        wait(lambda o: o.get("cd"), 90)
        shot("retry_run")
    finally:
        stop = True
        th.join(2)
        pickle.dump((runs, phases), open(W + "/runs.pkl", "wb"))
        "--keep" in sys.argv or r.stop()
        log(
            "loading phase max",
            max((x for _, x in phases), default=None),
            len(phases),
            phases[:3],
            phases[-3:],
        )
        for i, c in enumerate(runs):
            log(
                "run",
                i,
                "replay mode",
                c["mode"],
                "samples",
                len(c["S"]),
                "last tick",
                max(c["S"], default=0),
            )
        if len(runs) > 1:
            A = runs[0]["S"]
            B = next(c for c in runs if c["mode"] == 3)["S"]
            k = sorted(set(A) & set(B))

            def dist(p, q):
                return sum((x - y) ** 2 for x, y in zip(p, q, strict=False)) ** 0.5

            for t in k[:: max(1, len(k) // 25)]:
                for d in (-1, 0, 1):
                    if t + d in B and A[t][1] == B[t + d][1]:
                        m = f"identical at shift {d}"
                        break
                else:
                    m = "max diff per car " + " ".join(
                        "%.4g" % dist(p, q)
                        for p, q in zip(A[t][1], B[t][1], strict=False)
                    )
                log("tick", t, "states", A[t][0], B[t][0], m)
