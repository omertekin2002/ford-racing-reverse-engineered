#!/usr/bin/env python3
"""Run the ORIGINAL HUD draw (0x52bcd0) on a race snapshot in the emulator and list every 2D primitive it issues:
picture quads, text, rectangles, polylines, clip changes.   venv python hud_draw.py [SNAPSHOT]
Import: H = Hud(snap); H.e.wf32(...); for p in H.draw(): ..."""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.dirname(os.path.abspath(__file__))

SNAP = R + "/../../../artifacts/reference/snap_race0"


def pics():
    """struct address -> picture name, from the loader 0x52afc1 (address EAX, name EDX, list EBX for 0x52c490)."""
    P = {0x8FBC20 + 28 * i: str(i) for i in range(10)}
    P.update({0x8FBD38 + 28 * i: "start%d" % i for i in range(4)})
    P.update(
        {
            0x8FC0E4: "N",
            0x8FC18C: "R",
            0x8FC228: "colon",
            0x8FC248: "slash",
            0x8FC1B0: "fullstop",
            0x8FC0C8: "turnrnd",
            0x8FBFB0: "air",
            0x8FBEB4: "drift",
            0x8FC020: "speed",
            0x8FC004: "wspin",
            0x8FBF08: "tcs",
            0x8FBE44: "abs",
            0x8FBB40: "minus1",
            0x8FBB5C: "plus1",
            0x8FC154: "panlap",
            0x8FC1F0: "boostbit",
            0x8FC20C: "pantime",
            0x8FC1CC: "panclip",
            0x8FC090: "bonpan",
            0x8FC11C: "panbst",
            0x8FBFE8: "panbst2",
            0x8FC100: "pantimer",
            0x8FC058: "pantarg",
            0x8FBFCC: "powover",
            0x8FBEEC: "panpos",
            0x8FBE0C: "colpan",
            0x8FC138: "needle",
            0x8FC170: "revc",
            0x8FBED0: "spd",
            0x8FBF24: "revcn4",
            0x8FBF40: "revcn6",
            0x8FBF5C: "revcn7",
            0x8FBF78: "revcn8",
            0x8FBF94: "revcn9",
            0x8FC03C: "revcn10",
            0x8FC0AC: "revb",
            0x8FBE98: "revbn4",
            0x8FBE60: "revbn6",
            0x8FBE7C: "revbn7",
            0x8FBDF0: "revbn8",
            0x8FBE28: "revbn9",
            0x8FBDC4: "revbn10",
            0x8FC074: "fordrace",
        }
    )
    P.update(
        {
            0x8FBB78 + 28 * i: "spdn%dm" % (90, 140, 160, 180, 200, 240)[i]
            for i in range(6)
        }
    )
    return P


def flat_segments(e):
    """Give Unicorn a GDT with flat selectors: the original's swprintf (0x401b80) pushes and reloads segment registers."""
    from unicorn.x86_const import (
        UC_X86_REG_GDTR,
        UC_X86_REG_CS,
        UC_X86_REG_SS,
        UC_X86_REG_DS,
        UC_X86_REG_ES,
        UC_X86_REG_FS,
        UC_X86_REG_GS,
    )

    g = 0xD0000000
    e.u.mem_map(g, 0x1000)
    for i, acc in ((1, 0x9A), (2, 0x92)):
        e.u.mem_write(
            g + 8 * i, struct.pack("<Q", 0xFFFF | acc << 40 | 0xF << 48 | 0xC << 52)
        )
    e.u.reg_write(UC_X86_REG_GDTR, (0, g, 0xFFF, 0))
    e.u.reg_write(UC_X86_REG_CS, 8)
    for r in (
        UC_X86_REG_SS,
        UC_X86_REG_DS,
        UC_X86_REG_ES,
        UC_X86_REG_FS,
        UC_X86_REG_GS,
    ):
        e.u.reg_write(r, 16)


class Hud:
    def __init__(s, snap=SNAP, fpcw=0x1E7F):
        e = s.e = Emu(snap, fpcw=fpcw)
        s.out = []
        s.tex = {}
        for a, n in pics().items():
            t = e.ru32(a)
            if t:
                s.tex.setdefault(t, n)

        def A(n, o=0):
            return struct.unpack(f"<{n}I", e.r(e.reg("esp") + 4 + o, 4 * n))

        def F(v):
            return struct.unpack("<f", struct.pack("<I", v))[0]

        def col(a):
            return e.ru32(a) if a > 0x10000 else a

        def ws(a):
            b = e.r(a, 400)
            return b[
                : next(i for i in range(0, 400, 2) if b[i : i + 2] == b"\0\0")
            ].decode("utf-16le")

        flat_segments(e)

        def quad(
            e,
        ):  # 0x420d90(stack x0 y0 x1 y1, rotated, cx cy, angle, aspect, blend 8, 0, texture, colour); it takes 0.5 px off all four edges itself
            a = A(13)
            f = [round(F(x), 4) for x in a[:4]]
            r = a[4]
            s.out.append(
                (
                    "pic",
                    s.tex.get(a[11], hex(a[11])),
                    *f,
                    f"{a[12]:08x}",
                    *(
                        (
                            round(F(a[5]), 3),
                            round(F(a[6]), 3),
                            round(F(a[7]), 6),
                            round(F(a[8]), 5),
                        )
                        if r
                        else ()
                    ),
                )
            )

        e.hook(0x420D90, quad, s.retn(0x420D90))

        def text(e):
            a = A(11)
            f = e.ru32(0x58C7E4)
            c = e.ru32(0x5B1490)
            t = ws(e.reg("eax"))
            s.out.append(
                (
                    "text",
                    t,
                    round(F(a[0]), 4),
                    round(F(a[1]), 4),
                    "font",
                    f,
                    f"{c:08x}",
                    *(
                        (
                            "scale",
                            round(F(a[10]), 5),
                            "about",
                            round(F(a[8]), 4),
                            round(F(a[9]), 4),
                        )
                        if a[7]
                        else ()
                    ),
                    *(("rotated", round(F(a[6]), 5)) if a[3] else ()),
                )
            )

        s.text = text
        e.hook(0x41F140, text, s.retn(0x41F140))

        def rect(e):
            s.out.append(
                (
                    "rect",
                    e.reg("eax"),
                    e.reg("edx"),
                    e.reg("ebx"),
                    e.reg("ecx"),
                    f"{A(1)[0]:08x}",
                )
            )

        e.hook(0x418470, rect, s.retn(0x418470))

        def poly(e):
            a = A(6)
            s.out.append(("fill", *[round(F(x), 4) for x in a[:4]], f"{a[4]:08x}"))

        e.hook(0x4185D0, poly, s.retn(0x4185D0))

        def line(e):
            n = e.reg("eax")
            p = e.reg("edx")
            s.out.append(
                (
                    "line",
                    n,
                    [
                        tuple(round(x, 2) for x in e.rf32(p + 16 * i, 2))
                        for i in range(n)
                    ],
                    f"{e.reg('ebx'):08x}",
                )
            )

        e.hook(0x79783A40, line, s.retn(0x79783A40))

        def clip(e):
            s.out.append(("clip", *[round(F(x), 4) for x in A(4)]))

        e.hook(0x4258E0, clip, s.retn(0x4258E0))

    def retn(s, a):
        from capstone import Cs, CS_ARCH_X86, CS_MODE_32

        for i in Cs(CS_ARCH_X86, CS_MODE_32).disasm(s.e.r(a, 6000), a):
            if i.mnemonic == "ret":
                return int(i.op_str or "0", 0)

    def draw(s, fn=0x52BCD0, **k):
        s.out = []
        s.e.call(fn, **k)
        return s.out


if __name__ == "__main__":
    h = Hud(sys.argv[1] if len(sys.argv) > 1 else SNAP)
    for p in h.draw():
        print(*p)
