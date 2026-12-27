#!/usr/bin/env python3
"""Test vectors from the original code: volume table 0x8b1b40 (code 0x472754..0x472861), playlist shuffle 0x472040 and next track 0x4720d0.
Run with ~/.local/share/fr3-tools/venv/bin/python"""

import os
import sys
import math
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn.x86_const import UC_X86_REG_EBP, UC_X86_REG_ESP, UC_X86_REG_FPCW

sys.argv = sys.argv[:1]
e = Emu(None, fpcw=0x0E7F)
u = e.u
u.reg_write(UC_X86_REG_EBP, e.sp)
u.reg_write(UC_X86_REG_ESP, e.sp - 0x100)
u.reg_write(UC_X86_REG_FPCW, 0x0E7F)
u.emu_start(0x472754, 0x472861)
tab = struct.unpack("<256i", e.r(0x8B1B40, 1024))
print("table", tab)
mine = [-10000] + [
    max(-10000, min(0, math.trunc(-1000 * math.log2(255 / i)))) for i in range(1, 256)
]
print(
    "formula differs at",
    [(i, a, b) for i, (a, b) in enumerate(zip(tab, mine, strict=False)) if a != b],
)


def wu(a, *v):
    u.mem_write(a, struct.pack(f"<{len(v)}I", *v))


for n in (18, 41):
    for seed in (1, 123456):
        p = e.alloc(n * 8)
        wu(p, *[x for i in range(n) for x in (4, i)])
        wu(0x8B0B20, p, n, n, 0)
        wu(0x58F3D4, seed)
        e.call(0x472040)
        o = struct.unpack(f"<{2 * n}I", e.r(p, 8 * n))[1::2]
        print(
            "shuffle n",
            n,
            "seed",
            seed,
            "->",
            o,
            "seed after",
            struct.unpack("<I", e.r(0x58F3D4, 4))[0],
        )
        r, q = seed, list(range(n))
        for i in range(n):
            r = (r * 0x41C64E6D + 0x3039) & 0xFFFFFFFF
            j = (r >> 16 & 0x7FFF) % n
            q[i], q[j] = q[j], q[i]
        assert tuple(q) == o
seq = []
e.hook(0x474880, lambda e: 1)
e.hook(0x4758F0, lambda e: (seq.append(e.reg("eax")), 1)[1])
wu(0x8B0B2C, 0)
for _i in range(43):
    e.call(0x4720D0, eax=0xFFFFFFFF)
print("next track, 43 calls:", seq)
assert seq == [o[i % 41] for i in range(43)]
