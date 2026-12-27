#!/usr/bin/env python3
"""Exact outputs of the original drivetrain functions, run on the race0 snapshot.
  ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/car-drivetrain_vectors.py [snapshot]
Importable: E() loads the snapshot, car(e, i) selects car i (sets the per-car globals like 0050c910 does)."""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

PC = 0x1E7F  # the live game: 53-bit precision, round toward zero (race-flow.md)


def E(snap=None):
    return Emu(snap or R + "/artifacts/reference/snap_race0", fpcw=PC)


def models(e):
    n = e.ru32(e.ru32(0x594AF0) + 0x10)
    o = []
    while n:
        o.append(n + 0x20)
        n = e.ru32(n + 0x10)
    return o


def name(e, a):
    return e.r(a, 20).split(b"\0")[0].decode("latin1")


def car(e, i):
    m = models(e)[i]
    ph = e.ru32(m)
    idx = e.r(ph, 1)[0]
    st = 0x8ECF88 + idx * 0x31C

    def k(o):
        return e.ru32(st + o)

    for g, v in (
        (0x8F2538, e.ru32(ph + 0xC)),
        (0x8F2534, e.r(k(0x1F0), 1)[0]),
        (0x8F253C, k(0x290)),
        (0x8F2550, k(0x2A4)),
        (0x8F2554, k(0x2A8)),
        (0x8F2540, k(0x294)),
        (0x8F254C, k(0x2A0)),
        (0x8F2548, k(0x29C)),
        (0x8F2544, k(0x298)),
        (0x8F2560, k(0x2B4)),
        (0x8F2564, k(0x2B8)),
        (0x8F256C, k(0x234)),
    ):
        e.wu32(g, v)
    e.w(0x8F2580, e.r(e.ru32(ph + 0x2C) + 0x5D0, 16))
    e.w(0x8F2590, e.r(e.ru32(ph + 0x2C), 64))
    return m, st


def dt(e, f, sub=None):
    e.wf32(0x8E3550, f)
    e.wf32(0x594A7C, f)
    e.wf32(0x5948C8, sub or f)
    e.wf32(0x5948D0, 1 / (sub or f))


F = {
    "thr": 0x30,
    "brk": 0x34,
    "hb": 0x38,
    "eng": 0x3C,
    "steer": 0x44,
    "boost5c": 0x5C,
    "pres": 0x60,
    "trpm": 0x58,
    "fuel": 0x68,
    "air": 0x6C,
    "eff": 0x70,
    "nitro": 0x74,
    "prev": 0x84,
    "tq": 0x88,
    "rpm": 0x8C,
    "crank": 0x90,
    "load": 0x98,
    "ctq": 0x9C,
    "cs": 0xA0,
    "tc": 0xA4,
    "axt": 0xA8,
    "ax": 0xAC,
    "ratio": 0xB0,
    "tg": 0xB4,
    "pw": 0x154,
}


def setm(e, m, **k):
    for n, v in k.items():
        if n in F:
            e.wf32(m + F[n], v)
        elif n == "gear":
            e.w(m + 0x11, bytes([v & 255]))


def get(e, m, *n):
    return {x: round(e.rf32(m + F[x]), 7) for x in n}


def torque(e, eng, rpm):
    return e.call(0x5118A0, eax=eng, stack=[e.f(rpm)]).st0


def engine(
    e, m, i=0
):  # 0050dbb0, 0050dd60, 0050e010 with the argument layout of 0050c910
    def p(o):
        return m + o

    v = e.ru32
    e.call(0x50DBB0, eax=m, stack=[v(p(0x8C)), p(0x6C), p(0x58), p(0x60), v(p(0x94))])
    c = e.alloc(4)
    e.wf32(c, 100.0)
    g = int.from_bytes(e.r(m + 0x11, 1), "little", signed=True)
    e.call(
        0x50DD60,
        eax=m,
        stack=[
            v(p(0x30)),
            v(p(0x8C)),
            v(p(0x6C)),
            g,
            v(p(0x3C)),
            c,
            p(0x68),
            p(0x64),
            p(0x70),
            0x8F2570,
            0x8F2580,
        ],
    )
    e.call(
        0x50E010,
        eax=m,
        edx=v(0x8F2550),
        stack=[v(p(0x70)), v(p(0x98)), p(0x88), p(0x8C)],
    )


def clutch(e, m):
    def p(o):
        return m + o

    v = e.ru32
    e.call(
        0x50E1E0,
        eax=m,
        stack=[v(p(0x3C)), p(0x88), p(0x8C), v(p(0xA4)), p(0x9C), p(0xA0), p(0x98)],
    )


def gearbox(e, m):
    def p(o):
        return m + o

    v = e.ru32
    g = int.from_bytes(e.r(m + 0x11, 1), "little", signed=True)
    e.call(
        0x50E510,
        eax=m,
        edx=p(0x9C),
        ebx=p(0xA0),
        ecx=g,
        stack=[v(p(0xB8)), v(p(0xD0)), p(0xA8), p(0xAC), p(0xA4)],
    )


if __name__ == "__main__":
    e = E(sys.argv[1] if len(sys.argv) > 1 else None)
    print("## torque(rpm) 005118a0")
    for i in range(6):
        m, st = car(e, i)
        eng = e.ru32(st + 0x2A4)
        print(
            i,
            name(e, e.ru32(st + 0x290) + 1),
            name(e, eng),
            [
                (r, round(torque(e, eng, r), 5))
                for r in (
                    0,
                    499,
                    500,
                    1250,
                    1499,
                    1500,
                    1501,
                    3333,
                    5499,
                    5501,
                    6750,
                    7000,
                    7100,
                    8000,
                    10000,
                    10400,
                )
            ],
        )
    e.save()
    print("## engine step: dt 0.0083")
    for i in (1, 2, 3):
        for s in (
            dict(
                thr=1,
                eng=1,
                rpm=4000.0,
                prev=4000.0,
                eff=0.5,
                load=200.0,
                gear=2,
                trpm=20000.0,
                pres=1.0,
                fuel=1e-5,
                crank=0.0,
            ),
            dict(
                thr=0,
                eng=1,
                rpm=5000.0,
                prev=5000.0,
                eff=0.0,
                load=50.0,
                gear=3,
                trpm=0.0,
                pres=0.0,
                fuel=0.0,
                crank=0.0,
            ),
            dict(
                thr=0.6,
                eng=1,
                rpm=6900.0,
                prev=6880.0,
                eff=0.9,
                load=200.0,
                gear=1,
                trpm=90000.0,
                pres=2.0,
                fuel=2e-5,
                crank=1.2,
            ),
            dict(
                thr=0,
                eng=0,
                rpm=700.0,
                prev=690.0,
                eff=0.2,
                load=0.0,
                gear=0,
                trpm=0.0,
                pres=0.3,
                fuel=1e-6,
                crank=0.0,
            ),
        ):
            m, st = car(e, i)
            dt(e, 0.0083)
            setm(e, m, **s)
            e.wf32(m + 0xE4, 20.0)
            e.wf32(m + 0x78, 0.0)
            setm(e, m, pw=1.0)
            engine(e, m)
            print(
                i,
                name(e, e.ru32(st + 0x2A4)),
                s,
                "->",
                get(
                    e, m, "air", "trpm", "pres", "boost5c", "fuel", "eff", "crank", "tq"
                ),
                "backfire",
                e.ru32(st + 0x2E0),
            )
            e.restore()
    print("## clutch step 0050e1e0")
    for i in (1, 3):
        for s in (
            dict(
                eng=1,
                gear=1,
                eff=1.0,
                tq=500.0,
                rpm=4000.0,
                cs=3000.0,
                tc=400.0,
                ax=600.0,
                ratio=9.0,
                load=0.0,
            ),
            dict(
                eng=0.05,
                gear=1,
                eff=1.0,
                tq=500.0,
                rpm=5200.0,
                cs=3000.0,
                tc=400.0,
                ax=100.0,
                ratio=9.0,
                load=0.0,
            ),
            dict(
                eng=0.5,
                gear=3,
                eff=0.3,
                tq=300.0,
                rpm=6000.0,
                cs=3000.0,
                tc=900.0,
                ax=900.0,
                ratio=5.0,
                load=0.0,
            ),
            dict(
                eng=1,
                gear=0,
                eff=0.4,
                tq=100.0,
                rpm=1500.0,
                cs=3000.0,
                tc=50.0,
                ax=900.0,
                ratio=2.0,
                load=0.0,
            ),
        ):
            m, st = car(e, i)
            dt(e, 0.0083)
            setm(e, m, **s)
            clutch(e, m)
            print(i, s, "->", get(e, m, "eng", "rpm", "ctq", "load"))
            e.restore()
    print("## gearbox 0050e510")
    for i in (0, 1, 2, 3):
        for s in (
            dict(eng=1, gear=1, ctq=500.0, cs=3000.0, ax=600.0, tg=1.0, steer=0.0),
            dict(eng=0.5, gear=2, ctq=250.0, cs=3000.0, ax=600.0, tg=0.1),
            dict(eng=1, gear=2, ctq=400.0, cs=3000.0, ax=820.0, tg=1.0),
            dict(eng=1, gear=3, ctq=400.0, cs=2500.0, ax=350.0, tg=1.0),
            dict(eng=0, gear=0, ctq=0.0, cs=1500.0, ax=0.0, tg=0.5),
        ):
            m, st = car(e, i)
            dt(e, 0.0083)
            e.wu32(m + 4, 1)
            setm(e, m, **s)
            e.wf32(m + 0xD0, 300.0)
            e.wf32(m + 0xB8, 0.0)
            gearbox(e, m)
            print(
                i,
                s,
                "->",
                get(e, m, "axt", "cs", "tc", "ratio", "tg"),
                "flags",
                hex(e.ru32(m + 4)),
            )
            e.restore()
    print("## pedal ramps 0050d530 (flags = input word; accelerator/brake targets 1.0)")
    for i, fl, s in (
        (1, 8, dict(a14=1.0, a20=0.2)),
        (2, 8, dict(a14=1.0, a20=0.95)),
        (1, 0x10, dict(a18=1.0, a24=0.1)),
        (2, 0x20, dict()),
        (2, 0x40, dict()),
        (2, 0x80, dict()),
        (2, 0x100, dict()),
        (0, 0x18, dict(a14=0.5, a18=0.7, a1c=-0.4)),
    ):
        m, st = car(e, i)
        dt(e, 0.0083)
        w = e.alloc(4)
        e.wu32(w, fl)
        for o in (0x14, 0x18, 0x1C, 0x20, 0x24, 0x28, 0x2C, 0x30, 0x34, 0x38):
            e.wf32(m + o, 0.0)
        for k_, v in s.items():
            e.wf32(m + int(k_[1:], 16), v)
        setm(e, m, gear=2, eng=0.5)
        e.wf32(m + 0xE4, 20.0)
        v = e.ru32(m)
        e.wf32(e.ru32(v + 0x2C) + 0x5D0, 0.0, 0.0, 0.0)
        e.wu32(e.ru32(0x595260) + 0xC, 0)
        ent = e.ru32(e.ru32(v + 0xC) + 4)
        sv = e.ru32(ent + 0x11C)
        e.wu32(
            ent + 0x11C, 4
        )  # type 4: neither AI (1/2), remote (3) nor local human (5): skips FX callbacks
        e.call(
            0x50D530,
            eax=m,
            edx=w,
            ebx=m + 0x30,
            ecx=m + 0x3C,
            stack=[m + 0x11, m + 0x34, m + 0x38, m + 0x44],
        )
        print(
            i,
            hex(fl),
            s,
            "->",
            {
                k: round(e.rf32(m + o), 6)
                for k, o in (
                    ("accel", 0x20),
                    ("brakeramp", 0x24),
                    ("throttle", 0x30),
                    ("brake", 0x34),
                    ("handbrake", 0x38),
                    ("clutch", 0x3C),
                )
            },
            "gear",
            int.from_bytes(e.r(m + 0x11, 1), "little", signed=True),
        )
        e.restore()
    print("## torque split 0050fb40: axle torque 1000, wheel rpm FL FR RL RR")
    for i in range(6):
        for ws, nit in (
            ((500.0, 500.0, 500.0, 500.0), 0.0),
            ((500.0, 520.0, 480.0, 510.0), 0.0),
            ((500.0, 900.0, 100.0, 510.0), 2.0),
        ):
            m, st = car(e, i)
            ph = e.ru32(m)
            W = [e.ru32(e.ru32(ph + 0x9C) + 0x100 + 0x10C * k) for k in range(4)]
            for w, r in zip(W, ws, strict=False):
                e.wf32(w + 0xC4, r)
            setm(e, m, axt=1000.0, nitro=nit, steer=0.3)
            o = e.alloc(16)
            e.call(0x50FB40, eax=m, edx=m + 0xA8, ebx=o)
            g = e.ru32(st + 0x2A8)
            print(
                i,
                name(e, g),
                "drive",
                e.ru32(g + 0x2C),
                "diff",
                e.ru32(g + 0x28),
                ws,
                "nitro",
                nit,
                "->",
                [round(x, 4) for x in e.rf32(o, 4)],
            )
            e.restore()
    print(
        "## brakes 0050fed0 / wheel step 00510270 (sub-dt 0.0083, all wheels grounded, tyre reaction wheel+0x98 = -100)"
    )
    for i in (0, 1, 3):
        for b, h, ws in (
            (1.0, 0.0, (600.0, 600.0, 600.0, 600.0)),
            (0.5, 0.0, (600.0, 600.0, 1.0, -1.0)),
            (0.0, 1.0, (600.0, 600.0, 600.0, 600.0)),
        ):
            m, st = car(e, i)
            dt(e, 0.0083)
            ph = e.ru32(m)
            B = e.ru32(ph + 0x9C)
            W = [e.ru32(B + 0x100 + 0x10C * k) for k in range(4)]
            for k, w in enumerate(W):
                e.wf32(w + 0xC4, ws[k])
                e.wf32(w + 0x98, -100.0)
                e.w(B + 0xFC + 0x10C * k, b"\1")
            e.wf32(m + 0xD4, 50.0, 50.0, 200.0, 200.0)
            setm(e, m, steer=0.2, gear=2, eng=1.0, ratio=9.0, rpm=5000.0, prev=4990.0)
            e.call(0x50FED0, eax=m, stack=[e.f(b), e.f(h), m + 0xBC, m + 0xB8])
            bt = e.rf32(m + 0xBC, 4)
            e.hook(0x4FE350, lambda e: None, pop=12)
            e.call(
                0x510270,
                eax=m,
                edx=m + 0xD4,
                ebx=m + 0xAC,
                ecx=m + 0xBC,
                stack=[m + 0xD0],
            )
            e.hooks.pop(0x4FE350)
            print(
                i,
                "brake",
                b,
                "hb",
                h,
                ws,
                "T",
                [round(x, 3) for x in bt],
                "-> rpm",
                [round(e.rf32(w + 0xC4), 4) for w in W],
                "axle",
                round(e.rf32(m + 0xAC), 4),
                "roll",
                round(e.rf32(m + 0xD0), 4),
                "ve4",
                round(e.rf32(m + 0xE4), 5),
            )
            e.restore()
    print(
        "## shift decision 00511650 on the flat (rpm, gear) -> 0x80 up, 0x100 down, 1 hold; shift points found by bisection"
    )
    for i in range(6):
        m, st = car(e, i)
        e.wf32(0x8F25B4, 0.0)
        setm(e, m, eng=1.0)
        g = e.ru32(st + 0x294)
        n = e.r(g + 0x14, 1)[0] - 2
        out = []

        def d(r, k, m=m):
            return e.call(0x511650, eax=m, stack=[e.f(r), k]).eax & 0xFFFF

        for k in range(1, n + 1):
            xs = [r for r in range(0, 11001, 10)]
            v = [d(r, k) for r in xs]
            up = next(
                (r for r, q in zip(xs, v, strict=False) if q == 0x80 and r > 500), None
            )
            dn = max(
                (r for r, q in zip(xs, v, strict=False) if q == 0x100), default=None
            )
            out.append((k, "down<=%s" % dn, "up>=%s" % up))
        print(i, name(e, e.ru32(st + 0x290) + 1), out)
    m, st = car(e, 1)
    setm(e, m, eng=1.0)
    print(
        "slope: fwd.y .1 ->",
        [
            (r, hex(e.call(0x511650, eax=m, stack=[e.f(float(r)), 2]).eax & 0xFFFF))
            for r in (6000, 6200, 6400, 6600, 6700)
        ]
        if not e.wf32(0x8F25B4, 0.1)
        else 0,
    )
    e.restore()
    print("## respawn 0050c270 forward speed -> gear, rpm, ratio, axle rpm")
    for i in (1, 3):
        for v in (0.0, 5.0, 15.0, 30.0, 50.0, 70.0, -5.0):
            m, st = car(e, i)
            f = e.rf32(e.ru32(e.ru32(m) + 0x2C) + 0x20, 4)
            p = e.alloc(16)
            e.wf32(p, *(x * v for x in f))
            e.call(0x50C270, eax=m, edx=p)
            print(
                i,
                v,
                "->",
                int.from_bytes(e.r(m + 0x11, 1), "little", signed=True),
                get(e, m, "rpm", "cs", "ratio", "ax"),
            )
            e.restore()
