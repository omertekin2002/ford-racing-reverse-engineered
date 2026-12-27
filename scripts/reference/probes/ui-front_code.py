#!/usr/bin/env python3
"""Compact constant-folding listing of a UI screen's code: calls with resolved ids, text names, attribute slots.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-front_code.py LO HI      (hex addresses in fr3.exe)
Linear, no control-flow merge: at a jump target every register is unknown again. Used to write docs/original/ui-front.md."""

import sys
import os
import re
import struct
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from capstone import CS_ARCH_X86, CS_GRP_JUMP, CS_MODE_32, Cs
from capstone.x86 import X86_OP_IMM, X86_OP_MEM, X86_OP_REG

H = os.path.dirname(os.path.abspath(__file__))
R = os.path.realpath(H + "/../../..")

sp = importlib.util.spec_from_file_location("tx", H + "/save-profile_text.py")
TX = importlib.util.module_from_spec(sp)
sp.loader.exec_module(TX)
B = open(R + "/game/fr3.exe", "rb").read()
pe = struct.unpack_from("<I", B, 0x3C)[0]
ns = struct.unpack_from("<H", B, pe + 6)[0]
o = pe + 24 + struct.unpack_from("<H", B, pe + 20)[0]
SEC = []
for i in range(ns):
    vs, va, rs, ro = struct.unpack_from("<4I", B, o + 40 * i + 8)
    SEC.append((0x400000 + va, rs, ro, vs))


def rd(a, n):
    for v, r, f, vs in SEC:
        if v <= a < v + max(r, vs):
            return (B[f + a - v : f + min(r, a - v + n)] if a - v < r else b"").ljust(
                n, b"\0"
            )
    return None


def ustr(a):
    b = rd(a, 600)
    if not b:
        return None
    s = ""
    for i in range(0, 600, 2):
        c = b[i] | b[i + 1] << 8
        if c == 0:
            return s if len(s) > 0 else None
        if not (32 <= c < 256 or c in (9, 10)):
            return None
        s += chr(c)


def astr(a):
    b = rd(a, 200)
    if not b:
        return None
    s = b.split(b"\0")[0]
    return (
        s.decode("latin1")
        if len(s) > 2 and all(32 <= c < 127 or c in (9, 10) for c in s)
        else None
    )


NM = {}
for line in open(R + "/docs/original/names.tsv"):
    p = line.rstrip("\n").split("\t")
    try:
        NM[int(p[0], 16)] = p[1]
    except Exception:
        pass
NM.update(
    {
        0x47D790: "find",
        0x47D780: "find",
        0x4816D0: "time_length_all",
        0x481610: "anim_type_all",
        0x4825F0: "restart_all",
        0x4825D0: "restart_all",
        0x481BE0: "on_position_end",
    }
)
# vtable slot -> meaning (ui-engine.md 2, 11)
SLOT = {}
for line in (
    open(H + "/ui-front_slots.tsv") if os.path.exists(H + "/ui-front_slots.tsv") else []
):
    p = line.split("\t")
    SLOT[int(p[0], 16)] = p[1].strip()


def val(x):
    if not isinstance(x, int):
        return str(x)
    x &= 0xFFFFFFFF
    if x >= 0x400000 and x < 0xA00000:
        if x in NM:
            return f"{x:x}:{NM[x]}"
        s = ustr(x) or astr(x)
        return f"{x:x}" + (f'"{s}"' if s else "")
    f = struct.unpack("<f", struct.pack("<I", x))[0]
    if 1e-6 < abs(f) < 1e6 and x > 0x30000000:
        return f"{x:#x}({f:.7g}f)"
    if x > 0xFFFF0000:
        return str(x - (1 << 32))
    return str(x) if x < 10 else hex(x)


md = Cs(CS_ARCH_X86, CS_MODE_32)
md.detail = True
REG = {"eax", "ebx", "ecx", "edx", "esi", "edi", "ebp"}
P = {
    "al": "eax",
    "ax": "eax",
    "ah": "eax",
    "bl": "ebx",
    "bx": "ebx",
    "bh": "ebx",
    "cl": "ecx",
    "cx": "ecx",
    "ch": "ecx",
    "dl": "edx",
    "dx": "edx",
    "dh": "edx",
    "si": "esi",
    "di": "edi",
    "bp": "ebp",
}


def main(lo, hi):
    code = rd(lo, hi - lo)
    ins = []
    a = lo
    while a < hi:
        n = 0
        for i in md.disasm(code[a - lo :], a):
            ins.append(i)
            a = i.address + i.size
            n = 1
        if a < hi:
            a += 1
    tg = set()
    for i in ins:
        if i.group(CS_GRP_JUMP) and i.operands[0].type == X86_OP_IMM:
            tg.add(i.operands[0].imm)
        if (
            i.mnemonic == "jmp"
            and i.operands[0].type == X86_OP_MEM
            and i.operands[0].mem.disp
        ):
            t = i.operands[0].mem.disp
            k = 0
            while True:
                b = rd(t + 4 * k, 4)
                v = struct.unpack("<I", b)[0]
                if not lo <= v < hi or k > 60:
                    break
                tg.add(v)
                k += 1
    r = {}
    st = []

    def mem(op):
        m = op.mem
        b = i.reg_name(m.base) if m.base else ""
        x = i.reg_name(m.index) if m.index else ""
        B_ = r.get(b, b)
        X_ = r.get(x, x)
        sz = {1: "b", 2: "w", 4: "", 8: "q"}.get(op.size, "")
        if (
            x
            and re.search(r"^\[.*\]$", str(X_))
            and m.scale == 4
            and 0x8C8000 <= m.disp < 0x8CC000
        ):
            return f"SLOT{m.disp:x}"
        if x and m.scale == 4 and 0x8C8000 <= m.disp < 0x8CC000:
            return f"SLOT{m.disp:x}"
        if isinstance(B_, int):
            d = (B_ + m.disp) & 0xFFFFFFFF
            e = NM.get(d) or f"{d:x}"
        elif b:
            e = f"{B_}{m.disp:+#x}" if m.disp else f"{B_}"
        else:
            e = NM.get(m.disp & 0xFFFFFFFF) or f"{m.disp & 0xFFFFFFFF:x}"
        if x:
            e += f"+{X_}*{m.scale}"
        return f"{sz}[{e}]"

    def op(o_):
        if o_.type == X86_OP_IMM:
            return o_.imm & 0xFFFFFFFF
        if o_.type == X86_OP_REG:
            n = i.reg_name(o_.reg)
            return (
                r.get(n, n)
                if n in REG
                else (
                    f"{val(r[P[n]])}"
                    if isinstance(r.get(P.get(n)), int)
                    else n
                    if n not in P
                    else f"{n}<{r.get(P[n], P[n])}>"
                )
            )
        m = mem(o_)
        return m

    for i in ins:
        A = f"{i.address:x}"
        if i.address in tg:
            r = {}
            print(f"{A}:")
        m = i.mnemonic
        os_ = i.operands
        if m == "push":
            st.append(op(os_[0]))
            continue
        if m == "pop":
            if st:
                st.pop()
            n = i.reg_name(os_[0].reg)
            r.pop(n, None)
            continue
        if (
            m == "nop"
            or m == "lea"
            and i.op_str.split(",")[0] in i.op_str.split(",")[1]
            and "[" + i.op_str.split(",")[0] in i.op_str.replace(" ", "")
            and (
                "+ 0" in i.op_str
                or i.op_str.split("[")[1].strip("]") == i.op_str.split(",")[0]
            )
        ):
            continue
        if m == "call":
            t = op(os_[0])
            st_ = [val(x) for x in reversed(st[-24:])]
            if isinstance(t, str) and t.startswith("SLOT"):
                t = SLOT.get(int(t[4:], 16), t)
            else:
                t = val(t)
            print(
                f"  {A} {t}({val(r.get('eax', 'eax'))}; {val(r.get('edx', 'edx'))}; {val(r.get('ebx', 'ebx'))}; {val(r.get('ecx', 'ecx'))} | {', '.join(st_)})"
            )
            r["eax"] = f"R{A[-4:]}"
            r.pop("edx", None)
            continue
        if m == "mov" and os_[0].type == X86_OP_REG and i.reg_name(os_[0].reg) in REG:
            r[i.reg_name(os_[0].reg)] = op(os_[1])
            continue
        if m == "xor" and i.op_str.split(", ")[0] == i.op_str.split(", ")[-1]:
            r[P.get(i.op_str.split(", ")[0], i.op_str.split(", ")[0])] = 0
            continue
        if m == "add" and i.op_str.startswith("esp"):
            k = os_[1].imm // 4
            del st[-k:]
            continue
        if m == "sub" and i.op_str.startswith("esp"):
            print(f"  {A} {m} {i.op_str}")
            continue
        if m == "lea":
            r[i.reg_name(os_[0].reg)] = "&" + mem(os_[1])
            continue
        s = ", ".join(val(op(x)) for x in os_)
        print(f"  {A} {m} {s}")
        if os_ and os_[0].type == X86_OP_REG and m not in ("cmp", "test"):
            n = i.reg_name(os_[0].reg)
            n = P.get(n, n)
            if n in REG:
                v = r.get(n, n)
                c = {
                    "add": "+",
                    "sub": "-",
                    "imul": "*",
                    "shl": "<<",
                    "and": "&",
                    "or": "|",
                    "sar": ">>",
                    "shr": ">>",
                }.get(m)
                if m == "inc":
                    r[n] = f"({v}+1)"
                elif m == "dec":
                    r[n] = f"({v}-1)"
                elif c and len(os_) == 2:
                    x = op(os_[1])
                    r[n] = f"({val(v)}{c}{val(x)})" if len(str(v)) < 60 else n
                else:
                    r[n] = n
        if m in ("ret", "jmp"):
            r = {}
            st = []
        if m == "ret":
            print("")


if __name__ == "__main__":
    main(int(sys.argv[1], 16), int(sys.argv[2], 16))
