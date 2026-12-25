#!/usr/bin/env python3
"""Disassemble the game's compiled D3D8/9 vs.1.1 / ps.1.x shader files.  render-cars_shaders.py [FILES...]   (default: all of game/VSHADERS game/PSHADERS)"""

import struct
import sys
import glob
import os

G = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../game")
OP = {
    0: ("nop", 0, 0),
    1: ("mov", 1, 1),
    2: ("add", 1, 2),
    3: ("sub", 1, 2),
    4: ("mad", 1, 3),
    5: ("mul", 1, 2),
    6: ("rcp", 1, 1),
    7: ("rsq", 1, 1),
    8: ("dp3", 1, 2),
    9: ("dp4", 1, 2),
    10: ("min", 1, 2),
    11: ("max", 1, 2),
    12: ("slt", 1, 2),
    13: ("sge", 1, 2),
    14: ("exp", 1, 1),
    15: ("log", 1, 1),
    16: ("lit", 1, 1),
    17: ("dst", 1, 2),
    18: ("lrp", 1, 3),
    19: ("frc", 1, 1),
    20: ("m4x4", 1, 2),
    21: ("m4x3", 1, 2),
    22: ("m3x4", 1, 2),
    23: ("m3x3", 1, 2),
    24: ("m3x2", 1, 2),
    64: ("texcoord", 1, 0),
    65: ("texkill", 1, 0),
    66: ("tex", 1, 0),
    67: ("texbem", 1, 1),
    68: ("texbeml", 1, 1),
    69: ("texreg2ar", 1, 1),
    70: ("texreg2gb", 1, 1),
    71: ("texm3x2pad", 1, 1),
    72: ("texm3x2tex", 1, 1),
    73: ("texm3x3pad", 1, 1),
    74: ("texm3x3tex", 1, 1),
    78: ("expp", 1, 1),
    79: ("logp", 1, 1),
    80: ("cnd", 1, 3),
    81: ("def", 1, 4),
    88: ("cmp", 1, 3),
    89: ("bem", 1, 2),
    90: ("dp2add", 1, 3),
    32: ("pow", 1, 2),
    33: ("crs", 1, 2),
    35: ("abs", 1, 1),
    36: ("nrm", 1, 1),
}
USE = {
    0: "position",
    1: "blendweight",
    2: "blendindices",
    3: "normal",
    4: "psize",
    5: "texcoord",
    10: "color",
}


def reg(t, ps, isdst):
    ty = ((t >> 28) & 7) | ((t >> 8) & 0x18)
    n = t & 0x7FF
    nm = {0: "r", 1: "v", 2: "c", 3: "t" if ps else "a"}.get(ty)
    if ty == 4:
        return ["oPos", "oFog", "oPts"][n]
    if ty == 5:
        return f"oD{n}"
    if ty == 6:
        return f"oT{n}"
    if ty == 8:
        return f"oC{n}"
    if ty == 10:
        return f"s{n}"
    return f"{nm or '?%d_' % ty}{n}" + ("[a0.x]" if not isdst and t & 0x2000 else "")


def dis(b):
    w = struct.unpack(f"<{len(b) // 4}I", b)
    ps = w[0] >> 16 == 0xFFFF
    out = [("ps" if ps else "vs") + f".{(w[0] >> 8) & 255}.{w[0] & 255}"]
    i = 1
    while i < len(w) and w[i] != 0xFFFF:
        t = w[i]
        op = t & 0xFFFF
        if op == 0xFFFE:
            i += 1 + ((t >> 16) & 0x7FFF)
            continue
        if op == 0x1F:
            out.append(
                "dcl"
                + (
                    "_2d"
                    if (w[i + 2] >> 28 & 7 | w[i + 2] >> 8 & 0x18) == 10
                    else ""
                    if ps
                    else f"_{USE.get(w[i + 1] & 15, w[i + 1] & 15)}{(w[i + 1] >> 16) & 15}"
                )
                + " "
                + reg(w[i + 2], ps, 1)
            )
            i += 3
            continue
        nm, nd, ns = OP[op]
        if ps and (w[0] >> 8) & 255 == 2 and op == 66:
            nm, ns = "texld", 2
        d = w[i + 1]
        m = (d >> 16) & 15
        mod = (d >> 20) & 15
        sh = (d >> 24) & 15
        sh = sh - 16 if sh > 7 else sh
        s = (
            nm
            + {1: "_x2", 2: "_x4", 3: "_x8", -1: "_d2", -2: "_d4", -3: "_d8"}.get(
                sh, ""
            )
            + ("_sat" if mod & 1 else "")
            + ("_pp" if mod & 2 else "")
        )
        s = (
            ("+" if t & 0x40000000 else "")
            + s
            + " "
            + reg(d, ps, 1)
            + (
                ""
                if m == 15
                else "." + "".join("xyzw"[k] for k in range(4) if m >> k & 1)
            )
        )
        if op == 81:
            s += ", " + ", ".join(
                "%g" % x
                for x in struct.unpack("<4f", struct.pack("<4I", *w[i + 2 : i + 6]))
            )
            out.append(s)
            i += 6
            continue
        for k in range(ns):
            v = w[i + 2 + k]
            sw = (v >> 16) & 255
            sm = (v >> 24) & 15
            r = reg(v, ps, 0)
            c = "".join("xyzw"[(sw >> 2 * j) & 3] for j in range(4))
            if sw != 0xE4:
                r += "." + (c[0] if len(set(c)) == 1 else c)
            r = {
                0: "%s",
                1: "-%s",
                2: "%s_bias",
                3: "-%s_bias",
                4: "%s_bx2",
                5: "-%s_bx2",
                6: "1-%s",
                7: "%s_x2",
                8: "-%s_x2",
                9: "%s_dz",
                10: "%s_dw",
            }[sm] % r
            s += ", " + r
        out.append(s)
        i += 2 + ns
    return out


if __name__ == "__main__":
    for f in sys.argv[1:] or sorted(
        glob.glob(G + "/?SHADERS/**/*.?so", recursive=True)
    ):
        print("==", os.path.relpath(f, G))
        print("\n".join("  " + line for line in dis(open(f, "rb").read())))
