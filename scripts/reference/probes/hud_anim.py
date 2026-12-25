#!/usr/bin/env python3
"""Timelines of the original HUD overlay queue (countdown, banner, bonus, name lists): each step runs 0x52d1d0 (dt) then draws with 0x52d2a0(1).
venv python hud_anim.py countdown|banner|banner2|bonus|elim|elim2|beaten|new [DT=1/60]      prints only frames whose drawing changed"""

import sys
import struct
from hud_scenes import S


def run(kind, dt=1 / 60, frames=None, quiet=False):
    s = S()
    e = s.e
    s.reset()
    e.wf32(0x8E3550, dt)
    ev = []
    rows = []
    for a, n in (
        (0x51CE20, "sound"),
        (0x51D600, "speech"),
        (0x4ECB50, "RELEASE CARS"),
        (0x4F2700, "callback 4f2700"),
        (0x51D680, "load voice"),
    ):
        e.hook(a, lambda e, n=n: ev.append(f"{n} {e.reg('eax'):#x}") or 0)
    e.wu32(0x8FBB28, 0, 0)
    txt = lambda i: e.call(0x4F9630, eax=i).eax
    e.call(0x52FAF0, eax=e.call(0x52ABC0, eax=0, edx=0, ebx=0).eax)
    e.wu32(0x8FA770, 1)
    cars = e.alloc(64)
    import re

    lst = []
    k = e.call(0x4EB320).eax
    c = e.call(e.ru32(0x8DCA2C + e.ru32(k) * 0x68), eax=k, edx=0x13).eax
    while c:
        lst.append(c)
        c = e.call(e.ru32(0x8DD99C + e.ru32(c) * 0x68), eax=c, edx=0x13).eax
    e.wu32(cars, *lst[:6])
    f = dict(
        countdown=lambda: e.call(0x531670),
        banner=lambda: e.call(0x531E70, eax=txt(0x31B)),
        banner2=lambda: e.call(0x532090, eax=txt(0x30C), edx=txt(0x314)),
        bonus=lambda: e.call(0x531B70, eax=txt(0x31C), edx=0x531D30),
        elim=lambda: e.call(0x530CF0, eax=cars, edx=2),
        elim2=lambda: e.call(0x530F50, eax=cars, edx=2),
        beaten=lambda: e.call(0x5311B0, eax=cars, edx=2),
        new=lambda: e.call(0x5314B0, eax=cars, edx=3),
    )[kind]
    f()
    prev = None
    for i in range(frames or int(20 / dt)):
        if i:
            e.call(0x52D1D0)
        s.draw(0x52D2A0, eax=1)
        o = [" ".join(map(str, p)) for p in s.out]
        if not quiet and (o != prev or ev):
            print(
                f"i={i} t={i * dt:.4f}",
                *([f"<{x}>" for x in ev]),
                *(f"\n     {x}" for x in o),
            )
        rows.append((i * dt, list(ev), s.out))
        ev.clear()
        prev = o
        if not e.ru32(0x8FBB28) and not e.ru32(0x8FBB2C):
            break
    return rows


if __name__ == "__main__":
    run(sys.argv[1], eval(sys.argv[2]) if len(sys.argv) > 2 else 1 / 60)
