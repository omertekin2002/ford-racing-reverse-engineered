#!/usr/bin/env python3
"""Live checks of the camera document, tick by tick through the navigate.py gate.  venv python camera_check_live.py N OUTDIR [drive,walls,sphere,bonnet,elim,replay]
drive: the chase cameras against the Python port on a real drive with walls | bonnet: pictures and matrices | elim: view after being eliminated | replay: F2 and look-behind in a replay"""

import sys
import os
import time
import math

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from navigate import Game, SES
from camera_port import Car, Chase, ReverseChase, PAR, look, hood, sub, ln

N, OUT = int(sys.argv[1]), sys.argv[2]
what = (sys.argv[3] if len(sys.argv) > 3 else "drive,bonnet,elim,replay").split(",")
os.makedirs(OUT, exist_ok=True)


class Cams:
    def __init__(s, g):
        s.g = g

    def D(s):
        return s.g._u(s.g._u(s.g._u(SES) + 4))

    def dd(s):
        return s.g._u(s.D() + 4)

    def cam(s):
        return s.g._u(s.g._u(s.dd() + 8) + 4)

    def subj(s):
        return s.g._u(s.g._u(s.dd()) + 4)

    def mnt(s):
        return s.g._u(s.g._u(s.cam() + 0x7C) + 4)

    def name(s):
        c = s.cam()
        return s.g.rd(c + 0x134, 32).split(b"\0")[0].decode("latin1") + "/%x" % s.g._u(
            c + 0xAC
        )

    def car(s, bb, gb):
        g = s.g
        c = s.subj()
        return Car(
            list(g._f(c + 0x44, 3)),
            [list(g._f(c + 0x14 + 16 * i, 3)) for i in range(3)],
            g._f(c + 0xD4),
            g._f(c + 0xD8),
            bb,
            gb,
        )

    def boxes(s):
        g = s.g
        q = g.call(0x43E360, eax=g._u(s.subj() + 0xC8))[0]
        G = g.call(
            0x43E360, eax=g.call(0x43D660, eax=g.call(0x517340)[0], edx=0x55CA74)[0]
        )[0]
        return list(g._f(q, 6)), list(g._f(G, 6))

    def pose(s):
        g = s.g
        c = s.cam()
        return (
            g._f(c + 0x44, 3),
            g._f(c + 0x114, 3),
            [g._f(c + 0x14 + 16 * i, 3) for i in range(3)],
            g._f(c + 0x10C),
        )

    def line(s):
        g = s.g
        d = s.dd()
        return (
            s.name(),
            "tv",
            g._u(d + 0xF0),
            "auto",
            g._u(d + 0xF4),
            "car %x" % s.subj(),
            "time %.3f fov %.2f" % (g._f(s.cam() + 0xD4), g._f(s.cam() + 0x10C)),
        )


def err(a, b):
    return max(abs(x - y) for x, y in zip(a, b, strict=False))


def drive(g, c):
    g.scripted()
    bb, gb = c.boxes()
    h = g.cars()[0]
    for nm in PAR:
        for _ in range(6):
            if c.name().startswith(nm):
                break
            g.call(0x4E3140, eax=c.D())
        m = Chase(*PAR[nm])
        m.init(c.car(bb, gb))
        clip = ground = 0
        worst = [0, 0, 0]
        for i in range(330):
            g.controls(
                h,
                1.0,
                0,
                0,
                0.0
                if i % 110 < 50
                else 0.9
                if nm in ("GAMECHASEA", "GAMECHASEC")
                else -0.9,
            )
            g.step(1)
            C = c.car(bb, gb)
            dt = g._f(0x8E3550)
            P = list(m.tick(C, dt))
            eye, tgt, M, fov = c.pose()
            T = m.target(C)
            q = g._u(c.mnt() + 0xAC)
            if (
                err(P, eye) > 2e-3
            ):  # wall or ground: the original stores the corrected point, so the port continues from it
                if err(P[::2], eye[::2]) > 2e-3:
                    clip += 1
                    ex = "wall" if clip < 4 else ""
                else:
                    ground += 1
                    ex = "ground" if ground < 4 else ""
                if ex:
                    print(
                        f"  {nm} tick {i} {ex}: port {[round(x, 3) for x in P]} original {[round(x, 3) for x in eye]} car {[round(x, 3) for x in C.pos]}"
                    )
                m.P = list(eye)
            else:
                worst[0] = max(worst[0], err(P, eye))
            worst[1] = max(worst[1], err(T, tgt))
            worst[2] = max(
                worst[2],
                max(err(a, b) for a, b in zip(look(eye, tgt), M, strict=False)),
            )
            m.e, m.h = g._f(q), g._f(q + 12)
        print(
            f"{nm}: 330 live ticks at dt {dt:.4f}, speed now {C.v:.1f}; {clip} ticks moved in the plane (walls), {ground} only in height; else eye {worst[0]:.1e}, look-at {worst[1]:.1e}, matrix {worst[2]:.1e}; fov {fov}",
            flush=True,
        )


def bonnet(g, c):
    bb, gb = c.boxes()
    while not c.name().startswith("GAMEBONNET"):
        g.call(0x4E3140, eax=c.D())
    for n, off, mz in (
        ("bonnet", [0, 1.5, -1.05], True),
        ("reverse_bonnet", [0, 1.4, 0.9], False),
    ):
        g.step(1)
        C = c.car(bb, gb)
        eye, tgt, M, fov = c.pose()
        W = C.R if mz else [[-x for x in C.R[0]], C.R[1], [-x for x in C.R[2]]]
        print(
            n,
            c.line(),
            "eye error %.1e matrix error %.1e"
            % (
                err(hood(C, off, mz), eye),
                max(err(a, b) for a, b in zip(W, M, strict=False)),
            ),
        )
        g.drawing(True)
        g.step(3)
        time.sleep(0.5)
        g.shot(f"{OUT}/{n}.png")
        g.drawing(False)
        g.call(0x4E3080, eax=c.D())
    for _i, n in enumerate(("a", "b", "c", "d")):
        g.call(0x4E3140, eax=c.D())
        g.step(60)
        g.drawing(True)
        g.step(2)
        time.sleep(0.4)
        g.shot(f"{OUT}/chase_{n}.png")
        print(c.line())
        g.drawing(False)


def walls(
    g, c
):  # full throttle into the wall, then look back: the camera would stand in front of the car, behind the wall
    g.scripted()
    bb, gb = c.boxes()
    h = g.cars()[0]
    n = 0
    for i in range(700):
        if i % 230 == 200:
            g.call(0x4E3080, eax=c.D())
            m = ReverseChase([0, 3.1, 5.85], [0, 1.6, 0.7], 4.0, 1.7)
            m.init(c.car(bb, gb))
        if i % 230 == 229:
            g.call(0x4E3080, eax=c.D())
        g.controls(h, 1.0, 0, 0, 0.0 if i % 230 < 100 else 0.7)
        g.step(1)
        if 200 <= i % 230 < 229:
            C = c.car(bb, gb)
            P = m.tick(C, g._f(0x8E3550))
            eye = c.pose()[0]
            d = [P[0] - C.pos[0], P[2] - C.pos[2]]
            q = [eye[0] - C.pos[0], eye[2] - C.pos[2]]
            k = math.hypot(*d)
            if err(P, eye) > 2e-3 and n < 12:
                n += 1
                print(
                    f"  tick {i}: unclipped {[round(x, 3) for x in P]} original {[round(x, 3) for x in eye]} car {[round(x, 3) for x in C.pos]}; fraction kept {(q[0] * d[0] + q[1] * d[1]) / k / k:.3f}, distance from the car-camera line {abs(q[0] * d[1] - q[1] * d[0]) / k:.4f} m"
                )


def sphere(
    g, c
):  # centre of the fade sphere (the collision body's position) against the car position, after a tick
    g.scripted()
    h = g.cars()[0]
    for i in range(240):
        g.controls(h, 1.0, 0, 0, 0.0)
        g.step(1)
        if i % 60 == 59:
            n = g._u(g.call(0x501750, eax=0)[0] + 0x10)
            while n:
                if g._u(g._u(n + 0x2C)) == 4:
                    b = g._u(n + 0x54)
                    cd = g._u(g._u(n + 0x2C) + 4)
                    d = sub(g._f(b, 3), g._f(cd + 0x44, 3))
                    v = g._f(cd + 0x54, 3)
                    print(
                        f"  tick {i} speed {ln(v):.2f} sphere - car {ln(d):.4f} m = speed * {ln(d) / max(ln(v), 1e-6):.5f} s; alpha {g._f(cd + 0x23C):.3f} eye distance {ln(sub(c.pose()[0], g._f(b, 3))):.3f}",
                        flush=True,
                    )
                n = g._u(n + 0x10)


def track(g, c, n, ev=lambda i: None):
    prev = None
    for i in range(n):
        ev(i)
        g.step(1)
        line = c.line()
        k = line[:-1]
        if k != prev:
            print("  tick", i, *line, flush=True)
            prev = k


def main():
    with Game(N, size="320x240" if what == ["drive"] else "640x480") as g:
        c = Cams(g)
        if {"drive", "bonnet", "walls", "sphere"} & set(what):
            g.race("JAPBF", ai=2)
            print(c.line())
            g.step(3)
            g.wait_go()
            print(
                "GO",
                c.line(),
                "setting",
                g._u(0x8D9A4C + 0x1DC * g.profile),
                flush=True,
            )
            if "drive" in what:
                drive(g, c)
            if "walls" in what:
                walls(g, c)
            if "sphere" in what:
                sphere(g, c)
            if "bonnet" in what:
                g.scripted()
                bonnet(g, c)
        if "elim" in what:
            g.race("JAPBF", mode="ELIMINATION", laps=3, ai=5)
            g.wait_go()
            g.scripted()
            me = c.subj()
            L = g.cars()
            print("cars (race order list)", [hex(x[2]) for x in L], "me", hex(me))

            def ev(i):
                if i == 60:
                    g.w32(me + 0x1F4, -2)
                    print("  tick 60: own car out")

            track(g, c, 700, ev)
        if "replay" in what:
            g.race("JAPBF", ai=2)
            g.wait_go()
            g.scripted()
            h = g.cars()[0]
            for _i in range(500):
                g.controls(h, 1.0, 0, 0, 0.0)
                g.step(1)
            g.call(0x49F120)
            g.run()
            g.wait(lambda: g.stage == 0x18 and g.ui == 4, 60, "results")
            print("results", g.where(), c.line())
            g.passes(60)
            g.w32(0x5917D8, 0x38)
            g.w32(0x591A80, 2)
            g.wait(lambda: g.module == 0x38 and g.ui == 4, 30, "race end")
            g.freeze()
            g.call(0x4A5FF0)
            g.call(0x49C190, 0x19, 0, 2)
            g.run()
            g.wait(lambda: g.stage == 0xF and g.race_state in (3, 6), 90, "replay")
            g.freeze()
            g.keyboard(True)
            print(
                "replay",
                g.where(),
                c.line(),
                "control",
                g._u(c.subj() + 0x11C),
                flush=True,
            )
            for k in ["-"] + ["F2"] * 7 + ["Return", "BackSpace"]:
                if k != "-":
                    g.xdo("keydown", k)
                    time.sleep(0.1)
                    g.step(3)
                    g.xdo("keyup", k)
                    time.sleep(0.1)
                g.step(6)
                print(
                    "  key",
                    k,
                    "->",
                    *c.line(),
                    "race state",
                    g.race_state,
                    "control",
                    g._u(c.subj() + 0x11C),
                    flush=True,
                )
                for _ in range(20):
                    g.step(1)
            g.drawing(True)
            g.step(2)
            time.sleep(0.4)
            g.shot(f"{OUT}/replay.png")


if __name__ == "__main__":
    main()
