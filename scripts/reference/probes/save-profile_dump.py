#!/usr/bin/env python3
"""List the SAVEDATA/AUTOSAVE/autosave chunks with the names, ids and memory addresses of the original's chunk table.
usage: save-profile_dump.py [autosave] [--hex] ; names from the exe's strings, address/size/id from a snapshot (snap_race0)."""

import sys
import struct
import json
import os
import re

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
S = R + "/artifacts/reference/"
sys.path.insert(0, R + "/scripts/reference")


class Snap:
    def __init__(s, d):
        s.d = d
        s.i = json.load(open(d + "/index.json"))

    def r(s, a, n):
        for b, size, _ in s.i:
            if b <= a < b + size:
                f = open(f"{s.d}/{b:08x}", "rb")
                f.seek(a - b)
                return f.read(n)
        raise KeyError(hex(a))

    def u(s, a, n=1):
        v = struct.unpack(f"<{n}I", s.r(a, 4 * n))
        return v[0] if n == 1 else v


def h(name, size, idx):
    return sum(c * (i + 1) for i, c in enumerate(name)) - (idx + 1) * size * len(name)


def names():
    b = open(R + "/game/fr3.exe", "rb").read()
    out = {}
    for m in re.finditer(rb"[ -~]{8,}\0", b):
        n = m[0][:-1]
        i = min(
            [
                k
                for k in (
                    n.find(b"&"),
                    n.find(b"driver_prof"),
                    n.find(b"compet"),
                    n.find(b"user_def"),
                    n.find(b"unlocking"),
                )
                if k >= 0
            ],
            default=-1,
        )
        if i >= 0:
            out[n[i:]] = 1
        out[n] = 1
    return [n for n in out if b"[" in n or b"game_settings" in n or b"->" in n]


def parse(p):
    b = open(p, "rb").read()
    hd = struct.unpack("<7I", b[:28])
    o = 28
    c = []
    while o + 8 <= len(b):
        i, n = struct.unpack("<iI", b[o : o + 8])
        c.append((i, n, b[o + 8 : o + 8 + n], o))
        o += 8 + n
    return hd, c, o, len(b)


if __name__ == "__main__":
    a = [x for x in sys.argv[1:] if x[0] != "-"]
    p = a[0] if a else S + "fr3run/SAVEDATA/AUTOSAVE/autosave"
    hd, c, o, n = parse(p)
    print("header", [hex(x) for x in hd], "chunks", len(c), "end", o, "size", n)
    s = Snap(S + "snap_race0")
    cnt = s.u(0x592658)
    tab = [s.u(0x8E1D40 + 12 * i, 3) for i in range(cnt)] if cnt < 1000 else []
    print("registered", cnt, "hash", hex(s.u(0x592654)))
    N = names()
    H = 0
    ok = True
    for k, (i, sz, d, off) in enumerate(c):
        nm = [(m.decode(), j) for m in N for j in range(30) if h(m, sz, j) == i]
        nm or (ok := False)
        if nm:
            b = nm[0][0].encode()
            H += sum(b) + sz * len(b) if k & 1 else sz * len(b) - sum(b)
        ad = tab[k][0] if k < len(tab) and tab[k][2] == i & 0xFFFFFFFF else 0
        if len(d) <= 32:
            v = d.hex(" ", 4)
        else:
            v = d[:64].hex(" ", 4) + "..."
        print(k, off, i, sz, hex(ad), nm[:3], v)
    print(
        "hash rebuilt from names",
        hex(H & 0xFFFFFFFF),
        "file",
        hex(hd[6]),
        "all named",
        ok,
    )
