#!/usr/bin/env python3
"""Turntable matrices, light direction, class/location tables, ROPT jump tables from the original code/snapshot.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-race-setup_vectors.py [snapshot]"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn.x86_const import (
    UC_X86_REG_EBP,
    UC_X86_REG_ESI,
    UC_X86_REG_ESP,
    UC_X86_REG_FPCW,
    UC_X86_REG_FPTAG,
)

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(
    sys.argv[1]
    if len(sys.argv) > 1
    else H + "/../../../artifacts/reference/snap_race0",
    fpcw=0x1E7F,
)
f = e.f
m = e.alloc(64)


def ypr(*a):
    e.call(0x42A410, eax=m, stack=[f(x) for x in a])
    return [round(x, 7) for x in e.rf32(m, 16)]


print("object rot 8.8", ypr(8.8, 0, 0, 0.75, -0.58, -2.2))
print(
    "camera",
    ypr(0, struct.unpack("<f", struct.pack("<I", 0xBD9B2165))[0], 0, 0, 0, -8.0),
)
print("ypr .3 .2 .1", ypr(0.3, 0.2, 0.1, 1, 2, 3))
r = e.alloc(512)


def neg(h):
    return struct.unpack("<f", struct.pack("<I", h))[0]


e.call(
    0x436180,
    eax=r,
    edx=0xFFC0C0C0,
    stack=[f(1.0), f(neg(0xBF060A92)), f(neg(0xBFBDE44E))],
)
print("light dir", e.rf32(r + 0x6C, 3), "colour", e.rf32(r + 0x8C, 4))
e.call(0x436070, eax=r, edx=0xFF80808C, stack=[f(1.0)])
print("ambient", e.rf32(r + 0x5C, 4))
print("class table (text, model lod?, default location, mask, x):")
base = 0x798275B8
for c in range(8):
    print(c, [hex(x) for x in e.ru32(base + 20 * c, 5)])
print("white 5b1ccc", hex(e.ru32(0x5B1CCC)), "5b1cf4", hex(e.ru32(0x5B1CF4)))
print(
    "livery enum/loc text",
    e.ru32(0x590EB0, 7),
    "field init",
    e.ru32(0x8DA89C),
    "laps/opps",
    e.ru32(0x8DA898),
    e.ru32(0x8DA8A8),
    "track sel",
    hex(e.ru32(0x591FE0)),
)
for a, n in ((0x4C2B18, 6), (0x4C2B30, 11), (0x4C2B5C, 11), (0x4C2F30, 6)):
    print(hex(a), [hex(x) for x in e.ru32(a, n)])
print(
    "ROPT ids",
    [e.r(p, 32).decode("utf-16le").split("\0")[0] for p in e.ru32(0x591F44, 5)],
)
gf = e.ru32(0x5917B4)
print("car sel", [hex(x) for x in e.ru32(gf + 0xC24, 4)], "liv", e.ru32(gf + 0xC08, 3))
# rating bar: run the original instructions 4ab3d1..4ab404 with the value at [ebp-0x18], result f32 at [ebp-0x1c]

for cw in (0x1E7F, 0x027F, 0x007F):
    out = []
    for v in (0.2, 0.3, 0.4, 0.45, 0.5, 0.6, 0.65, 0.7, 0.75, 0.8, 0.9, 1.0, 7.0, 10.0):
        b = e.alloc(256) + 128
        e.wf32(b - 0x18, v)
        s = e.alloc(16)
        e.u.reg_write(UC_X86_REG_EBP, b)
        e.u.reg_write(UC_X86_REG_ESP, e.sp)
        e.u.reg_write(UC_X86_REG_ESI, 0x8DA1E0)
        e.u.reg_write(UC_X86_REG_FPCW, cw)
        e.u.reg_write(UC_X86_REG_FPTAG, 0xFFFF)
        e.u.emu_start(0x4AB3D4, 0x4AB404)
        out.append((v, e.rf32(b - 0x1C) * 8))
    print("bar segments, control word", hex(cw), out)
