#!/usr/bin/env python3
"""Dump the UI object system: attribute id -> setter/getter slot -> function per object type (from a snapshot).
usage: ~/.local/share/fr3-tools/venv/bin/python ui-engine_attrs.py [snapshot]"""

import sys
import os
import json
import struct
import re
import subprocess

H = os.path.dirname(os.path.abspath(__file__))
REPO = H + "/../../.."
SNAP = sys.argv[1] if len(sys.argv) > 1 else REPO + "/artifacts/reference/snap_race0"
IDX = json.load(open(SNAP + "/index.json"))


def rd(a, n):
    for b, s, p in IDX:
        if b <= a < b + s:
            with open(f"{SNAP}/{b:08x}", "rb") as f:
                f.seek(a - b)
                return f.read(n)


u32 = lambda a: struct.unpack("<I", rd(a, 4))[0]
sys.path.insert(0, H + "/..")
from capstone import *

md = Cs(CS_ARCH_X86, CS_MODE_32)


def table(jt, n, name):
    print(f"== {name}")
    for i in range(n):
        a = u32(jt + 4 * i)
        out = []
        arg = []
        for ins in md.disasm(rd(a, 700), a):
            m = re.search(r"\*4 \+ (0x8c[0-9a-f]{4})", ins.op_str)
            if m:
                out.append(
                    "slot "
                    + m[1]
                    + " ["
                    + " ".join(f"{u32(int(m[1], 16) + 4 * t):x}" for t in range(8))
                    + "]"
                )
            elif ins.mnemonic == "call":
                out.append(ins.op_str)
            if "fld" == ins.mnemonic and "qword" in ins.op_str:
                arg.append("f64")
            if ins.mnemonic in ("jmp", "ret"):
                break
        print(f"{i:#x}\t{a:x}\t{','.join(arg)}\t" + "; ".join(out))


if __name__ == "__main__":
    table(0x47E9F0, 0x8D, "set attributes (FUN_0047ec30)")
