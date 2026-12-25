#!/usr/bin/env python3
"""Second, independent check of save-profile.md on snap_race0 (original code in emu.py): cup and challenge result storage, rating, profile_reset
fields and draws, load of damaged files (missing, swapped, unknown, truncated chunks), and the file writer's return value.
Run with ~/.local/share/fr3-tools/venv/bin/python"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")

e = Emu(R + "/artifacts/reference/snap_race0")


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def i32(a):
    return struct.unpack("<i", e.r(a, 4))[0]


def f32(a):
    return struct.unpack("<f", e.r(a, 4))[0]


def wr(a, b):
    e.u.mem_write(a, bytes(b))


def w(a, v):
    return wr(a, struct.pack("<I", v & 0xFFFFFFFF))


P = 0x8D9960
S = 0x1DC
e.hook(0x40B6E0, lambda e: e.alloc(e.reg("edx")))
e.hook(0x40B7A0, lambda e: None)  # the game's heap calls Windows


def swpr(
    e,
):  # swprintf(buffer, count, text): only plain texts are used here ("DEFAULT", "FR3")
    a, n, f = struct.unpack("<3I", e.r(e.reg("esp") + 4, 12))
    t = b""
    while (c := e.r(f + len(t), 2)) != b"\0\0" and len(t) < 2 * n - 2:
        assert c != b"%\0"
        t += c
    wr(a, t + b"\0\0")
    return len(t) // 2


# --- cup results: every place is kept if lower than the stored one or if none is stored
w(0x8D9830, 0)
cr = u(P + 0xAC)
hr = u(P + 0xB0)
wr(cr, bytes(60))
o = []
for place in (5, 6, 4, 2, 3, 1):
    e.call(0x4A26D0, eax=1, edx=place)
    o.append((place, i32(cr + 4)))
print("cup result after place", o)
wr(hr, bytes(592))
o = []
for d in (1, 3, 2):
    e.call(0x4A2710, eax=5, edx=d)
    o.append((d, i32(hr + 20)))
print("challenge result after difficulty", o)
e.call(0x4A22A0)
print(
    "points, rating with cup 1 first and one HARD challenge",
    i32(P + 0xBC),
    i32(P + 0xC0),
)
e.hook(0x401B80, swpr)
# --- reset: what it writes and what it leaves
for slot in (0, 2):
    b = P + slot * S
    keep = {k: u(b + k) for k in (0xAC, 0xB0, 0xF8, 0xFC, 0x1A8)}
    for k in range(0, S, 4):
        if k not in keep:
            w(b + k, 0x5A5A5A5A)
    w(b + 0xB4, 148)
    w(b + 0xB8, 15)
    w(0x592620, 1)
    au = [i32(P + s * S) for s in range(3)]
    for s in range(3):
        w(P + s * S, 0)
    e.call(0x4A0A70, eax=slot)
    n = 0
    x = 1
    end = u(0x592620)
    while x != end and n < 20000:
        x = (x * 0x41C64E6D + 0x3039) & 0xFFFFFFFF
        n += 1
    left = [hex(k) for k in range(0, S, 4) if u(b + k) == 0x5A5A5A5A]
    print(
        "reset slot",
        slot,
        "draws",
        n,
        "end seed",
        hex(end),
        "words untouched",
        left,
        "autosave of slots",
        [i32(P + s * S) for s in range(3)],
    )
    print(
        "  volumes",
        [round(f32(b + 0x104 + 4 * k), 3) for k in range(1, 6)],
        "skill",
        i32(b + 0x88),
        "units",
        i32(b + 0xF4),
    )
# --- chunks: write with the original writer, damage, read back with the original reader
n = u(0x592658)
T = [
    (u(0x8E1D40 + 12 * k), u(0x8E1D44 + 12 * k), i32(0x8E1D48 + 12 * k))
    for k in range(n)
]
size = 28 + sum(8 + z for _, z, _ in T)
print("chunks", n, "file size", size, "hash", hex(u(0x592654)))
buf = 0x90000000
e.u.mem_map(buf, 0x100000)
H = buf + 4


def head():
    e.call(0x4F7D00, eax=H)


wr(buf, bytes(0x60000))
head()
print(
    "header words",
    [hex(u(H + 4 * k)) for k in range(5)],
    "data pointer - buffer",
    u(H + 16) - buf,
)
e.call(0x4F7F00, eax=H, edx=1)
r = e.call(0x4F89F0, eax=H, edx=1)
good = e.r(buf, size)
print("writer returned", r.eax, "+ 4 + 24 =", r.eax + 28)
FILE = [b""]


def rd(
    e,
):  # stands for 40c480: the file's bytes go to the buffer in ECX, the length is returned; 0x20018 (patched by the plugin) on the stack
    wr(e.reg("ecx"), FILE[0][: struct.unpack("<I", e.r(e.reg("esp") + 4, 4))[0]])
    return len(FILE[0])


e.hook(0x40C480, rd, pop=4)


def load(data):
    """whole load (4f84a0, with the plugin's patches): result and the indices of the registered chunks that were read"""
    for a, z, _ in T:
        wr(a, b"\xee" * min(z, 4))
    e.heap = e.base + 0x800000
    FILE[0] = data
    r = e.call(0x4F84A0, ecx=1)
    return r.eax, [
        k for k, (a, z, _) in enumerate(T) if e.r(a, min(z, 4)) != b"\xee" * min(z, 4)
    ]


def body(ch):
    return good[:28] + b"".join(ch)


C = []
q = 28
for _, z, _ in T:
    C.append(good[q : q + 8 + z])
    q += 8 + z


def show(t, r):
    m = sorted(set(range(n)) - set(r[1]))
    print(t, "returned", r[0], "chunks not read", len(m), m[:6])


show("whole file", load(good))
show("chunk 1 missing", load(body(C[:1] + C[2:])))
show("last chunk missing", load(body(C[:-1])))
show("chunks 10 and 11 swapped", load(body(C[:10] + [C[11], C[10]] + C[12:])))
show(
    "unknown chunk in front", load(body([struct.pack("<iI", 12345, 8) + bytes(8)] + C))
)
show("reversed order", load(body(C[::-1])))
show("cut after chunk 40", load(body(C[:41])))
show("hash wrong", load(good[:24] + b"\0" * 4 + good[28:]))
show("empty file", load(b""))
