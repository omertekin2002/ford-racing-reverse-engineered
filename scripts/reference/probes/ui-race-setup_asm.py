#!/usr/bin/env python3
"""Annotated disassembly of fr3.exe UI code: dispatch-table calls (CALL [type*4+slot]) are shown as get/set of the object
field they reach, strings, floats, function names and named globals are resolved.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-race-setup_asm.py START END|+N [START END ...]   (needs artifacts/reference/snap_race0)"""

import sys
import os
import re
import json
import struct
import importlib.util

H = os.path.dirname(os.path.abspath(__file__))
argv = sys.argv
sys.argv = argv[:1]
s = importlib.util.spec_from_file_location("a", H + "/ui-engine_attrs.py")
m = importlib.util.module_from_spec(s)
s.loader.exec_module(m)
sys.argv = argv
F = {
    0: "x",
    4: "y",
    8: "w",
    0xC: "h",
    0x10: "xend",
    0x14: "xstart",
    0x18: "yend",
    0x1C: "ystart",
    0x20: "wend",
    0x24: "hend",
    0x28: "wstart",
    0x2C: "hstart",
    0x90: "USER",
    0x94: "parent",
    0x98: "child",
    0x9C: "next",
    0xA0: "prev",
    0xB0: "ITEM",
    0xB4: "USERDATA",
    0xB8: "ID",
    0xBC: "tval",
    0xC0: "tcol",
    0xC4: "tpos",
    0xC8: "tsize",
    0xCC: "elval",
    0xD0: "elcol",
    0xD4: "elpos",
    0xD8: "elsize",
    0xDC: "offval",
    0xE0: "offcol",
    0xE4: "offpos",
    0xE8: "offsize",
    0xEC: "lenval",
    0xF0: "lencol",
    0xF4: "lenpos",
    0xF8: "lensize",
    0xFC: "CB_ACT",
    0x100: "CB_DRAW",
    0x104: "CB_EVENT",
    0x108: "CB_ENDVAL",
    0x10C: "CB_ENDCOL",
    0x110: "CB_ENDPOS",
    0x114: "CB_ENDSIZE",
    0x15C: "TEXTPTR",
    0x160: "TEXTID",
    0x164: "TEXTURE",
    0x168: "TEX_PRESSED",
    0x16C: "TEX_HL",
    0x170: "TEXINDEX",
    0x11C: "VALend",
    0x120: "VALstart",
    0x124: "texoffx",
    0x128: "texoffy",
    0x1A4: "LEFT",
    0x1A8: "RIGHT",
    0x1AC: "UP",
    0x1B0: "DOWN",
    0x144: "scaleend",
    0x148: "scalestart",
    0xA8: "actval",
    0xA9: "actcol",
    0xAA: "actpos",
    0xAB: "actsize",
    0xAC: "typeval",
    0xAD: "typecol",
    0xAE: "typepos",
    0xAF: "typesize",
    0xA4: "FLAGS",
    0xA5: "FLAGS5",
    0xA6: "FLAGS6",
}


def slots():
    out = {}
    man = {
        0x8C9CF0: "setDRAWABLE",
        0x8C9B30: "setUSERPTR",
        0x8C9B10: "getUSERPTR",
        0x8CAE50: "setTEXTURE",
    }
    for sl in range(0x8C86F0, 0x8CB970, 0x20):
        f = m.u32(sl + 12)
        b = m.rd(f, 160) if 0x401000 <= f < 0x542000 else None
        if not b:
            continue
        st = []
        ld = []
        ins = []
        for i in m.md.disasm(b, f):
            ins.append(f"{i.mnemonic} {i.op_str}")
            q = re.search(r"\[(e[abcds][xi]) \+ (0x[0-9a-f]+|\d+)\]", i.op_str)
            if q or re.search(r"\[e[abcds][xi]\]", i.op_str):
                o = int(q[2], 0) if q else 0
                if i.mnemonic in ("mov", "or", "and", "fstp", "lea") and i.op_str.split(
                    ","
                )[0].count("["):
                    st.append(o)
                else:
                    ld.append(o)
            if i.mnemonic in ("ret", "jmp"):
                break
        ld = [o for o in ld if o != 4 or ld.count(4) > 1]
        n = (
            ("set_" + "/".join(dict.fromkeys(F.get(o, hex(o)) for o in st)))
            if st
            else ("get_" + "/".join(dict.fromkeys(F.get(o, hex(o)) for o in ld)))
        )
        out[sl] = n + f"<{f:x}>"
    return out


NAMES = {}
for l in open(H + "/../../../docs/original/names.tsv", encoding="utf8"):
    p = l.rstrip("\n").split("\t")
    try:
        NAMES[int(p[0], 16)] = p[1]
    except (ValueError, IndexError):
        pass


def isstr(a):
    b = m.rd(a, 160)
    if not b:
        return None
    q = re.match(rb"(?:[\x20-\x7e]\0){2,}\0\0", b)
    if q:
        return 'L"' + q[0].decode("utf-16le").rstrip("\0") + '"'
    q = re.match(rb"[\x20-\x7e\n]{3,}\0", b)
    if q:
        return '"' + q[0][:-1].decode() + '"'


def main():
    S = slots()
    a = argv[1:]
    for k in range(0, len(a), 2):
        s0 = int(a[k], 16)
        e = s0 + int(a[k + 1][1:], 16) if a[k + 1][0] == "+" else int(a[k + 1], 16)
        L = list(m.md.disasm(m.rd(s0, e - s0), s0))
        hi = 0
        for i in L:
            t = f"{i.mnemonic} {i.op_str}".replace("dword ptr ", "")
            c = ""
            q = re.search(r"\*4 \+ (0x8c[0-9a-f]{4})\]", t) or re.search(
                r"call .*\[e.. \+ (0x8c[0-9a-f]{4})\]", t
            )
            if q and int(q[1], 16) in S and i.mnemonic in ("call", "jmp"):
                t = "CALL* " + S[int(q[1], 16)] + " " + q[1][2:]
            else:
                for h in re.findall(r"0x[0-9a-f]{6}\b", t):
                    v = int(h, 16)
                    if v in NAMES:
                        c += " " + NAMES[v]
                    if 0x542000 <= v < 0x596000:
                        if (
                            i.mnemonic[0] == "f"
                            and i.mnemonic[1] != "i"
                            or i.mnemonic == "push"
                            and "[" in t
                        ):
                            b = m.rd(v, 8)
                            c += (
                                f" ={struct.unpack('<d', b)[0]!r}d"
                                if "qword" in t
                                else f" ={struct.unpack('<f', b[:4])[0]!r}f"
                            )
                        else:
                            z = isstr(v)
                            if z:
                                c += " " + z[:90]
                q = (
                    re.fullmatch(r"(?:push|mov .*,) (0x[34][0-9a-f]{7})", t)
                    or re.fullmatch(r"mov .*, (0x[34][0-9a-f]{7})", t)
                    or re.fullmatch(r"push (0x[34bc][0-9a-f]{7})", t)
                )
                if q:
                    v = struct.pack("<I", int(q[1], 16))
                    c += f" f={struct.unpack('<f', v)[0]!r}"
            q = re.fullmatch(r"push (0x[0-9a-f]+|\d+)", t)
            v = int(q[1], 0) if q else 0
            if 0x3F000000 <= hi < 0x40100000 and q:
                c += f" double={struct.unpack('<d', struct.pack('<II', v, hi))[0]!r}"
            hi = v
            if (
                i.mnemonic in ("nop",)
                or t
                in (
                    "push ebp",
                    "mov ebp, esp",
                    "pop ebp",
                    "push esi",
                    "push edi",
                    "push ebx",
                    "push ecx",
                    "pop edi",
                    "pop esi",
                    "pop ecx",
                    "pop ebx",
                    "pop edx",
                )
                and hi == 0
                and "nopush" in os.environ
            ):
                continue
            print(f"{i.address:x} {t}" + (f"   ;{c}" if c else ""))
        print("----")


if __name__ == "__main__":
    main()
