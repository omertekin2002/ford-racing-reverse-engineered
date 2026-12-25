#!/usr/bin/env python3
"""Live checks for docs/original/track-progress.md: quick race grid, start-line events, lap wrap, wrong-way icon.
Run: python3 scripts/reference/probes/track-progress_live.py N OUTDIR"""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])
out = sys.argv[2]
os.makedirs(out, exist_ok=True)
SES, TRK, GF = 0x592278, 0x8F9E30, 0x5917B4


def cars():
    s = r.u32(r.u32(SES) + 4)
    hd = r.u32(s + 0xB4 * 0 + 0)
    L = []
    # list 0x13: car +0xa8 next, +0xac prev (getters 4dfa70/4dfb20); start from player 1's car and walk both ways
    c = r.u32(s + 0x1B4)
    first = c
    while (p := r.u32(r.u32(first + 4) + 0xAC)) and r.u32(p) == 4 and p != c:
        first = p
    while c and first and len(L) < 8 and r.u32(first) == 4:
        L.append(first)
        first = r.u32(r.u32(first + 4) + 0xA8)
    return L


def row(c):
    v = r.u32(c + 4)
    b = r.mem(v, 0x260)
    f = lambda o, n=1: struct.unpack_from("<%df" % n, b, o)
    i = lambda o: struct.unpack_from("<i", b, o)[0]
    return dict(
        ctl=i(0x11C),
        place=b[0x1D8],
        lap=b[0x1DA],
        st=i(0x1F4),
        total=f(0x64)[0],
        u=f(0x68)[0],
        seg=i(0x10) >> 16,
        pos=f(0x44, 3),
        fwd=f(0x34, 3),
        rel=f(0x100)[0],
        line=f(0x104)[0],
        t0=f(0x1E0)[0],
        cur=f(0x1EC)[0],
        last=f(0x1F0)[0],
        best=f(0x1E8)[0],
        trig=f(0x110)[0],
        v=v,
        c=c,
    )


def fmt(d):
    return " ".join(
        f"{k}="
        + (
            ",".join("%.6g" % x for x in x_)
            if isinstance(x_, tuple)
            else "%.7g" % x_
            if isinstance(x_, float)
            else str(x_)
        )
        for k, x_ in d.items()
    )


try:
    print("pid", r.start(size="640x480"))
    r.shot(out + "/m0.png")
    r.key("Return", "Return")
    time.sleep(1)
    r.shot(out + "/m1.png")
    r.key("Return")
    t0 = time.time()
    n = 0
    while time.time() - t0 < 100:
        g = r.u32(GF)
        st = r.get(g + 0xC10, "i32")
        if st in (6, 3):
            break
        time.sleep(0.5)
        n += 1
        if n % 8 == 0:
            r.key("Return")
    print("state", st, "after", time.time() - t0)
    r.shot(out + "/grid.png")
    T = r.u32(TRK)
    L = r.f32(T + 0x48)
    n = r.u32(T + 0x94)
    print("track len", L, "n", n)
    if st == 6:
        for d in map(row, cars()):
            print(
                "GRID m=%.4f lat=%.4f" % (d["total"] * L, d["rel"] + d["line"]), fmt(d)
            )
    t0 = time.time()
    r.xdo("keydown", "Up")
    prev = None
    hit = 0
    while time.time() - t0 < 150:
        c = r.u32(r.u32(r.u32(SES) + 4) + 0x1B4)
        d = row(c)
        s = r.get(r.u32(GF) + 0xC10, "i32")
        k = (s, d["st"], d["lap"])
        if k != prev:
            print("%.2f state=%d" % (time.time() - t0, s), fmt(d))
            prev = k
        if d["st"] == 0:
            hit = hit or time.time()
            if time.time() - hit > 2:
                break
        time.sleep(0.005)
    r.xdo("keyup", "Up")
    # wrap: move the player to just before the line keeping its height, then let it roll over
    v = d["v"]
    print("BEFORE TURN", fmt(row(c)), "wrong-way conditions: forward dot from fwd")
    r.shot(out + "/right_way.png")
    r.write(v + 0x11C, struct.pack("<I", 5))
    # spin round: hold brake then reverse and steer, taking samples of heading vs track direction
    t0 = time.time()
    r.xdo("keydown", "Up")
    r.xdo("keydown", "Right")
    r.xdo("keydown", "space")
    shots = 0
    P = r.u32(T)
    TN = r.u32(T + 4)
    while time.time() - t0 < 25:
        d = row(c)
        s = r.f32(TN + 16 * d["seg"], 3)
        dot = s[2] * d["fwd"][0] - s[0] * d["fwd"][2]
        w = r.f32(r.u32(T + 0x28) + 4 * d["seg"])
        if int((time.time() - t0) * 4) != shots:
            shots = int((time.time() - t0) * 4)
            print(
                "%.2f dot=%.3f lat=%.2f w=%.2f u=%.5f"
                % (time.time() - t0, dot, d["rel"] + d["line"], w, d["u"])
            )
        if dot < -0.5:
            r.shot(out + "/wrong_way.png")
            print("SHOT wrong way", dot)
            break
        time.sleep(0.01)
finally:
    try:
        for k in ("Up", "Right", "space"):
            r.xdo("keyup", k)
    except Exception:
        pass
    r.stop()
