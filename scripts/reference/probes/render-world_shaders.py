#!/usr/bin/env python3
"""Disassemble the game's Direct3D vs_1_1 / ps_1_x bytecode files:  render-world_shaders.py [FILE...]"""

import sys
import struct
import glob
import os

OPS = {
    0: "nop",
    1: "mov",
    2: "add",
    3: "sub",
    4: "mad",
    5: "mul",
    6: "rcp",
    7: "rsq",
    8: "dp3",
    9: "dp4",
    10: "min",
    11: "max",
    12: "slt",
    13: "sge",
    14: "exp",
    15: "log",
    16: "lit",
    17: "dst",
    18: "lrp",
    19: "frc",
    20: "m4x4",
    21: "m4x3",
    22: "m3x4",
    23: "m3x3",
    24: "m3x2",
    31: "dcl",
    46: "mova",
    32: "pow",
    36: "nrm",
    64: "texcoord",
    65: "texkill",
    66: "tex",
    67: "texbem",
    68: "texbeml",
    69: "texreg2ar",
    70: "texreg2gb",
    71: "texm3x2pad",
    72: "texm3x2tex",
    73: "texm3x3pad",
    74: "texm3x3tex",
    76: "texm3x3spec",
    77: "texm3x3vspec",
    78: "expp",
    79: "logp",
    80: "cnd",
    81: "def",
    88: "cmp",
    89: "bem",
    0xFFFD: "phase",
}


def reg(t, vs, src):
    ty = (t >> 28 & 7) | (t >> 8 & 0x18)
    n = t & 0x7FF
    nm = {
        0: "r",
        1: "v",
        2: "c",
        3: "a" if vs else "t",
        4: ["oPos", "oFog", "oPts"][n] if vs and n < 3 else "o",
        5: "oD",
        6: "oT",
        8: "oC",
        10: "s",
    }.get(ty, f"?{ty}_")
    s = nm if ty == 4 else nm + str(n)
    if ty == 2 and t & 0x2000:
        s = f"c[a0.x+{n}]"
    if src:
        sw = t >> 16 & 255
        m = t >> 24 & 15
        w = "".join("xyzw"[sw >> 2 * i & 3] for i in range(4))
        if w != "xyzw":
            s += "." + (w[0] if len(set(w)) == 1 else w)
        s = {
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
        }[m] % s
    else:
        m = t >> 16 & 15
        if m != 15:
            s += "." + "".join(c for i, c in enumerate("xyzw") if m >> i & 1)
        md = t >> 20 & 15
        sh = t >> 24 & 15
        s = (
            s
            + ("_sat" if md & 1 else "")
            + (
                {0: "", 1: "_x2", 2: "_x4", 3: "_x8", 15: "_d2", 14: "_d4"}.get(
                    sh, f"_sh{sh}"
                )
            )
        )
    return s


def dis(b):
    w = struct.unpack(f"<{len(b) // 4}I", b[: len(b) // 4 * 4])
    vs = w[0] >> 16 == 0xFFFE
    out = [f"{'vs' if vs else 'ps'}_{w[0] >> 8 & 255}_{w[0] & 255}"]
    i = 1
    while i < len(w):
        t = w[i]
        i += 1
        op = t & 0xFFFF
        if op == 0xFFFF:
            break
        if op == 0xFFFE:
            i += t >> 16 & 0x7FFF
            continue
        a = []
        if op == 81:
            a = [reg(w[i], vs, 0)] + [
                "%g" % x
                for x in struct.unpack("<4f", struct.pack("<4I", *w[i + 1 : i + 5]))
            ]
            i += 5
        elif op == 31:
            a = [f"usage{w[i] & 31}.{w[i] >> 16 & 15}", reg(w[i + 1], vs, 0)]
            i += 2
        else:
            k = 0
            while i < len(w) and w[i] & 0x80000000:
                a.append(reg(w[i], vs, k > 0))
                i += 1
                k += 1
        out.append(
            ("+ " if t & 0x40000000 else "  ") + f"{OPS.get(op, op)} " + ", ".join(a)
        )
    return "\n".join(out)


if __name__ == "__main__":
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../game")
    for f in sys.argv[1:] or sorted(
        glob.glob(root + "/VSHADERS/**/*.vso", recursive=True)
        + glob.glob(root + "/PSHADERS/**/*.pso", recursive=True)
    ):
        print("---", os.path.relpath(f, root))
        print(dis(open(f, "rb").read()))
