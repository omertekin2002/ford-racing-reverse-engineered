#!/usr/bin/env python3
"""Sound, rumble, message and spark calls of 507c40 (car pair) and 508010 (wall), recorded in the emulator for a range of impact speeds."""

import sys
import os

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from collision_dump import R, bodies, slot
from emu import Emu

e = Emu(R + "/artifacts/reference/snap_race0", fpcw=0x1E7F)
BS = [b for _, b in bodies(e)]
log = []


def sp(i):
    return e.ru32(e.reg("esp") + 4 + 4 * i)


e.hook(
    0x493F80,
    lambda _: (
        log.append(("snd", e.reg("eax"), round(e.rf32(e.reg("esp") + 4), 5))) or 0
    ),
    4,
)
e.hook(0x497DB0, lambda _: log.append(("rumble", e.reg("edx"))) or 0)
e.hook(0x4EE650, lambda _: log.append(("msg", sp(0))) or 0)
e.hook(0x46BD50, lambda _: log.append(("sparks",)) or 0, 4)


def ct(b):
    return e.ru32(e.ru32(e.ru32(b + 0xC) + 4) + 0x11C)


H = [b for b in BS if ct(b) == 5][0]
A = [b for b in BS if b != H]
print("replay", e.call(0x524680).eax)
for name, a, b in (
    ("human first", H, A[0]),
    ("human second", A[0], H),
    ("ai-ai", A[0], A[1]),
):
    for v in (0.5, 2, 2.9, 3.1, 6, 9, 11, 30):
        for sp_ in (1.0, 20.0):
            e.save()
            log.clear()
            e.wf32(e.ru32(a + 0x30), v, 0, 0)
            e.wf32(e.ru32(b + 0x30), 0, 0, 0)
            e.wf32(slot(e, a) + 0x2F4, 0.0)
            e.wf32(slot(e, b) + 0x2F4, 0.4)
            for z in (a, b):
                e.wf32(e.ru32(e.ru32(z + 0xC) + 4) + 0xD4, sp_)
            e.call(0x507C40, eax=a, edx=b, stack=[0] * 4 + [e.f(1.0), 0, 0, 0])
            calls = list(log)
            cd = (e.rf32(slot(e, a) + 0x2F4), e.rf32(slot(e, b) + 0x2F4))
            log.clear()
            e.call(0x507C40, eax=a, edx=b, stack=[0] * 4 + [e.f(1.0), 0, 0, 0])
            print(name, v, sp_, calls, "cooldown", cd, "2nd", log)
            e.restore()
for who, b in (("human", H), ("ai", A[0])):
    for v in (0.4, 1.5, 2.7, 3.5, 20):
        for ty in (1, 2, 3, 5):
            e.save()
            log.clear()
            e.wf32(e.ru32(b + 0x30), -v, 0, 0)
            e.wf32(slot(e, b) + 0x2F4, 0.0)
            e.wf32(e.ru32(e.ru32(b + 0xC) + 4) + 0xD4, 10.0)
            e.call(0x508010, eax=b, stack=[0] * 4 + [e.f(1.0), 0, 0, 0] + [ty])
            print("wall", who, v, ty, log, e.rf32(slot(e, b) + 0x2F4))
            e.restore()
