#!/usr/bin/env python3
"""Input shaping test vectors from the original code on a race snapshot (emu venv python).
usage: input-controls_vectors.py [SNAPSHOT]      prints key / pad / wheel steering, pedals, combined axis, rumble player, force feedback"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(
    sys.argv[1]
    if len(sys.argv) > 1
    else H + "/../../../artifacts/reference/snap_race0",
    fpcw=0xE7F,
)


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def fl(a):
    return struct.unpack("<f", e.r(a, 4))[0]


def w32(a, v):
    return e.u.mem_write(a, struct.pack("<I", v & 0xFFFFFFFF))


def wf(a, v):
    return e.u.mem_write(a, struct.pack("<f", v))


race = u(0x592278)
car = u(u(race + 4) + 0x1B4)
body = u(car + 4)
M = u(body + 0xC0)
who = struct.unpack("b", e.r(u(M), 1))[0]
ST = 0x8ECF88 + who * 0x31C


def ctrl():
    c = u(ST + 0x298)
    return e.r(c, 20).split(b"\0")[0].decode()


if __name__ == "__main__":
    print(
        "MODEL %#x car index %d control record %s; control %d auto %d; input word %#x"
        % (M, who, ctrl(), u(body + 0x11C), u(0x8D9A40 + 0x1DC * u(0x8D9830)), u(M + 4))
    )
    ev = e.alloc(0x1C)
    recs = {}
    c = u(ST + 0x298)
    lst = u(0x594CBC)

    def shape(fn, v):
        e.save()
        wf(ev + 0x14, v)
        wf(M + 0x44, 0.0)
        e.call(fn, eax=M, edx=ev)
        r = fl(M + 0x44)
        e.restore()
        return r

    e.save()
    print("left/right(key value v): v -> 0x4976c0, 0x4977c0")
    for v in (0, 0.02, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95, 1):
        print("  %-5g %.9g %.9g" % (v, shape(0x4976C0, v), shape(0x4977C0, v)))
    print("axis v (0..1): v -> pad 0x497440, wheel 0x497590")
    for v in (
        0,
        0.05,
        0.1,
        0.25,
        0.4,
        0.44,
        0.45,
        0.46,
        0.5,
        0.52,
        0.545,
        0.55,
        0.56,
        0.6,
        0.7,
        0.8,
        0.9,
        0.95,
        1,
    ):
        print("  %-5g %.9g %.9g" % (v, shape(0x497440, v), shape(0x497590, v)))
    print(
        "pedal value v -> accT 0x496fc0, brkT 0x497060; combined axis x -> 0x496ec0(x), 0x496f40(x)"
    )
    out = e.alloc(4)
    for v in (
        0,
        0.04,
        0.05,
        0.06,
        0.1,
        0.125,
        0.15,
        0.19,
        0.2,
        0.21,
        0.3,
        0.5,
        0.9,
        0.95,
        1,
    ):
        e.save()
        wf(ev + 0x14, v)
        e.call(0x496FC0, eax=M, edx=ev)
        e.call(0x497060, eax=M, edx=ev)
        a, b = fl(M + 0x14), fl(M + 0x18)
        r = []
        for f in (0x496EC0, 0x496F40):
            e.call(f, eax=M, stack=[e.f(v), out])
            r.append(fl(out))
        e.restore()
        print("  %-6g %.9g %.9g | %.9g %.9g" % (v, a, b, *r))
    print("combined axis handler 0x496c80, event value v -> MODEL+1c")
    for v in (0, 0.25, 0.39, 0.4, 0.5, 0.6, 0.61, 0.62, 0.75, 0.95, 1):
        e.save()
        w32(ev, 0)
        wf(ev + 0x14, v)
        w32(body + 0x11C, 5)
        wf(M + 0x1C, 0.123)
        e.call(0x496C80, eax=ev)
        print("  %-5g %.9g" % (v, fl(M + 0x1C)))
        e.restore()
    # rumble player: effect list of the exe, dt steps
    print("rumble effects (id total [motor delay strength duration]) at 0x8d8c74")
    for i in range(1, 11):
        b = 0x8D8C74 + i * 0xF4
        n = u(b + 0x44)
        print(
            "  %2d id %d total %.4g" % (i, u(b), fl(b + 0x50)),
            [
                (
                    u(b + 0x54 + 16 * k),
                    *("%.4g" % fl(b + 0x58 + 16 * k + 4 * j) for j in range(3)),
                )
                for k in range(n)
            ],
        )

    # rumble player: play one effect (0x497db0 player, id, loop) and step 0x497ed0 with its outside calls stubbed; output 0x8d8c68[player] is the motor strength
    def play(ids, dt, n, scale=1.0):
        e.save()
        e.call(0x497A50)
        w32(0x8D8C20, 1)
        sess = u(0x592278)
        w32(u(sess + 4) + 0x50, 0)
        wf(0x5879F4, dt)
        w32(0x8D9AC8 + 0x1DC * u(0x8D9830), 1)
        for h in (0x498010, 0x4984C0):
            e.hook(h, lambda e: None)
        e.hook(0x49C660, lambda e: 3)
        e.hook(0x524680, lambda e: 1)
        o = []
        for i in range(n):
            for t, k, loop in ids:
                if t == i:
                    r = e.call(0x497DB0, eax=0, edx=k, ebx=loop)
                    if loop and r.eax:
                        wf(r.eax + 0x10, scale)
            e.call(0x497ED0)
            o.append(fl(0x8D8C68))
        for h in (0x498010, 0x4984C0, 0x49C660, 0x524680):
            del e.hooks[h]
        e.restore()
        return " ".join("%.4g" % x for x in o)

    print(
        "rumble strength per frame, dt 1/60: MCOLLIDE once          ",
        play([(0, 2, 0)], 1 / 60, 33),
    )
    print(
        "  SRUMBLE loop, scale 0.6                                  ",
        play([(0, 4, 1)], 1 / 60, 24, 0.6),
    )
    print(
        "  SKID loop + GEAR_CHANGE at frame 3, dt 1/60              ",
        play([(0, 9, 1), (3, 7, 0)], 1 / 60, 14),
    )
    print(
        "  SCOLLIDE at frame 0, HCOLLIDE at 2 (max rule), dt 0.1    ",
        play([(0, 1, 0), (2, 3, 0)], 0.1, 12),
    )
    print(
        "  HIGH_RPM loop scale 0.3 with SKID loop (started later)   ",
        play([(0, 8, 1), (2, 9, 1)], 1 / 60, 8, 0.3),
    )
    print(
        "  same effect twice: second start ignored until it ends    ",
        play([(0, 1, 0), (2, 1, 0)], 0.1, 9),
    )
    # force feedback accumulator of the car: 0x513320(MODEL; left, right, kind)
    print("force accumulator MODEL+100 after 0x513320(l, r):", end=" ")
    e.save()
    wf(M + 0x100, 0)
    for left, r in ((0.2, -0.5), (0.4, 0.1), (-0.9, -0.2), (1.5, 0), (0.3, 0.3)):
        e.call(0x513320, eax=M, stack=[e.f(left), e.f(r), 4])
        print("(%g,%g) -> %.6g" % (left, r, fl(M + 0x100)), end="; ")
    e.restore()
    print()
    # whole force function with the wheel records as they are in the snapshot and a few overrides
    s8, W = u(u(M) + 0x9C), []
    for i in range(4):
        W.append(u(s8 + i * 0x10C + 0x100))

    def ff(**k):
        e.save()
        wf(M + 0x100, 0)
        w32(M + 0x90, 0)
        for i in range(4):
            wf(W[i] + 0xEC, k.get("dy", 0))
            wf(W[i] + 0xE4, k.get("lat", 0))
            wf(W[i] + 0xDC, k.get("cs", 1))
            wf(W[i] + 0xD8, k.get("slip", 0))
            wf(W[i] + 0xC8, k.get("bend", 0))
            wf(s8 + i * 0x10C + 0xF0, k.get("v", 0))
            e.u.mem_write(s8 + i * 0x10C + 0xFC, bytes([k.get("gnd", 1)]))
        for i in (0, 1):
            e.u.mem_write(s8 + i * 0x10C + 0x106, bytes([k.get("s%d" % i, 0)]))
        wf(M + 0xE4, k.get("ve4", 20))
        wf(ST + 0x234, k.get("speed", 20))
        e.u.mem_write(M + 0x11, bytes([k.get("gear", 2)]))
        wf(M + 0x8C, k.get("rpm", 3000))
        wf(M + 0x90, k.get("crank", 0))
        wf(body + 0x100, k.get("off", 0))
        calls = []

        def h(e_):
            sp = e_.reg("esp")
            calls.append((u(sp + 12), fl(sp + 4), fl(sp + 8)))

        e.hook(0x513320, h, pop=12)
        e.call(0x512D80, eax=M)
        del e.hooks[0x513320]
        e.restore()
        return " ".join("k%d(%.5g,%.5g)" % c for c in calls)

    for k in (
        dict(lat=0.4),
        dict(lat=0.4, cs=-1),
        dict(slip=80, bend=0.1),
        dict(gear=0, crank=1.0, rpm=3000),
        dict(dy=0.02, v=0),
        dict(dy=0.02, v=0.01),
        dict(dy=0.004, v=0),
        dict(s0=3, s1=0),
        dict(ve4=0.5, lat=0.4),
    ):
        print("force", k, "->", ff(**k))
    print(
        "T for kind 3 threshold",
        fl(0x5948C8),
        "max rpm",
        fl(u(ST + 0x2A4) + 0x30),
        "surface +c,+9:",
        [
            (
                i,
                round(fl(0x8F9574 + i * 0x24 + 12), 4),
                e.r(0x8F9574 + i * 0x24 + 9, 1)[0],
                u(0x8F9574 + i * 0x24),
            )
            for i in range(24)
        ],
    )
