#!/usr/bin/env python3
"""Test vectors for docs/original/ui-engine.md, computed by the original code under emu.py on artifacts/reference/snap_race0.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-engine_vectors.py"""

import os
import sys
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)


def u32(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def obj(t=3, **f):
    o = e.alloc(32)
    d = e.alloc(0x1C0)
    tpl = u32({3: 0x8B84FC, 1: 0x8B84F4, 4: 0x8B84F8, 5: 0x8B84F0, 6: 0x8B8500}[t])
    e.u.mem_write(d, e.r(u32(tpl + 4), 0x1A4 if t != 4 else 0x150))
    e.u.mem_write(d + 0x90, bytes(20))
    e.u.mem_write(o, struct.pack("<II", t, d))
    e.u.mem_write(d + 0xB8, bytes(4))
    return o, d


def wf(a, *v):
    e.u.mem_write(a, struct.pack(f"<{len(v)}f", *v))


def wb(a, *v):
    e.u.mem_write(a, bytes(v))


def rf(a, n=1):
    return struct.unpack(f"<{n}f", e.r(a, 4 * n))


F = e.f
print("# number snapping FUN_0042ad40(value*, step 1/4096)")
for v in (
    0.948437,
    0.06,
    0.856,
    0.166667,
    0.045352,
    -0.3,
    0.0001,
    0.00012207,
    0.00012208,
    0.0001220703125,
    0.0003662109375,
    -0.0001220703125,
    -0.0003662109375,
    0.00036621,
    0.681250,
    1.0,
):
    p = e.alloc(16)
    wf(p, v)
    e.call(0x42AD40, eax=p, stack=[0x39800000])
    print(f"{v}\t{rf(p)[0]!r}")
print("# channel t FUN_00482310 (offset, length, elapsed) -> t")
for off, ln, el in (
    (0, 0.166667, 0),
    (0, 0.166667, 0.1),
    (0, 0.166667, 0.2),
    (0.1, 0.5, 0.05),
    (0.1, 0.5, 0.35),
    (0, 0, 1),
    (0, 0.2666667, 0.1333),
):
    o, d = obj()
    wf(d + 0xDC, off)
    wf(d + 0xEC, ln)
    wf(d + 0xCC, el)
    print(off, ln, el, repr(e.call(0x482310, eax=o).st0), sep="\t")
print(
    "# current colour FUN_00482f10 (start rgba, end rgba, t) -> rgba   [colour channel active]"
)
for s, n, t in (
    ((255, 255, 0, 0), (255, 255, 0, 76), 0.5),
    ((206, 206, 206, 0), (206, 206, 206, 255), 0.3),
    ((255, 0, 10, 255), (0, 255, 200, 0), 0.25),
    ((0, 0, 0, 255), (255, 255, 255, 1), 0.999),
):
    o, d = obj(1)
    wb(d + 0x178, s[2], s[1], s[0], s[3])
    wb(d + 0x174, n[2], n[1], n[0], n[3])
    wb(d + 0xA9, 1)
    wf(d + 0xC0, t)
    c = e.call(0x482F10, eax=o).eax
    print(s, n, t, (c >> 16 & 255, c >> 8 & 255, c & 255, c >> 24), sep="\t")
print("# x FUN_00487330 of a child: parent x=100 w=400; start .2 end .7")
for act, t in ((1, 0), (1, 0.5), (1, 1), (0, 0.5)):
    p, pd = obj(1)
    wf(pd, 100)
    wf(pd + 8, 400)
    wb(pd + 0xAA, 0)
    wf(pd + 0x14, 100 / 640)
    o, d = obj(3)
    e.u.mem_write(d + 0x94, struct.pack("<I", p))
    wf(d + 0x10, 0.7, 0.2)
    wb(d + 0xAA, act)
    wf(d + 0xC4, t)
    print(act, t, repr(e.call(0x487330, eax=o).st0), sep="\t")
print(
    "# text anchor FUN_0048eb80: box (100,50)-(300,90), text width 60, line height 17, offsets jx=.1 jy=.2, obj w=200 h=40, scale 1"
)
print("justify\tpen x\tpen y\torigin x\torigin y")


def ret_float(addr, v, pop):
    a = e.alloc(16)
    wf(a, v)
    c = e.alloc(16)
    e.u.mem_write(
        c,
        b"\xd9\x05"
        + struct.pack("<I", a)
        + (b"\xc2" + struct.pack("<H", pop) if pop else b"\xc3"),
    )
    e.hooks.pop(addr, None)
    e.u.mem_write(addr, b"\xe9" + struct.pack("<I", (c - addr - 5) & 0xFFFFFFFF))


ret_float(0x40E5E0, 60.0, 4)
ret_float(0x420CA0, 17.0, 0)
for j in range(9):
    o, d = obj(3)
    wf(d, 100, 50, 200, 40)
    wf(d + 0x12C, 0.1, 0.2)
    a = [e.alloc(16) for _ in range(4)]
    try:
        r = e.call(
            0x48EB80,
            eax=o,
            edx=a[0],
            ebx=a[1],
            ecx=0,
            stack=[F(100), F(50), F(300), F(90), 0, j, F(0.0), a[2], a[3], F(1.0)],
        )
        print(j, *[round(rf(x)[0], 4) for x in a], sep="\t")
    except Exception as x:
        print(j, "ERR", x, getattr(e, "err", ""))
print(
    "# key repeat FUN_004a59a0 at dt 1/60: seconds after the press at which a held direction fires"
)
wf(0x5879F4, 1 / 60)
ev = e.alloc(32)
e.u.mem_write(ev, struct.pack("<II", 0, 1))
T = []
for i in range(240):
    if i == 1:
        e.u.mem_write(ev + 4, struct.pack("<I", 0))
    if e.call(0x4A59A0, eax=ev, edx=0).eax:
        T.append(round(i / 60, 3))
print(T)
