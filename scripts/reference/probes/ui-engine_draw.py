#!/usr/bin/env python3
"""What the original UI engine draws for one object: rectangles, quads, clip rectangles and text pens, from the original code
under emu.py (control word 0x1e7f, as in the game) on artifacts/reference/snap_race0. Used by docs/original/ui-engine.md 13.8-13.10.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-engine_draw.py"""

import os
import sys
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn import UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EIP

H = os.path.dirname(os.path.abspath(__file__))

e = Emu(H + "/../../../artifacts/reference/snap_race0", fpcw=0x1E7F)


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def F(a, n=1):
    return struct.unpack(f"<{n}f", e.r(a, 4 * n))


def W(a, f, *v):
    e.u.mem_write(a, struct.pack("<" + f, *v))


TPL = {3: 0x8B84FC, 1: 0x8B84F4, 4: 0x8B84F8}
NAME = {1: "AREA", 3: "BUTTON", 4: "GRAPHIC"}


def obj(t):
    o = e.alloc(32)
    d = e.alloc(0x1C0)
    T = u(TPL[t])
    e.u.mem_write(d, e.r(u(T + 4), 0x1A4 if t != 4 else 0x150))
    e.u.mem_write(d + 0x90, bytes(20))
    W(o, "II", t, d)
    W(d + 0xB8, "I", 0)
    return o, d


out = []


def rect(e):
    sp = e.reg("esp")

    def s(n):
        return e.reg(n) - (1 << 32 if e.reg(n) >> 31 else 0)

    out.append(("rect", s("eax"), s("edx"), s("ebx"), s("ecx"), hex(u(sp + 4))))


def quad(e):
    sp = e.reg("esp")
    out.append(
        ("quad", *F(sp + 4, 4), "tint", hex(u(sp + 24)), "clip", *F(0x73A470, 4))
    )


def size(e):
    W(e.reg("edx"), "I", 64)
    W(e.reg("ebx"), "I", 32)  # natural texture size 64x32


e.hook(0x418470, rect, 4)
e.hook(0x48F720, quad, 24)
e.hook(0x423740, lambda e: 1)
e.hook(0x4235E0, size)


def case(t, box, parent=(0, 0, 640, 480), tex=0, stretch=0, fx=0, fy=0, offs=(0, 0)):
    out.clear()
    W(0x73A470, "4f", 0, 0, 640, 480)
    W(0x8CBA50, "4f", 480, 0, 640, 0)
    r, rd = obj(1)
    p, pd = obj(1)
    o, d = obj(t)
    W(d + 0x94, "I", p)
    W(pd + 0x98, "I", o)
    W(pd + 0x94, "I", r)
    W(rd + 0x98, "I", p)
    for D, b, q in ((pd, parent, (0, 0, 640, 480)), (d, box, parent)):
        W(D + 0x10, "4f", *((b[0] - q[0]) / q[2],) * 2, *((b[1] - q[1]) / q[3],) * 2)
        W(D + 0x20, "4f", *(b[2] / q[2], b[3] / q[3]) * 2)
    for D in (pd, rd):
        W(D + 0xA4, "I", u(D + 0xA4) | 0x40)
    if tex:
        if t == 4:
            W(d + 0x124, "I", 1 << 4 | stretch << 1 | fx << 2 | fy << 3)
            W(d + 0x128, "I", 0x1234)
            W(d + 0x11C, "2f", *offs)
        else:
            W(d + 0x13C, "I", 1 << 5 | stretch << 2 | fx << 3 | fy << 4)
            W(d + 0x164, "I", 0x1234)
            W(d + 0x124, "2f", *offs)
    if t == 4:
        W(d + 0x138, "II", 0xFF102030, 0xFF102030)
    else:
        W(d + 0x174, "II", 0xFF102030, 0xFF102030)
    e.call(0x489FB0, eax=p)
    return " ".join(str(x) for row in out for x in row) or "(nothing)"


print("# fills: type, box x y w h, parent -> rectangle x0 y0 x1 y1 colour")
for t in (1, 3):
    for box, par in (
        ((80, 60, 40, 30), (0, 0, 640, 480)),
        ((80.5, 60, 40, 30), (0, 0, 640, 480)),
        ((80, 60.5, 40, 30), (0, 0, 640, 480)),
        ((80.5, 60.5, 40, 30), (0, 0, 640, 480)),
        ((324.84375, 183.515625, 640, 28.828125), (0, 0, 640, 480)),
        ((80, 60, 40, 30), (40, 30, 60, 120)),
        ((80, 60, 2, 30), (0, 0, 640, 480)),
        ((80, 60, 40, 2), (0, 0, 640, 480)),
    ):
        print(NAME[t], *box, "|", *par, "->", case(t, box, par), sep=" ")
print(
    "# textures, natural size 64x32, box 80 60 40 30 -> quad x0 y0 x1 y1 (x0 > x1 = mirrored), clip rectangle in force"
)
for t in (1, 4, 3):
    for k in (
        dict(stretch=1),
        dict(stretch=1, offs=(0.5, 0.5)),
        {},
        dict(offs=(0.5, 0.25)),
        dict(fx=1),
        dict(fy=1),
        dict(fx=1, offs=(0.5, 0)),
    ):
        print(NAME[t], k, "->", case(t, (80, 60, 40, 30), tex=1, **k))
# text: 40e960(string, pen x, pen y, ...) replaced by a logger that pops its 9 arguments and returns 999
log = []
a = e.alloc(16)
W(a, "f", 999.0)
stub = e.alloc(16)
e.u.mem_write(stub, b"\xd9\x05" + struct.pack("<I", a) + b"\xc2\x24\x00")


def code(uc, ad, n, _):
    if ad != 0x40E960:
        return
    s = e.reg("eax")
    t = b""
    while e.r(s + len(t), 2) != b"\0\0":
        t += e.r(s + len(t), 2)
    log.append((t.decode("utf-16le"), *F(e.reg("esp") + 4, 2)))
    uc.reg_write(UC_X86_REG_EIP, stub)


e.u.hook_add(UC_HOOK_CODE, code, begin=0x40E960, end=0x40E961)


def text(s, box, just=1, wrap=0, jo=(0, 0), tab=0.1):
    log.clear()
    o, d = obj(3)
    w, h = box[2] - box[0], box[3] - box[1]
    W(d, "4f", box[0], box[1], w, h)
    p = e.alloc(2 * len(s) + 4)
    e.u.mem_write(p, s.encode("utf-16le") + b"\0\0")
    W(d + 0x15C, "I", p)
    W(d + 0x134, "f", tab)
    W(d + 0x12C, "2f", *jo)
    W(d + 0x13C, "I", just << 11 | wrap << 15)
    W(d + 0x20, "4f", *(w / 640, h / 480) * 2)
    e.call(0x48E840, eax=o, stack=[e.f(x) for x in box])
    return [(t, round(x, 3), round(y, 3)) for t, x, y in log]


print("# tab columns: text, box, tab stop -> (column, pen x, pen y)")
for box, tab in (((110, 50, 310, 90), 0.25), ((100, 50, 300, 90), 0.25)):
    print(repr("A\tB\tC"), box, tab, text("A\tB\tC", box, tab=tab))
print("# WORD_WRAP 1, font 0, box (100,50)-(180,150), JUSTIFY_OFFSET .05 .1")
for j in range(9):
    print(
        j, text("one two three four five six", (100, 50, 180, 150), j, 1, (0.05, 0.1))
    )
