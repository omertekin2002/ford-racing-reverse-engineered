#!/usr/bin/env python3
"""Live checks of the special modes with state pokes (own instance copy only): modes-special_live2.py INSTANCE overtake|drafting|relay|raceline OUTDIR [TRACK]
Teleports the player's body to provoke passes, contacts and drafting; prints the mode's state on every change."""

import sys
import os
import time
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

n, what, out = sys.argv[1], sys.argv[2], sys.argv[3]
MODE = what.upper()
TRACK = sys.argv[4] if len(sys.argv) > 4 else "OVAL1F"


def part(car, ctl, team=None, one=False):
    return (
        ":PARTICIPANT\n"
        + ("\t:PLAYER_INDEX PLAYER_ONE\n" if one else "")
        + (f"\t:TEAM {team}\n" if team is not None else "")
        + f"\t:CAR {car}\n\t:CONTROL {ctl}\n\n"
    )


if MODE == "RELAY":
    ps = [
        part("COBRA", "PLAYER_ACTIVE", 0, True),
        *[part("COBRA", "PLAYER_INACTIVE", 0)] * 2,
        part("COBRA", "AI_ACTIVE", 1),
        *[part("COBRA", "AI_INACTIVE", 1)] * 2,
    ]
else:
    ps = [part("COBRA", "PLAYER_ACTIVE", None, True)] + [
        part(c, "AI_ACTIVE") for c in ("FR500", "FR100", "MUSTANG_GTR", "GT90", "VISOS")
    ]
r = Ref(n)
q = r.game + "/DATA/ASCII/GAMEPLAY/QRACE_1.DAT"
if not os.path.exists(q):
    r.start(size="640x480", wait=1)
    r.stop()
os.path.exists(q) and os.remove(q)
open(q, "w").write(
    f":TRACK {TRACK}\n\n:GAMEPLAY {MODE}\n\n:NUMBER_OF_LAPS 3\n\n"
    + "".join(ps)
    + ":END\n"
)


def wf(a, *v):
    r.write(a, struct.pack("<%df" % len(v), *v))


class Car:
    def __init__(s, c):
        s.c, s.d = c, r.u32(c + 4)
        s.m = r.u32(s.d + 0xC0)
        s.b = r.u32(s.m)
        s.pos, s.rot, s.vel = r.u32(s.b + 0x34), r.u32(s.b + 0x38), r.u32(s.b + 0x30)

    id = property(lambda s: s.d and r.u32(s.d + 0x2C))
    prog = property(lambda s: r.f32(s.d + 0x64))
    ctl = property(lambda s: r.u32(s.d + 0x11C))

    def info(s):
        return dict(
            part=hex(s.c),
            ctl=s.ctl,
            pos=r.mem(s.d + 0x1D8, 1)[0],
            st=r.get(s.d + 0x1F4, "i32"),
            m=round(s.prog * L, 1),
            lat=round(r.f32(s.d + 0x100) + r.f32(s.d + 0x104), 2),
            v=round(r.f32(s.d + 0xD4), 1),
            boost=round(r.f32(s.m + 0x74), 2),
        )


def warp(me, to, ahead, speed):
    """me: 'ahead' metres in front of 'to' along its forward axis (car+0x34), same heading and speed"""
    f = r.f32(to.d + 0x34, 3)
    p = r.f32(to.pos, 3)
    me_rot = r.mem(to.rot, 48)
    r.write(me.rot, me_rot)
    wf(me.vel, *[x * speed for x in f])
    wf(me.pos, p[0] + f[0] * ahead, p[1] + 0.05 + f[1] * ahead, p[2] + f[2] * ahead)


def show(k, S):
    print(f"{time.time() - T0:6.2f}", k, S)


def watch(sec, S, tag=""):
    prev = None
    e = time.time() + sec
    while time.time() < e:
        o = {k: r.get(*v) for k, v in S.items()}
        key = {k: v for k, v in o.items() if not isinstance(v, float)}
        if key != prev:
            show(
                tag,
                {k: round(v, 3) if isinstance(v, float) else v for k, v in o.items()},
            )
            prev = key
        time.sleep(0.01)


try:
    r.start(size="640x480", wait=13)
    t = T0 = time.time()
    g = 0
    for k in ("Return:.15", "Return:.15", "Up:.15", "Return:.15"):
        r.key(k)
        time.sleep(2)
    while time.time() - t < 80:
        g = r.u32(0x5917B4)
        st = r.u32(g + 0xC10) if g else 0
        if st == 6:
            r.key("Return")
        if st == 3:
            break
        time.sleep(0.1)
    L = r.f32(r.u32(0x8F9E30) + 0x48)
    ses = r.u32(r.u32(0x592278) + 4)
    P = Car(r.u32(ses + 0x1B4))
    print(
        "mode",
        r.u32(g + 0x30),
        "track",
        r.get(g, "str"),
        "length",
        L,
        "state",
        r.u32(g + 0xC10),
    )
    if what == "overtake":
        S = dict(
            count=(0x8E1224, "u32"),
            recycling=(0x8E1234, "i32"),
            streak=(0x8E1230, "u32"),
            cool=(0x8E1240, "f32"),
            time=(0x8E123C, "f32"),
        )
        A = [Car(c) for c in r.u32(0x8E1250, 7) if c]
        show("start, by position", S and None)
        for c in A:
            print("   ", c.info())
        R = sorted((c for c in A if c.c != P.c), key=lambda c: c.prog)
        warp(P, R[0], 12, 32)
        show("warp 12 m in front of the nearest", "")
        watch(3.0, S)
        r.shot(out + "/ot_pass.png")
        for c in A:
            print("   ", c.info())
        R = sorted(
            (c for c in A if c.c != P.c and c.prog > P.prog), key=lambda c: c.prog
        )
        warp(P, R[0], -6.0, 55)
        show("ram from behind", "")
        watch(2.5, S)
        r.shot(out + "/ot_hit.png")
        R = sorted((c for c in A if c.c != P.c), key=lambda c: c.prog)
        warp(P, R[-1], 12, 32)
        show("warp in front of all", "")
        watch(3.0, S)
        for c in A:
            print("   ", c.info())
    if what == "drafting":
        S = dict(
            id=(0x8E1098, "u32"),
            caught=(0x8E1090, "u32"),
            flag=(0x8E1084, "u32"),
            bar=(0x8E10B0, "f32"),
            cool=(0x8E10B4, "f32"),
            pause=(0x8E10B8, "f32"),
            time=(0x8E10A0, "f32"),
            fin=(0x8E1080, "u32"),
            race=(g + 0xC10, "u32"),
        )
        for k in range(5):
            tg = Car(r.u32(0x8E1100))
            print("target", tg.info())
            c0 = r.u32(0x8E1090)
            e = time.time() + 25
            while time.time() < e and r.u32(0x8E1090) == c0:
                warp(P, tg, -9.0, r.f32(tg.d + 0xD4))
                o = {k: r.get(*v) for k, v in S.items()}
                time.sleep(0.03)
                if k == 0 and e - time.time() < 23.5:
                    r.shot(out + "/dr_bar.png")
                    e -= 100 if False else 0
                    k = -1
            show(
                "caught",
                {
                    k: round(v, 3) if isinstance(v, float) else v
                    for k, v in {k: r.get(*v) for k, v in S.items()}.items()
                },
            )
            r.shot(out + f"/dr_{c0 + 1}.png")
            if r.u32(0x8E1080):
                break
            time.sleep(1.2)
        time.sleep(3)
        r.shot(out + "/dr_end.png")
        p = g + 0xC44
        print("R", r.u32(p, 11), "time", r.f32(p + 0x30))
    if what == "relay":
        S = {
            k: (a, "u32")
            for k, a in (
                ("open0", 0x8E1308),
                ("open1", 0x8E130C),
                ("run0", 0x8E1354),
                ("run1", 0x8E1358),
                ("next0", 0x8E135C),
                ("next1", 0x8E1360),
            )
        }
        S.update(
            draft0=(0x8E1338, "f32"),
            draft1=(0x8E133C, "f32"),
            lim0=(0x8E1340, "f32"),
            lim1=(0x8E1344, "f32"),
        )
        print("trigger", r.f32(0x8E1334), "limit", r.f32(0x8E1330))
        r.write(P.d + 0x11C, struct.pack("<I", 5))
        q = [Car(r.u32(0x8E1354)), Car(r.u32(0x8E1358))]
        o = q[1] if q[0].c == P.c else q[0]
        print("player slot", q.index(P) if P in q else [x.c for x in q].index(P.c))
        e = time.time() + 300
        prev = {}
        lastp = 0
        shots = 0
        while time.time() < e:
            v = {k: r.get(*x) for k, x in S.items()}
            key = {k: x for k, x in v.items() if not isinstance(x, float)}
            i = (
                [r.u32(0x8E1354), r.u32(0x8E1358)].index(r.u32(ses + 0x1B4))
                if r.u32(ses + 0x1B4) in r.u32(0x8E1354, 2)
                else -1
            )
            if i < 0:
                break
            me = Car(r.u32(0x8E1354 + 4 * i))
            nx = r.u32(0x8E135C + 4 * i)
            ot = Car(r.u32(0x8E1354 + 4 * (1 - i)))
            if nx and v[f"open{i}"]:
                warp(me, Car(nx), -9.0, max(r.f32(Car(nx).d + 0xD4), 5))
                tag = Car(nx).info()
            else:
                warp(me, ot, -15.0, r.f32(ot.d + 0xD4))
                tag = ""
            if key != prev or time.time() - lastp > 5:
                show(
                    "",
                    {
                        k: round(x, 3) if isinstance(x, float) else x
                        for k, x in v.items()
                    },
                )
                print(
                    "      me",
                    me.info(),
                    "partner",
                    tag,
                    "other",
                    ot.info(),
                    "race",
                    r.u32(g + 0xC10),
                    flush=True,
                )
                prev = key
                lastp = time.time()
                if v[f"open{i}"] and shots < 3:
                    time.sleep(0.6)
                    r.shot(out + f"/re_{shots}.png")
                    shots += 1
            if r.u32(g + 0xC10) != 3:
                break
            time.sleep(0.04)
        time.sleep(3)
        r.shot(out + "/re_end.png")
        p = g + 0xC44
        print("R", r.u32(p, 11), "best", r.f32(p + 0x3C))
finally:
    r.stop()
