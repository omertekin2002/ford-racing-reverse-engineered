#!/usr/bin/env python3
"""Tables behind docs/original/ui-front.md: row ids, text ids, constants, key names (FUN_004ca610 under emu.py), slider vectors.
Run: ~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ui-front_tables.py"""

import os
import sys
import struct
import importlib.util

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

H = os.path.dirname(os.path.abspath(__file__))


def imp(n):
    s = importlib.util.spec_from_file_location(n.replace("-", "_"), f"{H}/{n}.py")
    m = importlib.util.module_from_spec(s)
    s.loader.exec_module(m)
    return m


C = imp("ui-front_code")
TX = C.TX


def u32(a):
    return struct.unpack("<I", C.rd(a, 4))[0]


def f32(a):
    return struct.unpack("<f", C.rd(a, 4))[0]


def txt(i):
    return f'{i:#x} {TX.name(i)} "{TX.T.get(TX.name(i))}"'


print(
    "GAMEF text ids 591ca0:",
    *[
        f"\n  {i}: " + (txt(u32(0x591CA0 + 4 * i)) if u32(0x591CA0 + 4 * i) else "-")
        for i in range(8)
    ],
)
for n, a, k in (
    ("AUDIO", 0x591A8C, 7),
    ("CALIB", 0x591ABC, 7),
    ("CTRLS", 0x591BEC, 5),
    ("DISP", 0x591C28, 5),
    ("GMOPT", 0x591CC8, 3),
    ("WHEEL", 0x592018, 8),
    ("PCCON", 0x592070, 11),
):
    print(n, [C.ustr(u32(a + 4 * i)) for i in range(k)])
print("PCCON control ids 592044", [hex(u32(0x592044 + 4 * i)) for i in range(11)])
for a in (
    0x5575B8,
    0x5575BC,
    0x556BF8,
    0x556BFC,
    0x554B00,
    0x554B04,
    0x554AFC,
    0x554B08,
    0x554B60,
    0x554B80,
    0x554B90,
    0x554B94,
    0x556A98,
    0x556A9C,
    0x556AA0,
    0x55A3F0,
    0x55A3F4,
    0x55A3F8,
    0x55A3FC,
    0x55A24C,
    0x55A26C,
    0x55A308,
    0x55A670,
    0x55A674,
    0x557E10,
    0x557E34,
    0x557E38,
    0x5581B0,
    0x5581B4,
    0x5581B8,
    0x5581BC,
    0x5581D0,
    0x554D84,
    0x554D8C,
    0x554E70,
    0x554E74,
    0x554E78,
    0x554EA0,
    0x554EA4,
    0x554EA8,
):
    print(f"{a:x} = {f32(a)!r}", end="; ")
print("\n4c55a404 (f64)", struct.unpack("<d", C.rd(0x55A404, 8)))
e = Emu(None)
buf = e.alloc(256)
fallback = {}


def sw(x):
    # swprintf(buf, n, L"%s", str): stack [esp+4..]
    sp = x.reg("esp")
    b, n, f, s = struct.unpack("<4I", x.r(sp + 4, 16))
    r = b""
    while x.r(s, 2) != b"\0\0":
        r += x.r(s, 2)
        s += 2
    x.u.mem_write(b, r + b"\0\0")
    return len(r) // 2


e.hook(0x401B80, sw)


def tid(x):
    x.t = x.reg("eax")
    return x.alloc(16)


e.hook(0x4F9630, tid)
e.hook(0x4F9700, tid)
print("key names (DIK: text)")
for k in range(256):
    e.u.mem_write(buf, bytes(64))
    e.t = None
    try:
        e.call(0x4CA610, eax=k, edx=buf, ebx=32)
    except Exception as x:
        print(hex(k), "ERR", x)
        continue
    s = e.r(buf, 64).decode("utf-16le").split("\0")[0]
    if s != "?" or e.t:
        print(f"{k:#x}: {txt(e.t) if e.t else repr(s)}", end="; ")
print()
S = H + "/../../../artifacts/reference/snap_race0"
if os.path.isdir(S):
    s = Emu(S)
    names = [C.ustr(u32(0x592070 + 4 * i)) for i in range(11)]
    e.hooks.pop(0x4F9630)

    def key(k):
        e.u.mem_write(buf, bytes(64))
        e.t = None
        e.hook(0x4F9630, tid)
        e.call(0x4CA610, eax=k, edx=buf, ebx=32)
        return (
            TX.T.get(TX.name(e.t))
            if e.t
            else e.r(buf, 64).decode("utf-16le").split("\0")[0]
        )

    for mp in (1, 2):
        o = []
        for i in range(1, 11):
            r = s.call(0x4962E0, eax=0, edx=0, ebx=mp, ecx=u32(0x592044 + 4 * i)).eax
            if r:
                d = struct.unpack("<3I", s.r(r, 12))
                o.append(f"{names[i]}={key(d[2]) if d[0] == 0 else d}")
        print(f"keyboard preset {mp}:", ", ".join(o))
