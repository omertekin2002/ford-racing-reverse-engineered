#!/usr/bin/env python3
"""Order of the mode events inside one frame, through the ORIGINAL queue, sort and dispatcher (0x4ee650 -> 0x4f1940 -> 0x4f01f0), offline on snap_race0.
Usage: ~/.local/share/fr3-tools/venv/bin/python modes-special_order.py"""

import importlib.util
import os
import struct

H = os.path.dirname(os.path.abspath(__file__))
sp = importlib.util.spec_from_file_location("sp", H + "/modes-special_emu.py")
m = importlib.util.module_from_spec(sp)
sp.loader.exec_module(m)
NAMES = {
    0x340: "tick7",
    0x348: "lap8",
    0x354: "contact9",
    0x358: "bonus10",
    0x35C: "draft12",
    0x350: "gate13",
}


def live(mode, **k):
    """R with the real message system: queued events reach the real dispatcher; race end (0x49f120, result callback) only logged"""
    r = m.R(mode, **k)
    r.init()
    del r.e.hooks[0x4EE650]
    r.e.hook(0x49F120, lambda e: r.say("RACE_FINISH"))
    r.wf(r.d(r.player) + 0x1F4, 0)
    r.flush()
    return r


def send(r, t, a=0, b=0, val=None):
    ent = r.e.call(0x4EFEA0).eax
    st = [t, ent, a, b] + (
        list(struct.unpack("<2I", struct.pack("<d", val))) if val is not None else []
    )
    r.e.call(0x4EE650, stack=st)


def order():
    r = live(6)
    d = r.d(r.u(0x5924DC))
    for off, n in NAMES.items():
        stub = 0x4F1D5A if 0 else r.e.alloc(16)
        r.w(d + off, stub)
        r.e.u.mem_write(stub, b"\xc3")
        r.e.hook(stub, lambda e, n=n: r.say(n), pop=4 if n == "draft12" else 0)
    p = r.player
    a = r.ais()[0]
    send(r, 8, p)
    send(r, 12, p, a, 0.5)
    send(r, 9, p, a)
    send(r, 13, p, a)
    send(r, 10, p, a)
    r.e.call(0x4F1940)
    print("callbacks in the order they ran:", [x[0] for x in r.flush()])


def skills():
    r = live(9)
    r.w(r.d(r.player) + 0x1F4, 0)
    r.wf(0x8E15AC, 0.01)
    send(r, 8, r.player)
    r.e.call(0x4F1940)
    print(
        "SKILLS lap in the frame the clock ends: winner",
        r.name(r.u(0x8E1604)),
        "clock",
        r.f(0x8E15AC),
        r.flush(),
    )


def overtake():
    r = live(4, diff=2)
    a = r.ais()
    c = r.f(0x8E123C)
    for i, x in enumerate(a[1:] + [r.player] + a[:1]):
        r.b(r.d(x) + 0x1D8, i + 1)
    r.w(0x8E1230, 3)
    send(r, 9, r.player, a[0])
    r.e.call(0x4F1940)
    print(
        "OVERTAKE contact and pass in one frame: clock",
        round(r.f(0x8E123C) - c, 4),
        "cooldown",
        round(r.f(0x8E1240), 4),
        "count",
        r.u(0x8E1224),
        "streak",
        r.u(0x8E1230),
        [x[0] for x in r.flush()],
    )


def drafting():
    r = live(6)
    t = r.u(0x8E1100)
    n = 0
    last = 0
    for k in range(1, 2000):
        t = r.u(0x8E1100)
        send(r, 12, r.player, t, 0.5) if t else None
        r.e.call(0x4F1940)
        if r.u(0x8E1090) != last:
            last = r.u(0x8E1090)
            print(
                "DRAFTING catch",
                last,
                "frame",
                k,
                "after",
                k - n,
                "clock",
                round(r.f(0x8E10A0), 3),
                "pause",
                round(r.f(0x8E10B8), 4),
            )
            n = k
        if r.u(0x8E1080):
            break
    print("  finished", [x for x in r.flush() if x[0] == "RACE_FINISH"])


if __name__ == "__main__":
    order()
    skills()
    overtake()
    drafting()
