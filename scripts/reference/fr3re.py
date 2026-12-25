#!/usr/bin/env python3
"""Browse the decompiled original fr3.exe (full game).
  fr3re.py f ADDR|NAME [--asm] [--old]   pseudocode (Watcom ABI: args EAX,EDX,EBX,ECX,stack; floats on the stack; float returns ST0)
  fr3re.py x ADDR        callers + every instruction that references ADDR (function or data)
  fr3re.py c ADDR        callees
  fr3re.py s REGEX       strings matching, with address and referencing functions
  fr3re.py m [REGEX]     source modules (from compiled-in __FILE__ strings) -> functions that reference them
  fr3re.py data ADDR N [u8|u32|i32|f32|f64|str]    static data in the exe image
  fr3re.py name ADDR NAME [NOTE...]   record a function/global name in the SHARED names.tsv (used by all agents; do this!)
  fr3re.py names [REGEX]
Caveats: this decompiler drops/renames register args and x87 detail; the --asm listing is authoritative.
A function boundary can be missing (LAB_xxx callbacks): use  fr3re.py asm ADDR COUNT  for raw disassembly.
"""

import sys
import re
import struct
import bisect
import fcntl
import os
import pickle

REPO = os.path.realpath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "../..")
)
S = os.path.realpath(os.environ.get("FR3_REF_ROOT") or REPO + "/artifacts/reference")
G = S + "/ghidra/"
EXE = open(REPO + "/game/fr3.exe", "rb").read()
SEC = [
    (0x401000, 0x400, 0x140600),
    (0x542000, 0x140A00, 0x1400),
    (0x544000, 0x141E00, 0x57800),
    (0x8FE000, 0x199600, 0x16800),
]


def off(va):
    return next((o + va - v for v, o, s in SEC if v <= va < v + s), None)


def vaof(o):
    return next((v + o - f for v, f, s in SEC if f <= o < f + s), None)


NAMES = os.environ.get("FR3_NAMES") or REPO + "/docs/original/names.tsv"


def names():
    d = {}
    if os.path.exists(NAMES):
        for line in open(NAMES):
            p = line.rstrip("\n").split("\t")
            d[int(p[0], 16)] = p[1:]
    return d


def load():
    c = S + "/ghidra/idx.pkl"
    if os.path.exists(c):
        return pickle.load(open(c, "rb"))
    dec = {}
    for k in ("wat", "export"):
        t = open(G + k + "/decompiled.c").read()
        ps = [
            (m.start(), int(m[1], 16))
            for m in re.finditer(r"^/\* ([0-9a-f]{8}) ", t, re.M)
        ]
        dec[k] = {
            a: t[o : (ps[i + 1][0] if i + 1 < len(ps) else len(t))].strip()
            for i, (o, a) in enumerate(ps)
        }
    asm = {}
    cur = None
    for line in open(G + "wat/disassembly.txt"):
        if line[0] == ";":
            cur = int(line.split()[1], 16)
            asm[cur] = []
        elif line.strip():
            asm[cur].append(line.rstrip())
    ref = {}
    for f, ls in asm.items():
        for line in ls:
            for h in re.findall(r"0x([0-9a-f]{6,8})", line[42:]):
                v = int(h, 16)
                if 0x401000 <= v < 0x915000:
                    ref.setdefault(v, []).append((f, line))
    r = (dec, asm, ref)
    pickle.dump(r, open(c, "wb"))
    return r


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    N = names()
    if a[0] == "name":
        with open(NAMES, "a") as f:
            fcntl.flock(f, fcntl.LOCK_EX)
            f.write(f"{int(a[1], 16):08x}\t{a[2]}\t{' '.join(a[3:])}\n")
        return
    if a[0] == "names":
        for k, v in sorted(N.items()):
            if len(a) < 2 or re.search(a[1], " ".join(v), re.I):
                print(f"{k:08x}", *v, sep="\t")
        return
    if a[0] == "data":
        v, n, t = int(a[1], 16), int(a[2], 0), a[3] if len(a) > 3 else "u32"
        o = off(v)
        if t == "str":
            print(EXE[o : o + n].split(b"\0")[0].decode("latin1"))
            return
        f = dict(u8="B", u16="H", u32="I", i32="i", f32="f", f64="d")[t]
        z = struct.calcsize(f)
        print(*struct.unpack(f"<{n}{f}", EXE[o : o + n * z]))
        return
    if a[0] == "asm":
        import subprocess

        v = int(a[1], 16)
        n = int(a[2], 0) if len(a) > 2 else 60
        out = subprocess.run(
            [
                "objdump",
                "-d",
                "-M",
                "intel",
                f"--start-address={v}",
                f"--stop-address={v + n * 8}",
                REPO + "/game/fr3.exe",
            ],
            capture_output=True,
            text=True,
        ).stdout
        print("\n".join(out.splitlines()[6 : 6 + n]))
        return
    dec, asm, ref = load()
    starts = sorted(asm)

    def rn(t):
        return re.sub(
            r"(?<![0-9a-zA-Z])_?(?:FUN|DAT|LAB|PTR_DAT|PTR_LAB|s_\w*?)_([0-9a-f]{8})",
            lambda m: (
                m[0] + f"/*{N[int(m[1], 16)][0]}*/" if int(m[1], 16) in N else m[0]
            ),
            t,
        )

    def nm(v):
        return f"{v:08x} {N.get(v, [''])[0]}"

    def addr(x):
        try:
            return int(x, 16)
        except ValueError:
            return next(k for k, v in N.items() if v[0] == x)

    def fn(v):
        i = bisect.bisect_right(starts, v) - 1
        return starts[i]

    if a[0] == "f":
        v = fn(addr(a[1]))
        print("//", nm(v), *N.get(v, ["", ""])[1:])
        if "--asm" in a:
            print(
                "\n".join(
                    rn(re.sub(r"0x00([4-8][0-9a-f]{5})", r"DAT_00\1", line))
                    for line in asm[v]
                )
            )
        else:
            print(
                rn(
                    dec["export" if "--old" in a else "wat"].get(
                        v, "(no pseudocode; use --asm)"
                    )
                )
            )
    elif a[0] == "x":
        for f, line in ref.get(addr(a[1]), []):
            print(nm(f), "::", line)
    elif a[0] == "c":
        v = fn(addr(a[1]))
        for t in dict.fromkeys(
            int(m[1], 16)
            for line in asm[v]
            if (m := re.search(r"CALL 0x([0-9a-f]+)", line))
        ):
            print(nm(t))
    elif a[0] == "s":
        for m in re.finditer(rb"[\x20-\x7e]{3,}", EXE[0x141E00:]):
            if re.search(a[1], m[0].decode(), re.I):
                v = vaof(m.start() + 0x141E00)
                if v:
                    rs = {f for d in range(4) for f, _ in ref.get(v + d, [])}
                    print(
                        f"{v:08x}",
                        repr(m[0].decode()),
                        "<-",
                        *(nm(f) for f in sorted(rs)),
                    )
    elif a[0] == "m":
        for m in re.finditer(rb"\\fr3\\source\\([\w\\]+\.c)", EXE):
            p = m[1].decode()
            if len(a) > 1 and not re.search(a[1], p, re.I):
                continue
            v = vaof(m.start())
            fs = sorted({f for f, _ in ref.get(v, [])})
            print(p, " ".join(nm(f) for f in fs))


main()
