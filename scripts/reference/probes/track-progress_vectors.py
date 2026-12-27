#!/usr/bin/env python3
"""Test vectors for docs/original/track-progress.md: calls the original's ai_track / trigs functions on snap_race0 (JAPBF).
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/track-progress_vectors.py [snapshot]"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(
    sys.argv[1] if len(sys.argv) > 1 else H + "/../../../artifacts/reference/snap_race0"
)
f = e.f


def g9(v):
    return " ".join("%.9g" % x for x in v)


e.save()
T = e.ru32(0x8F9E30)
N = e.ru32(T + 0x94)
arr = [e.ru32(T + o) for o in range(0, 0x40, 4)]
print(
    "track",
    hex(T),
    "n",
    N,
    "len",
    "%.9g" % e.rf32(T + 0x48),
    "1/len %.9g" % e.rf32(T + 0x4C),
    "spacing %.9g" % e.rf32(T + 0x40),
    "nf",
    e.rf32(T + 0x44),
)
print(
    "edge mod, flying start, reverse sign",
    g9(e.rf32(T + 0x84, 2)),
    e.ru32(T + 0xA4) - (1 << 32),
)
for i in (0, 1, 2, N - 1):
    print(
        "pt",
        i,
        "P",
        g9(e.rf32(arr[0] + 16 * i, 3)),
        "| side",
        g9(e.rf32(arr[1] + 16 * i, 3)),
        "| tan",
        g9(e.rf32(arr[2] + 16 * i, 3)),
        "| u w off rad cam",
        g9(e.rf32(arr[k] + 4 * i) for k in (9, 10, 11, 12, 13)),
    )
out = e.alloc(64)


def seg(u, hint=0):
    return e.call(0x5284D0, stack=[f(u), hint]).eax


def curve(fn, *a):
    e.call(fn, stack=list(a) + [out])
    return e.rf32(out, 3)


US = (0.0, 0.0005, 0.0015, 0.25, 0.5, 0.7531, 0.9985, 0.99999)
print(
    "\nu | seg | centre 5293a0 | side 529640 | forward 5296e0 | +2.5 m 529440 | racing line 5286d0 | line offset 529ae0 | line dir 529350"
)
for u in US:
    s = seg(u)
    r = e.call(0x529AE0, stack=[f(u), s]).st0
    print(
        "%g | %d | %s | %s | %s | %s | %s | %.7g | %s"
        % (
            u,
            s,
            g9(curve(0x5293A0, f(u), s)),
            g9(curve(0x529640, f(u), s)),
            g9(curve(0x5296E0, f(u), s)),
            g9(curve(0x529440, f(u), s, f(2.5))),
            g9(curve(0x5286D0, f(u), s)),
            r,
            g9(curve(0x529350, f(u), s)),
        )
    )
print("\nmetres -> track units 529d10(m, wrap)")
for m, w in ((-110, 0), (-10, 0), (-450, 0), (0.0001, 0), (-450, 1), (5000, 1)):
    print(m, w, "%.9g" % e.call(0x529D10, stack=[f(m), w]).st0)
print("\ngrid slot 5268f0")
print(*("%.9g" % e.call(0x5268F0, eax=k).st0 for k in range(6)))
# cars
S = e.call(0x4EB320).eax
c = e.call(e.ru32(0x8DCA2C + 0x68 * e.ru32(S)), eax=S, edx=0x13).eax
cars = []
while c:
    cars.append(c)
    c = e.call(e.ru32(0x8DD99C + 0x68 * e.ru32(c)), eax=c, edx=0x13).eax
print(
    "\ncar | control | place | lap | state | total | u | prev total | prev u | seg | pos | side-line | line | next trig (type, u)"
)
for c in cars:
    v = e.ru32(c + 4)
    t = e.ru32(v + 0x1FC)
    td = e.ru32(t + 4) if t else 0
    print(
        hex(c),
        e.ru32(v + 0x11C),
        e.r(v + 0x1D8, 1)[0],
        e.r(v + 0x1DA, 1)[0],
        e.ru32(v + 0x1F4),
        g9(e.rf32(v + 0x64, 4)),
        e.ru32(v + 0x10) >> 16,
        g9(e.rf32(v + 0x44, 3)),
        g9(e.rf32(v + 0x100, 2)),
        (e.ru32(td + 0x3C), e.rf32(td + 0x28), e.rf32(td + 0x1C, 3)) if t else None,
    )
c = cars[0]
v = e.ru32(c + 4)


def put(tot, u, s, x, z, y=None):
    e.wf32(v + 0x64, tot, u, tot, u)
    e.w(v + 0x12, int(s).to_bytes(2, "little"))
    e.wf32(v + 0x44, x, e.rf32(v + 0x48) if y is None else y, z)


print(
    "\nprogress update 4d2770: start(total,u,seg) car at (centre(u1) + side*off) -> total u seg; lateral 4e0350 (+100 rel line, +104 line)"
)
for tot, u, u1, off in (
    (0.0, 0.0, 0.001, 0),
    (-0.0068, 0.9932, 0.995, 2.5),
    (-0.001, 0.999, 0.0005, 0),
    (0.0005, 0.0005, 0.9995, 0),
    (1.5, 0.5, 0.5015, -4),
    (1.5, 0.5, 0.52, 0),
    (1.5, 0.5, 0.48, 0),
    (1.5, 0.5, 0.5, 30),
):
    s1 = seg(u1)
    p = curve(0x529440, f(u1), s1, f(off))
    put(tot, u, seg(u), p[0], p[2], p[1])
    e.call(0x4D2770, eax=c)
    a = (*e.rf32(v + 0x64, 2), e.ru32(v + 0x10) >> 16)
    e.call(0x4E0350, eax=c)
    print(
        "(%g %g %d) -> u1 %g off %g : pos %s => %.9g %.9g %d ; rel %.7g line %.7g"
        % (tot, u, seg(u), u1, off, g9(p), *a, *e.rf32(v + 0x100, 2))
    )
print("\ntrigger crossing 4ef940(car, t): total prevtotal u prevu t -> fired")
for a in (
    (1.0002, 0.9999, 0.0002, 0.9999, 1.0),
    (0.9999, 0.9990, 0.9999, 0.9990, 1.0),
    (1.0002, 0.9999, 0.0002, 0.9999, 0.00022689),
    (1.0003, 1.0002, 0.0003, 0.0002, 0.00022689),
    (0.51, 0.49, 0.51, 0.49, 0.5),
    (0.49, 0.51, 0.49, 0.51, 0.5),
    (0.5, 0.49, 0.5, 0.49, 0.5),
    (0.51, 0.5, 0.51, 0.5, 0.5),
):
    e.wf32(v + 0x64, a[0], a[2], a[1], a[3])
    print(*a, e.call(0x4EF940, eax=c, stack=[f(a[4])]).eax)
print("\nwrong way 52e390: heading dot forward, lateral total -> shown")
drawn = []
e.hook(0x52DF60, lambda e: drawn.append(1), pop=0x28)
for u, dot, lat in (
    (0.5, 1, 0),
    (0.5, -0.19, 0),
    (0.5, -0.21, 0),
    (0.5, -1, 0),
    (0.5, -1, 25),
    (0.5, -1, 29),
    (0.5, -1, 31),
    (0.5, -1, -31),
):
    s = seg(u)
    T1 = curve(0x5296E0, f(u), s)
    S1 = curve(0x529640, f(u), s)
    k = (1 - dot * dot) ** 0.5
    e.wf32(v + 0x64, u, u, u, u)
    e.w(v + 0x12, s.to_bytes(2, "little"))
    e.wf32(v + 0x34, *(T1[i] * dot + S1[i] * k for i in range(3)))
    e.wf32(v + 0x100, lat, 0.0)
    r = e.call(0x52E390, stack=[f(320), f(160), c, 0x8FC0C8])
    print(u, dot, lat, "width", "%.6g" % e.rf32(arr[10] + 4 * s), "->", r.eax)
