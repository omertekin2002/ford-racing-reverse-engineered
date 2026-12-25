#!/usr/bin/env python3
"""Every car, track, mode, cup and challenge as the RUNNING original holds them (a process snapshot), plus the files each one needs.
Run with ~/.local/share/fr3-tools/venv/bin/python.   content-inventory_dump.py [SNAPSHOT] > inventory.json
Lists: cars [594c90], tracks [59522c], node = +0x04 id, +0x10 next, record at +0x20. Text: original text_by_id 4f9630 run in the emulator."""

import sys
import os
import json
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.dirname(os.path.abspath(__file__))

G = os.path.realpath(R + "/../../../game")
e = Emu(
    sys.argv[1]
    if len(sys.argv) > 1
    else R + "/../../../artifacts/reference/snap_race0",
    fpcw=0x1E7F,
)


def u(a):
    return struct.unpack("<I", e.r(a, 4))[0]


def f(a):
    return struct.unpack("<f", e.r(a, 4))[0]


def s(a, n=32):
    return e.r(a, n).split(b"\0")[0].decode("latin1")


def text(i):
    p = e.call(0x4F9630, eax=i).eax
    if not p:
        return None
    out = ""
    while (c := struct.unpack("<H", e.r(p, 2))[0]) and len(out) < 300:
        out += chr(c)
        p += 2
    return out


def nodes(head):
    n = u(u(head) + 0x10)
    while n:
        yield n + 0x20
        n = u(n + 0x10)


CLS = (
    "INVALID CLASSIC MODERN OFFROAD PERFORMANCE VINTAGE HIGH_PERFORMANCE RALLY".split()
)
LOC = "INVALID ALASKA ARENA ENGLAND JAPAN OVAL PACIFIC".split()
THEME = "INVALID CONCEPTS GENERATIONS GTS MUSTANGS SVT THUNDERBIRDS TRUCKS".split()
LIV = "INVALID A A1 A2 B B1 B2 C C1 C2 DEFAULT D1 D2".split()


def ls(p):
    d = os.path.join(G, p)
    return {x.upper() for x in os.listdir(d)} if os.path.isdir(d) else set()


cars = []
for r in nodes(0x594C90):
    n = e.r(r + 2, 1)[0]
    cars.append(
        dict(
            index=e.r(r, 1)[0],
            approved=e.r(r + 1, 1)[0],
            name=s(r + 3),
            token=s(r + 0x23, 16),
            challenge=s(r + 0x33, 16),
            text=text(u(r + 0x44)),
            short=text(u(r + 0x4C)),
            text_id=u(r + 0x44),
            token_text=text(u(r + 0x48)) if u(r + 0x48) else None,
            liveries=[
                (LIV[u(r + 0x60 + 20 * i)], s(r + 0x50 + 20 * i, 16)) for i in range(n)
            ],
            cls=CLS[u(r + 0x154)],
            time_cls=CLS[u(r + 0x158)],
            theme=THEME[u(r + 0x15C)],
            speech=u(r + 0x160),
            top=f(r + 0x164),
            perf=[f(r + 0x170 + 4 * k) for k in range(1, 7)],
            year=struct.unpack("<H", e.r(r + 0x190, 2))[0],
            folder=s(u(r + 0x194) + 0x5C),
        )
    )
tracks = []
for r in nodes(0x59522C):
    tracks.append(
        dict(
            index=e.r(r, 1)[0],
            name=s(r + 1, 20),
            icon=s(r + 0x15),
            reverse=u(r + 0x38),
            unlocked=u(r + 0x3C),
            headlights=u(r + 0x40),
            surface=u(r + 0x44),
            text=text(u(r + 0x48)),
            text_id=u(r + 0x48),
            loc=LOC[u(r + 0x4C)],
            terrain=u(r + 0x54),
            speech=u(r + 0x58),
            ai=[round(f(r + 0x5C + 4 * k), 4) for k in range(12)],
        )
    )
json.dump(dict(cars=cars, tracks=tracks), sys.stdout, indent=0)
