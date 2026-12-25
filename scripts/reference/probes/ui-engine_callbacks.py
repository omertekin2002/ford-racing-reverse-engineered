#!/usr/bin/env python3
"""List every C callback the exe attaches to a UI object (the .UI scripts cannot name functions).
Scans the code for calls through the setter slots and reports the immediate in EDX plus the last UTF-16 object id looked up.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-engine_callbacks.py"""

import re
import struct
import os
from capstone import CS_ARCH_X86, CS_MODE_32, Cs

H = os.path.dirname(os.path.abspath(__file__))
EXE = open(H + "/../../../game/fr3.exe", "rb").read()
SEC = [
    (0x401000, 0x400, 0x140600),
    (0x542000, 0x140A00, 0x1400),
    (0x544000, 0x141E00, 0x57800),
    (0x8FE000, 0x199600, 0x16800),
]


def off(va):
    return next((o + va - v for v, o, s in SEC if v <= va < v + s), None)


SL = {
    0x8CA330: "activate(+fc)",
    0x8CA4D0: "draw(+100)",
    0x8CA4B0: "event(+104)",
    0x8CA3F0: "value-end(+108)",
    0x8CA3D0: "colour-end(+10c)",
    0x8CA430: "position-end(+110)",
    0x8CA290: "size-end(+114)",
}


def u16s(va):
    o = off(va)
    if o is None:
        return None
    s = ""
    while len(s) < 60:
        (c,) = struct.unpack_from("<H", EXE, o)
        o += 2
        if c == 0:
            break
        if not 32 <= c < 127:
            return None
        s += chr(c)
    return s if len(s) > 1 else None


md = Cs(CS_ARCH_X86, CS_MODE_32)
md.skipdata = True
regs = {}
last = None
fam = dict(
    edx="edx",
    dl="edx",
    dx="edx",
    dh="edx",
    eax="eax",
    al="eax",
    ebx="ebx",
    bl="ebx",
    ecx="ecx",
    cl="ecx",
    esi="esi",
    edi="edi",
)
for i in md.disasm(
    EXE[0x400 + 0x4A0000 - 0x401000 : 0x400 + 0x530000 - 0x401000], 0x4A0000
):
    ops = i.op_str.split(", ")
    if i.mnemonic == "mov" and len(ops) == 2 and ops[0] in fam:
        v = ops[1]
        if re.fullmatch(r"0x[0-9a-f]+", v):
            v = int(v, 16)
            regs[ops[0]] = v
            s = u16s(v) if 0x544000 <= v < 0x59B800 else None
            if s:
                last = s
        elif v in regs:
            regs[ops[0]] = regs[v]
        else:
            regs.pop(ops[0], None)
    elif i.mnemonic == "xor" and len(ops) == 2 and ops[0] == ops[1]:
        regs[ops[0]] = 0
    elif i.mnemonic in ("lea", "pop", "add") and ops[0] in regs:
        regs.pop(ops[0], None)
    m = (
        re.search(r"\* ?4 \+ (0x8ca[0-9a-f]{3})", i.op_str)
        if i.mnemonic == "call"
        else None
    )
    if m and int(m[1], 16) in SL:
        v = regs.get("edx")
        print(
            f"{i.address:08x}\t{SL[int(m[1], 16)]}\t{'?' if v is None else hex(v)}\t{last}"
        )
    if i.mnemonic == "ret":
        regs = {}
