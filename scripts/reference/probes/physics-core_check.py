#!/usr/bin/env python3
"""Compare physics-core_port.py bit by bit with the original functions (emulator, fpcw 0x1e7f) on the race snapshot, with random perturbations.
~/.local/share/fr3-tools/venv/bin/python physics-core_check.py [ROUNDS] [--f64]     SEED=n: other random states   --f64: port uses plain nearest f64 operations"""

import sys
import os
import struct
import random
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("port", H + "/physics-core_port.py")
P = importlib.util.module_from_spec(sp)
sp.loader.exec_module(P)
SNAP = H + "/../../../artifacts/reference/snap_race0"


class Mem:  # overlay on the emulator's memory
    def __init__(s, e):
        s.e = e
        s.o = {}

    def u(s, a):
        return s.o[a] if a in s.o else s.e.ru32(a)

    def f(s, a):
        return P._F.unpack(P._I.pack(s.u(a)))[0]

    def b(s, a):
        return s.u(a & ~3) >> 8 * (a & 3) & 255

    def wu(s, a, v):
        s.o[a] = v & 0xFFFFFFFF

    def wf(s, a, v):
        s.o[a] = P._I.unpack(P._F.pack(v))[0]

    def wb(s, a, v):
        k = 8 * (a & 3)
        s.o[a & ~3] = s.u(a & ~3) & ~(255 << k) | v << k


def bodies(e):
    r = []
    for i in range(10):
        n = e.ru32(e.ru32(0x8ECF40 + 4 * i) + 0x10)
        while n:
            r.append(n + 0x20)
            n = e.ru32(n + 0x10)
    return r


def regions(e, b):
    car = e.r(b + 1, 1)[0] == 5
    r = [("body", b, 0xBC), ("state", e.ru32(b + 0x2C), 0x670 if car else 0x1B0)]
    pts = e.ru32(b + 0x9C)
    for i in range(e.r(b + 5, 1)[0]):
        r.append((f"pt{i}", pts + 0x10C * i, 0x10C))
        w = e.ru32(pts + 0x10C * i + 0x100)
        if w:
            r.append((f"wheel{i}", w, 0x158))
    r.append(("slot", P.CARS + 0x31C * e.r(b, 1)[0], 0x31C))
    return r


def compare(e, m, b, name, stat):
    s = stat.setdefault(name, [0, 0, 0, {}])
    for n, a, z in regions(e, b):
        d = struct.unpack(f"<{z // 4}I", e.r(a, z))
        for i, v in enumerate(d):
            if a + 4 * i not in m.o:
                continue
            w = m.o[a + 4 * i]
            s[0] += 1
            if v != w and not (v | w) & 0x7FFFFFFF == 0:
                s[1] += 1
                s[2] = max(s[2], abs(v - w))
                s[3][f"{n}+{4 * i:x}"] = s[3].get(f"{n}+{4 * i:x}", 0) + 1


def unwritten(
    e, m, b, before
):  # memory the original changed but the port did not write
    r = []
    for n, a, z in regions(e, b):
        x, y = before[a], struct.unpack(f"<{z // 4}I", e.r(a, z))
        r += [
            f"{n}+{4 * i:x}"
            for i in range(z // 4)
            if x[i] != y[i] and a + 4 * i not in m.o
        ]
    return r


def main():
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 20
    if "--f64" in sys.argv:
        P.EXACT = False
    e = Emu(SNAP, fpcw=0x1E7F)
    R = random.Random(int(os.environ.get("SEED", "5")))
    bs = [b for b in bodies(e) if e.r(b + 1, 1)[0] == 5]
    stat = {}
    miss = set()
    gf = e.ru32(0x5917B4)
    print(len(bs), "cars, race state", e.ru32(gf + 0xC10), "dt", e.rf32(0x5948C8))

    def perturb(b):
        p = e.ru32(b + 0x2C)

        def j(a, n, s):
            return [
                e.wf32(a + 4 * i, e.rf32(a + 4 * i) + R.uniform(-s, s))
                for i in range(n)
            ]

        j(p + 0x5D0, 3, 20)
        j(p + 0x4E0, 3, 3000)
        j(p + 0x440, 3, 9000)
        j(p + 0x490, 3, 20000)
        j(b + 0x8C, 3, 1)
        j(b + 0x5C, 3, 1)
        A = [
            [e.rf32(p + 16 * i + 4 * k) + R.uniform(-0.2, 0.2) for k in range(3)]
            for i in range(3)
        ]
        A = P.ortho(A)
        for i in range(3):
            e.wf32(p + 16 * i, *A[i])
        for i in range(4):
            c = e.ru32(b + 0x9C) + 0x10C * i
            w = e.ru32(c + 0x100)
            e.w(c + 0xFC, bytes([R.random() < 0.7]))
            j(c + 4, 1, 0.1)
            j(w + 0x12C, 1, 1)
            j(w + 0xF0, 1, 3000)
            j(w + 0x118, 1, 1500)

    for _r in range(rounds):
        for b in bs:
            dt = R.choice([0.0083, 0.0166, 0.0181, 0.01664999, 0.0199])
            dt = P.S(dt)
            ent = e.ru32(e.ru32(b + 0xC) + 4)
            drv = e.ru32(ent + 0xC0)
            for name, orig, port in (
                ("pre_iterate_body", None, lambda m, b=b: P.prologue(m, b, 0)),
                (
                    "rk4 4ff090",
                    lambda b=b, dt=dt: e.call(0x4FF090, eax=b, stack=[e.f(dt)]),
                    lambda m, b=b, dt=dt: P.step_car(
                        m, b, dt, e.ru32(gf + 0xC10), e.ru32(0x8D9780)
                    ),
                ),
                (
                    "rk4 state 2 (grid)",
                    lambda b=b, dt=dt: (
                        e.wu32(gf + 0xC10, 2),
                        e.wu32(0x8D9780, 0),
                        e.call(0x4FF090, eax=b, stack=[e.f(dt)]),
                    ),
                    lambda m, b=b, dt=dt: P.step_car(m, b, dt, 2, 0),
                ),
                (
                    "rk4 state 6",
                    lambda b=b, dt=dt: (
                        e.wu32(gf + 0xC10, 6),
                        e.call(0x4FF090, eax=b, stack=[e.f(dt)]),
                    ),
                    lambda m, b=b, dt=dt: P.step_car(m, b, dt, 6, 1),
                ),
                (
                    "angular damping 4fdbf0",
                    lambda b=b: e.call(0x4FDBF0, eax=b),
                    lambda m, b=b: P.angular_damping(m, b),
                ),
                (
                    "mass 500b60",
                    lambda b=b: e.call(
                        0x500B60,
                        eax=b,
                        edx=e.ru32(P.CARS + 0x31C * e.r(b, 1)[0] + 0x2C0),
                    ),
                    lambda m, b=b: P.mass_properties(
                        m, b, e.ru32(P.CARS + 0x31C * e.r(b, 1)[0] + 0x2C0)
                    ),
                ),
            ):
                e.save()
                e.hook(0x5082E0, lambda e: 0)
                e.hook(0x40A860, lambda e: 0)
                perturb(b)
                e.wf32(ent + 0xD4, R.uniform(-5, 90))
                e.w(drv + 0xFD, bytes([R.randrange(4)]))
                m = Mem(e)
                port(m)
                before = {
                    a: struct.unpack(f"<{z // 4}I", e.r(a, z))
                    for _, a, z in regions(e, b)
                }
                if orig:
                    orig()
                else:
                    [e.hook(x, lambda e: 0, pop=4) for x in (0x501E30, 0x501B50)]
                    e.call(0x4FD070, eax=0)
                compare(e, m, b, name, stat)
                miss |= {(name, x) for x in unwritten(e, m, b, before)}
                e.restore()
    if "-v" in sys.argv:
        pass
    for k, (n, bad, u, w) in stat.items():
        print(
            f"{k:26s} {n:8d} values, {bad:6d} differ, worst {u} ulp",
            dict(sorted(w.items(), key=lambda x: -x[1])[:12]),
        )
    print("written by the original only:", sorted(miss)[:60])


if __name__ == "__main__":
    main()
