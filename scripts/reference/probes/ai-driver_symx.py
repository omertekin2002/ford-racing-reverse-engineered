#!/usr/bin/env python3
"""physics-core_sym.py for code the Ghidra list misses (callbacks).  ai-driver_symx.py START[-END] ...   (venv python; stops at a RET with no pending forward jump)
Return-value-in-ST0 helpers used by the AI are known to the tracer, so expressions stay complete."""

import sys
import os
import re
import importlib.util

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capstone

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("sym", H + "/physics-core_sym.py")
m = importlib.util.module_from_spec(sp)
sp.loader.exec_module(m)
m.RETF |= {
    0x4E89E0,
    0x4E8A40,
    0x4E9DF0,
    0x4E8B10,
    0x42B070,
    0x529AE0,
    0x4E8660,
    0x4E8780,
    0x4E8D10,
    0x4EA4C0,
    0x4E8950,
    0x512530,
    0x5124F0,
    0x512580,
    0x4F50E0,
    0x42E680,
    0x523E60,
    0x523E80,
    0x523EA0,
    0x523EE0,
    0x523F80,
    0x511FC0,
    0x512460,
    0x5123D0,
    0x5118A0,
    0x512110,
    0x4F8EE0,
} - {0x4E8950}
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)


def lines(a, end=None):
    out = []
    far = a
    o = m.off(a)
    for i in md.disasm(m.E[o : o + 0x4000], a):
        op, s = i.mnemonic.upper(), i.op_str
        s = re.sub(r"\bst\((\d)\)", r"ST\1", s)
        s = re.sub(r" - 0x([0-9a-f]+)\]", r" + -0x\1]", s)
        s = re.sub(r" - (\d)\]", r" + -0x\1]", s)
        s = re.sub(
            r"\b(e?[abcd]x|e?[sd]i|e?[sb]p|[abcd][lh]|[cdefgs]s:)\b",
            lambda x: x[0].upper(),
            s,
        ).replace(", ", ",")
        s = re.sub(r"(?<![\w])(\d)(?![\w])", r"0x\1", s) if "ST" not in s else s
        s = re.sub(r"\[0x([0-9a-f]{6})\]", r"[0x00\1]", s)
        s = re.sub(r"\[(.*?)\]", lambda x: "[" + x[1] + "]", s)
        op = {
            "JE": "JZ",
            "JNE": "JNZ",
            "JAE": "JNC",
            "JB": "JC",
            "MOVSD": "MOVSD.",
        }.get(op, op)
        if op[0] == "J" or op == "CALL":
            s = re.sub(r"^0x([0-9a-f]{6})$", r"0x00\1", s)
        out.append(f"{i.address:08x}  {i.bytes.hex():<30s} {op} {s}")
        if op[0] == "J" and s.startswith("0x"):
            far = max(far, int(s, 16)) if int(s, 16) < a + 0x4000 else far
        if end and i.address + i.size >= end:
            break
        if (
            not end
            and (i.mnemonic == "ret" or i.mnemonic == "jmp")
            and i.address >= far
        ):
            break
    return out


for x in sys.argv[1:]:
    lo, _, hi = x.partition("-")
    lo = int(lo, 16)
    m.asm[lo] = lines(lo, int(hi, 16) if hi else None)
    m.show(lo)
