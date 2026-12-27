#!/usr/bin/env python3
"""Who touches MODEL+0x150 / +0x154? Runs whole substeps of the race0 snapshot (physics, model_step, cars, drivers) and logs every access.
~/.local/share/fr3-tools/venv/bin/python scripts/reference/probes/ai-driver_mult150.py"""

import sys
import os

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu
from unicorn import UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_MEM_WRITE
from unicorn.x86_const import UC_X86_REG_EIP


def lst(e, li):
    h = e.ru32(0x8DB740 + li * 4)
    a = e.call(e.ru32(0x8DCA44 + e.ru32(h) * 0x68), eax=h, edx=0x19).eax
    o = []
    while a:
        o.append(a)
        a = e.call(e.ru32(0x8DD9B4 + e.ru32(a) * 0x68), eax=a, edx=0x19).eax
    return o


def run(skill):
    e = Emu(
        os.path.join(
            os.path.dirname(os.path.abspath(__file__)),
            "../../../artifacts/reference/snap_race0",
        ),
        fpcw=0x1E7F,
    )
    e.w(0x534E31, b"\x83\xc4\x0c\x90\x90")
    seen = {}
    for a in lst(e, 3):
        d = e.ru32(a + 4)
        e.wf32(d + 0x204, skill)
        M = e.ru32(d + 0xC0)
        for o in (0x150, 0x154):

            def cb(u, acc, ad, n, v, x, o=o):
                k = (
                    hex(o),
                    "write" if acc == UC_MEM_WRITE else "read",
                    hex(u.reg_read(UC_X86_REG_EIP)),
                )
                seen[k] = seen.get(k, 0) + 1

            e.u.hook_add(
                UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, cb, begin=M + o, end=M + o + 3
            )
    for k in range(4):
        e.call(0x4FD070, eax=k)
        e.call(0x4FD5E0, eax=k)
        e.call(0x50C910, eax=k)
        e.call(0x4D20F0, eax=3)
        e.call(0x4D20F0, eax=5)
    a = lst(e, 3)[1]
    print(
        "skill",
        skill,
        "M+150 now",
        round(e.rf32(e.ru32(e.ru32(a + 4) + 0xC0) + 0x150), 4),
        "accesses:",
        *sorted(seen.items()),
        sep="\n  ",
    )


for s in (0.5, 0.95):
    run(s)
