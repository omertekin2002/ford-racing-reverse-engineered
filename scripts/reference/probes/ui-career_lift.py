#!/usr/bin/env python3
"""Compact symbolic listing of fr3.exe UI code: register and x87 values are propagated inside a basic block, calls print their
arguments (EAX, EDX, EBX, ECX | stack), UI dispatch slots, strings, text ids and named functions are resolved.
usage: ~/.local/share/fr3-tools/venv/bin/python ui-career_lift.py START END      (needs artifacts/reference/snap_race0)
An expression is shown with the value it had when it was read, so a load printed after a store may be older than the store."""

import sys
import os
import re
import struct
import importlib.util
import io
import contextlib

H = os.path.dirname(os.path.abspath(__file__))
argv = sys.argv
sys.argv = argv[:1]


def imp(n, f):
    s = importlib.util.spec_from_file_location(n, H + "/" + f)
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


A = imp("A", "ui-race-setup_asm.py")
X = imp("X", "save-profile_text.py")
m = A.m
sys.argv = argv
m.md.detail = False
S = A.slots()
BIT = {
    0: "disabled",
    1: "highlighted",
    2: "relative",
    3: "state",
    5: "DRAWABLE",
    6: "CLEAR",
    8: "event_mode",
    12: "activate_mode",
    16: "sound_event",
}
OFF = dict(A.F)
OFF.update(
    {
        0x40: "xend.hl",
        0x44: "xstart.hl",
        0x48: "yend.hl",
        0x4C: "ystart.hl",
        0x50: "wend.hl",
        0x54: "hend.hl",
        0x58: "wstart.hl",
        0x5C: "hstart.hl",
        0x174: "COLOURend",
        0x178: "COLOURstart",
        0x17C: "HLCOLOURend",
        0x180: "HLCOLOURstart",
        0x184: "PRCOLOURend",
        0x188: "PRCOLOURstart",
        0x18C: "FONTCOLend",
        0x190: "FONTCOLstart",
        0x194: "HLFONTCOLend",
        0x198: "HLFONTCOLstart",
        0x19C: "PRFONTCOLend",
        0x1A0: "PRFONTCOLstart",
        0x12C: "joffx",
        0x130: "joffy",
    }
)


def rename():
    for sl in S:
        f = m.u32(sl + 12)
        I = []
        for i in m.md.disasm(m.rd(f, 400), f):
            I.append(
                f"{i.mnemonic} {i.op_str}".replace("dword ptr ", "").replace(
                    "byte ptr ", ""
                )
            )
            if (
                i.mnemonic == "ret"
                and not any(y.startswith("fld") for y in I[-6:])
                or i.mnemonic == "jmp"
            ):
                break
        t = " ; ".join(I)
        k = "set" if S[sl].startswith("set") else "get"
        n = None
        q = re.search(
            r"eax, \[eax \+ (0xa4|0x13c)\] ; shl eax, (\w+) ; shr eax, (\w+)", t
        )
        r = re.search(
            r"and edx, \w+ ;.*?shl edx, (\w+) ;.*?or \[eax \+ (0xa4|0x13c)\], edx", t
        )
        r0 = re.search(r"and edx, 1 ; .*or \[eax \+ (0xa4|0x13c)\], edx", t)
        if q:
            b = int(q[3], 0) - int(q[2], 0)
            n = f"get.{q[1]}.{BIT.get(b, b) if q[1] == '0xa4' else f'bit{b}'}"
        elif r:
            b = int(r[1], 0)
            n = f"set.{r[2]}.{BIT.get(b, b) if r[2] == '0xa4' else f'bit{b}'}"
        elif r0:
            n = f"set.{r0[1]}.bit0"
        elif (
            "or [e" in t
            and "0xa4], 4" in t
            or "test [e" in t
            and "0xa4], 4" in t
            or "or b" in t
        ):
            o = [int(z, 0) for z in re.findall(r"\[e.. \+ (0x[0-9a-f]+)\]", t)]
            o = [z for z in dict.fromkeys(o) if 0x10 <= z < 0x90]
            if k == "get":
                n = "get." + "/".join(OFF.get(z, hex(z)) for z in o[:2])
            else:
                n = "set." + "/".join(OFF.get(z, hex(z)) for z in o[:3])
        elif re.search(r"0x1[789a][0-9a-f]\]|0x15[4-9a-f]\]|0x13[89a-f]\]", t):
            o = [int(z, 0) for z in re.findall(r"\[e.. \+ (0x[0-9a-f]+)\]", t)]
            o = [z & ~3 for z in o if z >= 0x100]
            n = k + "." + "/".join(dict.fromkeys(OFF.get(z, hex(z)) for z in o))
        if n:
            S[sl] = n + "<"


rename()
S[0x8C9CF0] = "setDRAWABLE<"
S[0x8C9AB0] = "set.disabled<"
S[0x8C9B90] = "set.highlighted<"
S[0x8C9A70] = "get.disabled<"
NAMES = A.NAMES
NAMES.setdefault(0x4F9630, "TEXT")
RET = {}


def retn(a):
    if a not in RET:
        RET[a] = 0
        b = m.rd(a, 6000) if 0x401000 <= a < 0x542000 else None
        for i in m.md.disasm(b or b"", a):
            if i.mnemonic == "ret":
                RET[a] = int(i.op_str or "0", 0)
                break
    return RET[a]


SUB = {
    "al": "eax",
    "ah": "eax",
    "ax": "eax",
    "bl": "ebx",
    "bh": "ebx",
    "bx": "ebx",
    "cl": "ecx",
    "ch": "ecx",
    "cx": "ecx",
    "dl": "edx",
    "dh": "edx",
    "dx": "edx",
    "si": "esi",
    "di": "edi",
}
REG = ["eax", "ebx", "ecx", "edx", "esi", "edi", "ebp"]


def lit(v):
    if v in NAMES:
        return NAMES[v]
    if 0x542000 <= v < 0x596000:
        s = A.isstr(v)
        if s:
            return s[:100]
    if 0x3C000000 <= v < 0x45000000 or 0xBC000000 <= v < 0xC5000000:
        return f"{struct.unpack('<f', struct.pack('<I', v))[0]:.12g}f"
    return hex(v) if v > 9 else str(v)


TXT = m.rd(0x401000, 0x141000)


def entries(a, e):
    E = {a}
    for q in re.finditer(rb"\xe8", TXT):
        k = q.start()
        t = (
            0x401000
            + k
            + 5
            + struct.unpack("<i", TXT[k + 1 : k + 5].ljust(4, b"\0"))[0]
        )
        if a <= t < e:
            E.add(t)
    for q in re.finditer(rb"(?=(..)[\x40-\x54]\0)", TXT, re.S):
        k = q.start()
        t = struct.unpack("<I", TXT[k : k + 4])[0]
        if (
            a <= t < e
            and TXT[k - 1] in range(0xB8, 0xC0)
            or a <= t < e
            and TXT[k - 1] == 0x68
        ):
            E.add(t)
    return E


def code(a, e):
    """instructions reachable from the entry points; switch tables are followed"""
    I = {}
    SW = {}
    lim = 0
    W = list(entries(a, e))
    fn = set(W)
    by = m.rd(a, e - a)
    while W:
        x = W.pop()
        while a <= x < e and x not in I:
            i = next(m.md.disasm(by[x - a : x - a + 16], x, 1), None)
            if not i:
                break
            I[x] = i
            mn, op = i.mnemonic, i.op_str
            if mn == "cmp" and re.search(r", (0x[0-9a-f]+|\d+)$", op):
                lim = int(op.split(", ")[-1], 0)
            if mn[0] == "j" and op.startswith("0x"):
                W.append(int(op, 16))
            q = re.search(r"\*4 \+ (0x4[0-9a-f]{5})\]", op) if mn == "jmp" else None
            if q:
                t = int(q[1], 16)
                T = []
                while len(T) <= lim:
                    v = m.u32(t + 4 * len(T))
                    if not a <= v < e:
                        break
                    T.append(v)
                    if t + 4 * len(T) in I:
                        break
                SW[x] = T
                W += T
            if mn in ("ret", "jmp", "int3"):
                break
            x += i.size
    return [I[k] for k in sorted(I)], SW, fn


AT = {
    0x2: ("AUTO", "i"),
    0x4: ("active_colour", "i"),
    0x8: ("AUTOSIZE", "i"),
    0x11: ("CLEAR", "i"),
    0x12: ("COLOUR", "iiii"),
    0x13: ("COLOUR_END", "iiii"),
    0x18: ("COLOUR_START", "iiii"),
    0x17: ("COLOUR_OFFSET", "d"),
    0x1B: ("COLOUR_TYPE", "i"),
    0x1C: ("COLOUR_LENGTH", "d"),
    0x1F: ("CB_DRAW", "i"),
    0x20: ("DRAWABLE", "i"),
    0x23: ("FONT_COLOUR", "iiii"),
    0x24: ("FONT_COLOUR_END", "iiii"),
    0x25: ("FONT_COLOUR_START", "iiii"),
    0x26: ("FONT_SCALE", "d"),
    0x27: ("FONT_SCALE_END", "d"),
    0x28: ("FONT_SCALE_START", "d"),
    0x29: ("FONT", "i"),
    0x2E: ("HL_COLOUR", "iiii"),
    0x2F: ("HL_COLOUR_END", "iiii"),
    0x30: ("HL_COLOUR_START", "iiii"),
    0x31: ("HL_FONT_COLOUR", "iiii"),
    0x32: ("HL_FONT_COLOUR_END", "iiii"),
    0x33: ("HL_FONT_COLOUR_START", "iiii"),
    0x37: ("HL_FONT", "i"),
    0x46: ("JUSTIFY_OFFSET", "dd"),
    0x49: ("ID", "i"),
    0x4A: ("PARENT", "i"),
    0x4C: ("POSITION", "dd"),
    0x4D: ("POSITION_END", "dd"),
    0x4E: ("POSITION_OFFSET", "d"),
    0x4F: ("POSITION_START", "dd"),
    0x52: ("POSITION_TYPE", "i"),
    0x53: ("POSITION_LENGTH", "d"),
    0x67: ("SIZE", "dd"),
    0x68: ("SIZE_END", "dd"),
    0x69: ("SIZE_OFFSET", "d"),
    0x6A: ("SIZE_START", "dd"),
    0x6D: ("SIZE_TYPE", "i"),
    0x6E: ("SIZE_LENGTH", "d"),
    0x72: ("STRETCH", "i"),
    0x74: ("TEXT", "i"),
    0x75: ("TEXT_ID", "i"),
    0x77: ("JUSTIFY", "i"),
    0x79: ("WORD_WRAP", "i"),
    0x7A: ("TEXTURE", "i"),
    0x7B: ("TEXINDEX", "i"),
    0x7C: ("CB_ENDCOL", "i"),
    0x7D: ("CB_ENDPOS", "i"),
    0x81: ("POSITION_BOTH", "dd"),
    0x84: ("SIZE_BOTH", "dd"),
    0x87: ("OFFSET_TIME", "d"),
    0x89: ("TIME_LENGTH", "d"),
    0x8B: ("ANIMATION_TYPE", "i"),
    0x8C: ("CB_ALL_ENDS", "i"),
}


def attrs(p):
    """decode the pushed attribute list of ui_object_set / ui_object_create"""
    out = []
    k = 0

    def raw(x):
        q = re.fullmatch(r"(-?[\d.]+(?:e-?\d+)?)f", x)
        return (
            struct.unpack("<I", struct.pack("<f", float(q[1])))[0]
            if q
            else int(x, 0) & 0xFFFFFFFF
        )

    while k < len(p):
        try:
            a = int(p[k], 0)
        except ValueError:
            out.append("?" + p[k])
            break
        k += 1
        if a == 0x21:
            break
        if a not in AT:
            out.append(f"?attr{a:#x} " + ", ".join(p[k : k + 6]))
            break
        n, t = AT[a]
        v = []
        for c in t:
            if c == "i":
                v.append(p[k] if k < len(p) else "?")
                k += 1
            else:
                try:
                    v.append(
                        f"{struct.unpack('<d', struct.pack('<II', raw(p[k]), raw(p[k + 1])))[0]:.9g}"
                    )
                except Exception:
                    v.append(" ".join(p[k : k + 2]))
                k += 2
        out.append(
            f"{n}({', '.join(str(int(x, 0)) if re.fullmatch('0x[0-9a-f]{1,2}', x) else x for x in v)})"
        )
    return " ".join(out)


def lift(a, e):
    L, SW, FN = code(a, e)
    tg = {
        int(i.op_str, 16)
        for i in L
        if i.mnemonic[0] == "j" and i.op_str.startswith("0x")
    } | {t for T in SW.values() for t in T}
    R = {}
    init = lambda: {r: r for r in REG}
    R = init()
    fp = []
    esp = 0
    st = {}
    D = {}
    out = lambda x, s: print(f"{x:x}  {s}")

    def flush(x):
        for r in REG:
            if R[r] != r and r != "eax" and shown.get(r) != R[r]:
                out(x, f"    {r} = {R[r]}")
                shown[r] = R[r]
        if R["eax"] != "eax":
            out(x, f"    eax = {R['eax']}")
        R.update(init())

    def addr(s, w):
        s = s.strip()
        q = re.fullmatch(r"(0x[0-9a-f]+)", s)
        if q:
            v = int(q[1], 16)
            if v in NAMES:
                return NAMES[v]
            if 0x542000 <= v < 0x596000 and w in "fd":
                b = m.rd(v, 8)
                if v < 0x55F000:
                    return f"{struct.unpack('<d' if w == 'd' else '<f', b[: 8 if w == 'd' else 4])[0]!r}"
            return f"[{v:x}]"
        if "esp" in s:
            q = re.fullmatch(r"esp(?: ([+-]) (0x[0-9a-f]+|\d+))?", s)
            if q:
                o = (int(q[2], 0) * (1 if q[1] == "+" else -1) if q[2] else 0) + esp
                return f"L{o:x}" if o < 0 else f"arg{o:x}"
        return "[" + re.sub(r"\b(e[a-ds][xip])\b", lambda q: R.get(q[1], q[1]), s) + "]"

    def val(o):
        o = o.strip()
        q = re.match(r"(?:(byte|word|dword|qword|xword) ptr )?(?:\w\w:)?\[(.*)\]$", o)
        if q:
            t = addr(q[2], " ")
            if t in st:
                return st[t]
            return (
                t
                if q[1] == "dword"
                else {"byte": "b", "word": "w", "qword": "d"}.get(q[1], "") + t
            )
        if o in R:
            return R[o]
        if o in SUB:
            v = R[SUB[o]]
            return v if v[0] not in "e" and o[1] != "h" else f"{o}"
        try:
            return lit(int(o, 0) & 0xFFFFFFFF)
        except ValueError:
            return o

    def fval(o):
        q = re.match(r"(dword|qword|word|xword) ptr \[(.*)\]", o)
        if not q:
            return o
        t = addr(q[2], "d" if q[1] == "qword" else "f")
        return st.get(t, t)

    def P(x):
        return (
            f"({x})"
            if re.search(r" [-+*/] ", x)
            and not (x[0] == "(" and x[-1] == ")" and x.count("(") == 1)
            else x
        )

    k = 0
    pend = []
    cmpv = ""
    last = {}
    shown = {}
    for k, i in enumerate(L):
        x, mn, op = i.address, i.mnemonic, i.op_str
        if x in FN:
            R = init()
            st.clear()
            esp = 0
            pend = []
            fp = []
            shown.clear()
            print(f"\n#### {x:x} {NAMES.get(x, '')}")
        if x in tg:
            flush(x)
            st.clear()
            esp = D.get(x, esp)
            print(f"{x:x}:")
        ops = [o for o in re.split(r", (?![^\[]*\])", op)] if op else []
        if mn == "push":
            esp -= 4
            pend.append(val(ops[0]))
            continue
        if mn == "pop":
            esp += 4
            if pend:
                pend.pop()
            if ops[0] in R:
                R[ops[0]] = ops[0] if ops[0] != "eax" else "eax"
            continue
        if mn == "mov":
            d, s = ops
            if d in R:
                R[d] = val(s)
                continue
            if d in SUB:
                v = val(s)
                r = SUB[d]
                if d[1] in "lx":
                    R[r] = v if v[:1] not in "e" else f"{d}:{v}"
                else:
                    out(x, f"{d} = {v}")
                continue
            q = re.match(r"(\w+) ptr (?:\w\w:)?\[(.*)\]", d)
            if not q:
                continue
            t = addr(q[2], " ")
            v = val(s)
            if t[0] in "La":
                st[t] = v
            else:
                out(x, f"{q[1][0] if q[1] != 'dword' else ''}{t} = {v}")
            continue
        if mn in ("movsx", "movzx"):
            R[ops[0]] = f"{mn[3:]}({val(ops[1])})" if ops[0] in R else ops[0]
            continue
        if mn == "lea":
            q = re.search(r"\[(.*)\]", ops[1])
            t = addr(q[1], " ")
            R[ops[0]] = "&" + t if t[0] != "[" else t[1:-1]
            if ops[0] == ops[1]:
                pass
            continue
        if mn == "xor" and ops[0] == ops[1]:
            if ops[0] in R:
                R[ops[0]] = "0"
            continue
        if mn in ("add", "sub") and ops[0] == "esp":
            n = int(ops[1], 0)
            n = n - (1 << 32) if n >> 31 else n
            n *= 1 if mn == "add" else -1
            esp += n
            if n > 0:
                pend = pend[: -n // 4] if n // 4 <= len(pend) else []
            else:
                pend += ["?"] * (-n // 4)
            continue
        o2 = {
            "add": "+",
            "sub": "-",
            "and": "&",
            "or": "|",
            "xor": "^",
            "shl": "<<",
            "shr": ">>",
            "sar": ">>s",
            "imul": "*",
        }
        if mn in o2 or mn in ("inc", "dec", "neg"):
            if mn in ("inc", "dec"):
                ops = [ops[0], "1"]
                c = "+" if mn == "inc" else "-"
            elif mn == "neg":
                ops = [ops[0], "-1"]
                c = "*"
            else:
                c = o2[mn]
            v = (
                f"{P(val(ops[-2] if len(ops) == 3 else ops[0]))} {c} {P(val(ops[-1]))}"
                if len(ops) > 1
                else f"mul {val(ops[0])}"
            )
            if ops[0] in R:
                R[ops[0]] = v
            else:
                out(x, f"{ops[0] if ops[0] in SUB else val(ops[0])} = {v}")
            cmpv = v + " ? 0"
            continue
        if mn in ("test", "cmp"):
            u, v = val(ops[0]), val(ops[1])
            cmpv = f"{u} ? {'0' if mn == 'test' and u == v else ('&' if mn == 'test' else '') + v}"
            continue
        if x in SW:
            flush(x)
            out(
                x,
                f"switch ({op}) " + " ".join(f"{n}:{t:x}" for n, t in enumerate(SW[x])),
            )
            [D.setdefault(t, esp) for t in SW[x]]
            continue
        if (
            mn == "call"
            or mn == "jmp"
            and (not op.startswith("0x") or not a <= int(op, 16) < e)
        ):
            q = re.search(r"\*4 \+ (0x8c[0-9a-f]{4})\]", op) or re.search(
                r"\[e.. \+ (0x8c[0-9a-f]{4})\]", op
            )
            n = 0
            if q and int(q[1], 16) in S:
                sl = int(q[1], 16)
                f = S[sl].split("<")[0]
                n = retn(m.u32(sl + 12))
                ui = 1
            elif op.startswith("0x"):
                t = int(op, 16)
                f = NAMES.get(t, f"{t:x}")
                n = retn(t)
                f += "" if t not in NAMES else ""
            else:
                f = "*" + val(op)
            if (
                not n
                and k + 1 < len(L)
                and L[k + 1].mnemonic == "add"
                and L[k + 1].op_str.startswith("esp")
            ):
                va = int(L[k + 1].op_str.split(",")[1], 0) // 4
            else:
                va = 0
            sa = pend[::-1][: max(n // 4, va)]
            if op in ("0x480e00", "0x480e50"):
                z = pend[::-1]
                sa = [z[0] if z else "", attrs(z[1:])]
            if n:
                pend = pend[: len(pend) - n // 4]
                esp += n
            if f in ("assert_at", "assert_msg") and f == "assert_at":
                continue
            if f in ("TEXT", "text_by_id") and re.fullmatch(
                r"0x[0-9a-f]+|\d+", R["eax"]
            ):
                v = int(R["eax"], 0)
                try:
                    R["eax"] = f"T[{v:#x} {X.T.get(X.name(v))!r}]"
                except Exception:
                    R["eax"] = f"T[{v:#x}]"
                continue
            ar = {r: R[r] for r in ("eax", "edx", "ebx", "ecx")}
            ks = [r for r in ar if r == "eax" or ar[r] != last.get(r) and ar[r] != r]
            ar = ", ".join(ar[r] if r == "eax" else f"{r[1]}:{ar[r]}" for r in ks)
            last = dict(R)
            s = f"{f}({ar}" + (" | " + ", ".join(sa) if sa else "") + ")"
            for r in REG:
                if r != "eax" and len(R[r]) > 60:
                    out(x, f"    {r} = {R[r]}")
                    R[r] = r
            if mn == "jmp":
                out(x, "TAIL " + s)
                R.update(init())
                continue
            nx = L[k + 1 : k + 4]
            st0 = [
                y
                for y in nx
                if y.mnemonic
                in ("fstp", "fst", "fmul", "fadd", "fsub", "fcomp", "fdiv")
            ]
            out(x, f"r{x & 0xFFFF:x} = " + s)
            R["eax"] = f"r{x & 0xFFFF:x}"
            fpret = R["eax"]
            if not fp and any(
                y.mnemonic
                in (
                    "fstp",
                    "fst",
                    "fmul",
                    "fadd",
                    "fsub",
                    "fsubr",
                    "fdivr",
                    "fcomp",
                    "fdiv",
                    "fld1",
                )
                and "st" not in y.op_str
                for y in nx[:2]
            ):
                fp.append("F" + R["eax"])
            continue
        if mn == "jmp":
            flush(x)
            D[int(op, 16)] = esp
            out(x, f"goto {op[2:]}")
            continue
        if mn[0] == "j":
            t = int(op, 16)
            D[t] = esp
            flush(x)
            out(x, f"if ({cmpv}) {mn} {op[2:]}")
            continue
        if mn == "ret":
            out(x, f"return {R['eax']}\n")
            R = init()
            st.clear()
            fp = []
            pend = []
            esp = 0
            continue
        if mn[0] == "f":
            if mn in ("fld", "fild"):
                if op.startswith("st("):
                    n = int(op[3])
                    fp.append(fp[-1 - n] if n < len(fp) else "?")
                else:
                    fp.append(("int " if mn == "fild" else "") + fval(op))
            elif mn == "fld1":
                fp.append("1.0")
            elif mn == "fldz":
                fp.append("0.0")
            elif mn in ("fstp", "fst", "fistp"):
                v = fp[-1] if fp else "ST0"
                if op.startswith("st"):
                    n = int(op[3]) if "(" in op else 0
                    if n < len(fp):
                        fp[-1 - n] = v
                else:
                    q = re.match(r"(\w+) ptr \[(.*)\]", op)
                    t = addr(q[2], " ")
                    if t[0] in "La":
                        st[t] = P(v)
                    if t == "L%x" % -(-esp) or t[0] == "L" and esp == -int(t[2:], 16):
                        if pend:
                            pend[-1] = v
                        if q[1] == "qword" and len(pend) > 1:
                            pend.pop()
                            pend[-1] = v
                            pend.append("hi")
                    if t[0] not in "La":
                        out(x, f"{t} = {'(int)' if mn == 'fistp' else ''}{v}")
                if mn != "fst" and fp:
                    fp.pop()
            elif mn in (
                "fadd",
                "fmul",
                "fsub",
                "fdiv",
                "fsubr",
                "fdivr",
                "fiadd",
                "fimul",
                "fidiv",
                "fisub",
                "faddp",
                "fmulp",
                "fsubp",
                "fdivp",
                "fsubrp",
                "fdivrp",
                "fidivr",
                "fisubr",
            ):
                c = (
                    {"a": "+", "m": "*", "s": "-", "d": "/"}[mn.lstrip("fi")[0]]
                    if mn[1] != "i"
                    else {"a": "+", "m": "*", "s": "-", "d": "/"}[mn[2]]
                )
                rev = "r" in mn[4:] and mn.rstrip("p").endswith("r")
                if "ptr" in op:
                    v = fval(op)
                    u = fp.pop() if fp else "ST0"
                    u, v = (v, u) if rev else (u, v)
                    fp.append(f"{P(u)} {c} {P(v)}")
                else:
                    r_ = re.findall(r"st\((\d)\)", op)
                    n = int(r_[0]) if r_ else 1
                    n = max(n, 1)
                    while len(fp) <= n:
                        fp.insert(0, "ST?")
                    if mn.endswith("p") or op.startswith("st("):
                        u, v = fp[-1 - n], fp[-1]
                        u, v = (v, u) if rev else (u, v)
                        fp[-1 - n] = f"{P(u)} {c} {P(v)}"
                        if mn.endswith("p"):
                            fp.pop()
                    else:
                        u, v = fp[-1], fp[-1 - n]
                        u, v = (v, u) if rev else (u, v)
                        fp[-1] = f"{P(u)} {c} {P(v)}"
            elif mn in ("fchs", "fabs", "fsin", "fcos", "fsqrt", "frndint"):
                fp.append(f"{mn[1:]}({fp.pop() if fp else 'ST0'})")
            elif mn == "fxch":
                n = int(op[3]) if op else 1
                while len(fp) <= n:
                    fp.insert(0, "ST?")
                fp[-1], fp[-1 - n] = fp[-1 - n], fp[-1]
            elif mn.startswith("fcom") or mn.startswith("fucom") or mn == "ftst":
                u = fp[-1] if fp else "ST0"
                v = (
                    fval(op)
                    if "ptr" in op
                    else (fp[-2] if len(fp) > 1 else "?")
                    if mn != "ftst"
                    else "0"
                )
                cmpv = f"F {u} ? {v}"
                fc = cmpv
                for _ in range(mn.count("p")):
                    fp and fp.pop()
            elif mn in ("fnstsw", "fstsw", "fldcw", "fnstcw", "fwait", "wait"):
                pass
            else:
                out(x, f"{mn} {op}")
            continue
        if mn == "sahf":
            cmpv = fc
            continue
        if mn in ("nop", "cld"):
            continue
        flush(x) if mn.startswith("rep") else 0
        out(x, f"! {mn} " + ", ".join(val(o) if n_ else o for n_, o in enumerate(ops)))
        if ops and ops[0] in R:
            R[ops[0]] = ops[0]
        if mn in ("cdq",):
            R["edx"] = "edx"
        if mn in ("idiv", "div"):
            R["eax"], R["edx"] = f"{R['eax']}/{ops[0]}", f"{R['eax']}%{ops[0]}"


if __name__ == "__main__":
    lift(int(argv[1], 16), int(argv[2], 16))
