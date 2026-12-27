#!/usr/bin/env python3
"""Symbolic listing: registers and the x87 stack are tracked so every float store prints as one expression in the
exact evaluation order.  physics-core_sym.py ADDR...   vNN = [ebp-0xNN], aNN = stack argument, S = stored to memory as f32."""

import pickle
import re
import struct
import sys
import os
import bisect

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
dec, asm, ref = pickle.load(open(R + "/artifacts/reference/ghidra/idx.pkl", "rb"))
E = open(R + "/game/fr3.exe", "rb").read()
SEC = [
    (0x401000, 0x400, 0x140600),
    (0x542000, 0x140A00, 0x1400),
    (0x544000, 0x141E00, 0x57800),
    (0x8FE000, 0x199600, 0x16800),
]


def off(va):
    return next((o + va - v for v, o, s in SEC if v <= va < v + s), None)


N = {}
for line in open(R + "/docs/original/names.tsv"):
    p = line.rstrip("\n").split("\t")
    if len(p) > 1:
        N[int(p[0], 16)] = p[1]
s = sorted(asm)
REG = ["EAX", "EBX", "ECX", "EDX", "ESI", "EDI"]
low = {
    "AL": "EAX",
    "BL": "EBX",
    "CL": "ECX",
    "DL": "EDX",
    "AX": "EAX",
    "BX": "EBX",
    "CX": "ECX",
    "DX": "EDX",
    "SI": "ESI",
    "DI": "EDI",
    "AH": "EAX",
    "BH": "EBX",
    "CH": "ECX",
    "DH": "EDX",
}


def num(h):
    return struct.unpack("<i", struct.pack("<I", int(h, 0) & 0xFFFFFFFF))[0]


def fimm(v):
    if v == 0:
        return "0"
    f = struct.unpack("<f", struct.pack("<I", v))[0]
    return f"{v:#x}" + (f"({f:.9g}f)" if 1e-8 < abs(f) < 1e9 else "")


def strip(x):
    x = re.sub(r"\{[^}]*\}", "", x)
    while True:
        y = re.sub(r"\[[^\[\]]*\]", "\1", x)
        if y == x:
            return re.sub("\1+", "[]", y)
        x = y


def show(a):
    lines = asm[a]
    print(f"\n=== {a:08x} {N.get(a, '')}")
    tg = {}
    for line in lines:
        for h in re.findall(r" J\w+ 0x([0-9a-f]{8})", line):
            tg.setdefault(int(h, 16), []).append(int(line[:8], 16))
    regs = {r: r.lower() for r in REG}
    st = []
    saved = {}
    push = []
    dead = False

    def sub(e):  # address expression
        m = re.fullmatch(r"EBP( \+ -?0x[0-9a-f]+)?", e)
        if m:
            v = 0 if not m[1] else -int(m[1][6:], 16) if "-" in m[1] else num(m[1][3:])
            return f"v{-v:x}" if v < 0 else f"a{v:x}"

        def rr(m):
            x = regs[m[0]]
            return x if re.fullmatch(r"[\w.@\[\]+]+", x) else f"({x})"

        e = (
            re.sub(r"\b(E[ABCD]X|E[SD]I)\b", rr, e)
            .replace(" + ", "+")
            .replace("+0x0", "+0x0")
        )
        e = re.sub(r"\+-0x", "-0x", e)
        return e

    def mem(t):
        m = re.search(r"\[(.*)\]", t)
        e = m[1]
        f = (
            "b:"
            if "byte" in t
            else "w:"
            if "word" in t and "dword" not in t and "qword" not in t
            else "d:"
            if "double" in t or "qword" in t
            else ""
        )
        q = sub(e)
        g = re.fullmatch(r"0x([0-9a-f]+)", e)
        if g:
            v = int(g[1], 16)
            n = N.get(v, f"g_{v:06x}")
            if 0x544000 <= v < 0x591000 and off(v):
                b = E[off(v) : off(v) + 8]
                n += (
                    "{%r}" % struct.unpack("<d", b)[0]
                    if f == "d:"
                    else "{%.9g}" % struct.unpack("<f", b[:4])[0]
                )
            return f + n
        if "EBP" in e and q[0] in "va" and re.fullmatch(r"[va][0-9a-f]+", q):
            return f + q
        return f + "[" + q + "]"

    def val(t):
        t = t.strip()
        if "[" in t:
            return mem(t)
        if t in regs:
            return regs[t]
        if t in low:
            return f"{t.lower()}:{regs[low[t]]}"
        if re.fullmatch(r"-?0x[0-9a-f]+", t):
            return fimm(num(t) & 0xFFFFFFFF) if not t.startswith("-") else t
        return t.lower()

    def out(x):
        print(f"  {ad:06x} {x}")

    def age(
        m,
    ):  # a stored-over cell still referenced from the FPU stack / a register is the OLD value: mark it with ~
        q = (
            re.compile(r"(?<![\w\[&])" + re.escape(m) + r"(?![\w~])")
            if re.fullmatch(r"\w+", m)
            else re.compile(re.escape(m) + r"(?!~)")
        )
        for i, e in enumerate(st):
            st[i] = q.sub(m + "~", e)
        for r in REG:
            regs[r] = q.sub(m + "~", regs[r])

    for line in lines:
        ad = int(line[:8], 16)
        by = line.split()[1]
        t = re.sub(r"^\S+\s+\S+\s+", "", line).strip()
        t = t.replace("float ptr", "dword ptr")
        op, _, rest = t.partition(" ")
        args = [x for x in re.split(r",(?![^\[]*\])", rest)] if rest else []
        if ad in tg:
            back = any(x > ad for x in tg[ad])
            inc = [saved[x] for x in tg[ad] if x in saved] + (
                [] if dead else [(dict(regs), list(st))]
            )
            if inc:
                new = {}
                for r in REG:
                    vs = {x[0][r] for x in inc}
                    new[r] = vs.pop() if len(vs) == 1 and not back else r.lower()
                st = list(inc[0][1])
                note = "; ".join(
                    f"{r.lower()}<-{'|'.join(sorted({x[0][r] for x in inc}))}"
                    for r in REG
                    if new[r] == r.lower()
                    and {x[0][r] for x in inc} != {r.lower()}
                    and all(len(x[0][r]) < 40 for x in inc)
                )
                regs = new
            else:
                note = ""
            print(
                f"L{ad:06x}:"
                + ("  (loop)" if back else "")
                + ("  {" + note + "}" if note else "")
            )
            dead = False
        o0 = int(by[:2], 16)
        if op[0] == "F" and op not in ("FNSTSW",):
            b0 = o0
            m1 = int(by[2:4], 16) if len(by) > 3 else 0
            r1 = (m1 >> 3) & 7
            ismem = m1 < 0xC0 and b0 != 0x9B

            def P(x):
                return (
                    x
                    if re.fullmatch(r"[\w.:{}@-]*(\[\])?|-?(sqrt|abs)\(\)", strip(x))
                    and not re.search(r".-", strip(x))
                    else f"({x})"
                )

            def B(k, x, y, P=P):
                return [
                    f"{P(x)}+{P(y)}",
                    f"{P(x)}*{P(y)}",
                    None,
                    None,
                    f"{P(x)}-{P(y)}",
                    f"{P(y)}-{P(x)}",
                    f"{P(x)}/{P(y)}",
                    f"{P(y)}/{P(x)}",
                ][k]

            try:
                if op == "FWAIT":
                    continue
                if ismem:
                    m = mem(rest)
                    if b0 == 0xD9 and r1 == 0 or b0 == 0xDD and r1 == 0:
                        st.append(m)
                    elif b0 in (0xDB, 0xDF) and r1 in (0, 5):
                        st.append(f"(int){m}")
                    elif rest.endswith("[ESP]") and b0 in (0xD9, 0xDD) and r1 == 3:
                        push.append(f"{m[:-5]}S({st.pop()})")
                    elif b0 in (0xD9, 0xDD) and r1 in (2, 3):
                        out(f"{m} =S {st[-1]}")
                        st.pop() if r1 == 3 else None
                        age(m)
                    elif b0 in (0xDB, 0xDF) and r1 in (2, 3, 7):
                        out(f"{m} =int {st[-1]}")
                        st.pop() if r1 != 2 else None
                    elif b0 in (0xD8, 0xDC, 0xDA):
                        if b0 == 0xDA:
                            m = f"(int){m}"
                        if r1 in (2, 3):
                            out(f"fcmp {st[-1]} ? {m}")
                            st.pop() if r1 == 3 else None
                        else:
                            st[-1] = B(r1, st[-1], m)
                    else:
                        out("?? " + t)
                else:
                    k = m1 & 7
                    if b0 == 0xD9:
                        if m1 < 0xC8:
                            st.append(st[-1 - k])
                        elif m1 < 0xD0:
                            st[-1], st[-1 - k] = st[-1 - k], st[-1]
                        elif op == "FLD1":
                            st.append("1")
                        elif op == "FLDZ":
                            st.append("0")
                        elif op.startswith("FLD"):
                            st.append(op[3:].lower())
                        elif op == "FCHS":
                            st[-1] = f"-{P(st[-1])}"
                        elif op == "FABS":
                            st[-1] = f"abs({st[-1]})"
                        elif op == "FSQRT":
                            st[-1] = f"sqrt({st[-1]})"
                        elif op in ("FSIN", "FCOS", "FRNDINT"):
                            st[-1] = f"{op.lower()}({st[-1]})"
                        elif op == "FPATAN":
                            y = st.pop()
                            st[-1] = f"atan2({st[-1]},{y})"
                        elif op == "FPTAN":
                            st[-1] = f"tan({st[-1]})"
                            st.append("1")
                        elif op == "FSINCOS":
                            x = st.pop()
                            st += [f"sin({x})", f"cos({x})"]
                        else:
                            out("?? " + t)
                    elif b0 == 0xD8:
                        if r1 in (2, 3):
                            out(f"fcmp {st[-1]} ? {st[-1 - k]}")
                            st.pop() if r1 == 3 else None
                        else:
                            st[-1] = B(r1, st[-1], st[-1 - k])
                    elif b0 in (0xDC, 0xDE):
                        if m1 == 0xD9:
                            out(f"fcmp {st[-1]} ? {st[-2]}")
                            st.pop()
                            st.pop()
                        else:
                            x, y = st[-1 - k], st[-1]
                            q = {0: 0, 1: 1, 4: 5, 5: 4, 6: 7, 7: 6}[r1]
                            st[-1 - k] = B(q, x, y)
                            if b0 == 0xDE:
                                st.pop()
                    elif b0 == 0xDD and r1 in (2, 3):
                        st[-1 - k] = st[-1]
                        st.pop() if r1 == 3 else None
                    elif b0 == 0xDD and r1 in (4, 5):
                        out(f"fcmp {st[-1]} ? {st[-1 - k]}")
                        st.pop() if r1 == 5 else None
                    else:
                        out("?? " + t)
            except IndexError:
                out("FPU-UNDERFLOW " + t)
                st = st or ["st?"]
            if st and len(st[-1]) > 330:
                n = f"E{ad:x}"
                out(f"{n} := {st[-1]}")
                st[-1] = n
            continue
        if op in ("FNSTSW", "SAHF", "CLD"):
            continue
        if op == "MOV" or op == "LEA":
            d, v = args
            x = (
                (
                    "&" + mem(v)
                    if re.fullmatch(r".*\[EBP.*", v)
                    else sub(re.search(r"\[(.*)\]", v)[1])
                )
                if op == "LEA"
                else val(v)
            )
            if d in regs:
                regs[d] = (
                    x
                    if len(x) < 90
                    else (out(f"{d.lower()}.{ad:x} = {x}") or f"{d.lower()}.{ad:x}")
                )
            elif d in low:
                regs[low[d]] = (
                    f"{regs[low[d]]}<{d.lower()}={x}>" if regs[low[d]] != "0" else x
                )
            elif d in ("ESP", "EBP"):
                pass
            else:
                out(f"{mem(d)} = {x}")
                age(mem(d))
        elif (
            op in ("ADD", "SUB", "IMUL", "AND", "OR", "XOR", "SHL", "SHR", "SAR")
            and args[0] in regs
        ):
            d = args[0]
            if op in ("XOR", "SUB") and args[1] == d:
                regs[d] = "0"
                continue
            if op == "IMUL" and len(args) == 3:
                x = f"({val(args[1])})*{args[2]}"
            else:
                y = val(args[1]) if len(args) > 1 else "?"
                y = re.sub(r"\(.*f\)$", "", y)
                x = f"{regs[d]}{ {'ADD': '+', 'SUB': '-', 'IMUL': '*', 'AND': '&', 'OR': '|', 'XOR': '^', 'SHL': '<<', 'SHR': '>>u', 'SAR': '>>'}[op] }{y}"
            regs[d] = (
                x
                if len(x) < 70
                else (out(f"{d.lower()}.{ad:x} = {x}") or f"{d.lower()}.{ad:x}")
            )
        elif op in ("INC", "DEC") and args[0] in regs:
            regs[args[0]] += "+1" if op == "INC" else "-1"
        elif op == "NEG" and args[0] in regs:
            regs[args[0]] = f"-({regs[args[0]]})"
        elif op in ("MOVSX", "MOVZX"):
            regs[args[0]] = ("sx " if op == "MOVSX" else "zx ") + val(args[1])
        elif op == "PUSH":
            if ad - a < 14 or rest == "EBP":
                continue
            push.append(val(rest))
        elif op == "POP":
            continue
        elif op == "CALL":
            g = re.fullmatch(r"0x([0-9a-f]+)", rest)
            v = int(g[1], 16) if g else 0
            out(f"CALL {N.get(v, '')}_{v:06x}" if g else f"CALL {val(rest)}")
            print(
                f"           (eax={regs['EAX']}, edx={regs['EDX']}, ebx={regs['EBX']}, ecx={regs['ECX']}"
                + (", stack=" + " | ".join(reversed(push)) if push else "")
                + (f", FPU={st}" if st else "")
                + ")"
            )
            push = []
            regs["EAX"] = f"ret{ad:x}"
            if v in RETF:
                st.append(f"f{ad:x}")
        elif op[0] == "J":
            v = re.fullmatch(r"0x([0-9a-f]+)", rest)
            bk = v and int(v[1], 16) <= ad
            out(
                f"{op} {'L%06x' % int(v[1], 16) if v else val(rest)}"
                + (
                    "   {"
                    + "; ".join(
                        f"{r.lower()}:={regs[r]}"
                        for r in REG
                        if regs[r] != r.lower() and len(regs[r]) < 40
                    )
                    + "}"
                    if bk
                    else ""
                )
            )
            saved[ad] = (dict(regs), list(st))
            dead = op == "JMP"
        elif op == "RET":
            out(t + (f"   FPU={st}" if st else "") + f"  eax={regs['EAX']}")
            dead = True
            st = []
            push = []
        elif op in ("CMP", "TEST"):
            out(f"{op.lower()} {val(args[0])} , {val(args[1])}")
        elif op.startswith("MOVSD"):
            out(f"movs [{regs['EDI']}] <- [{regs['ESI']}]")
        elif args and op in ("SUB", "ADD") and args[0] == "ESP":
            pass
        else:
            out("· " + op + " " + ", ".join(val(x) for x in args))
            for x in args[:1]:
                if x in regs:
                    regs[x] = f"{x.lower()}.{ad:x}"


# functions that return a number on the FPU stack
RETF = {0x42B8F0, 0x42B830, 0x534393, 0x5017A0, 0x5013E0, 0x512110, 0x5118A0, 0x534420, 0x511BC0, 0x511C40, 0x511C80}


def raw(
    lo, hi
):  # code that Ghidra missed (jump-table targets): build the listing from objdump
    import subprocess

    o = subprocess.run(
        [
            "objdump",
            "-d",
            "-w",
            "-M",
            "intel",
            f"--start-address={lo}",
            f"--stop-address={hi}",
            R + "/game/fr3.exe",
        ],
        capture_output=True,
        text=True,
    ).stdout
    r = []
    for line in o.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t([0-9a-f ]+?)\s*\t(.*)", line)
        if not m:
            continue
        t = re.sub(r"\s*[#<].*", "", m[3]).strip()
        t = re.sub(r"\b(0x[0-9a-f]+)\b", lambda k: k[1], t)
        op, _, a = t.partition(" ")
        a = a.strip()
        a = re.sub(r"\b(ds|es|ss):(0x[0-9a-f]+)", r"[\2]", a)
        a = re.sub(r"\be([abcd]x|[sd]i|bp|sp)\b", lambda k: k[0].upper(), a)
        a = re.sub(r"\b([abcd][lh])\b", lambda k: k[0].upper(), a)
        a = (
            a.replace("DWORD PTR ", "dword ptr ")
            .replace("BYTE PTR ", "byte ptr ")
            .replace("QWORD PTR ", "qword ptr ")
            .replace("WORD PTR ", "word ptr ")
        )
        a = re.sub(
            r"\[([^\]]*)\]",
            lambda k: (
                "["
                + k[1]
                .replace("-0x", " + -0x")
                .replace("+", " + ")
                .replace("  +  ", " + ")
                .replace(" +  +", " +")
                .strip()
                + "]"
            ),
            a,
        )
        if op[0] == "j" or op == "call":
            a = re.sub(r"^(0x)?([0-9a-f]{6,8})$", lambda k: "0x" + k[2].zfill(8), a)
        r.append(f"{int(m[1], 16):08x}  {m[2].replace(' ', '')}  {op.upper()} {a}")
    return r


if __name__ == "__main__":
    A = sys.argv[1:]
    if A and A[0].startswith("--retf="):
        RETF |= {int(x, 16) for x in A.pop(0)[7:].split(",")}
    for x in A:
        if x.startswith("raw:"):
            lo, hi = (int(y, 16) for y in x[4:].split("-"))
            asm[lo] = raw(lo, hi)
            show(lo)
        elif "-" in x:
            lo, hi = (int(y, 16) for y in x.split("-"))
            [show(a) for a in s if lo <= a < hi]
        else:
            show(s[bisect.bisect_right(s, int(x, 16)) - 1])
