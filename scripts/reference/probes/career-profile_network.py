#!/usr/bin/env python3
"""Start places of network races from the original's code (0x5262c0 with its network branch at 0x5262fb), the tables of classes, modes and locations
(0x490b50, 0x4abeb0) and the announcer's sample for a class (0x51d6c0), on snap_race0.
Output: rust/crates/fr3-career/tests/data/career-profile_network.txt.   Run with ~/.local/share/fr3-tools/venv/bin/python"""

import os
import random
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

R = os.path.realpath(os.path.dirname(os.path.abspath(__file__)) + "/../../..")
e = Emu(R + "/artifacts/reference/snap_race0", fpcw=0x1E7F)
u = e.ru32
for a, b in (  # the library's sort pushes segments, which the emulator cannot
    (0x53485A, b"\x50"),
    (0x53485B, b"\x50\x90"),
    (0x53485D, b"\x50\x90"),
    (0x534E31, b"\x58\x90"),
    (0x534E33, b"\x58\x90"),
    (0x534E35, b"\x58"),
):
    e.u.mem_write(a, b)
PLUGIN = (0x4AB480 + 5 + u(0x4AB481)) % 2**32 - 0x100014D0
e.hook(
    PLUGIN + 0x1000E0E0, lambda e: None
)  # looks for FR2PORT.TXT; the case sets the two numbers itself
e.hook(0x4929F0, lambda e: 1)  # in a session
players = {}
e.hook(0x4933C0, lambda e: players.get(e.reg("eax"), 0))  # the player with a network id
G = u(0x5917B4)
rnd = random.Random(31)
out = [f"length {u(u(0x8F9E30) + 0x48):08x}"]
e.save()
for _ in range(60):
    e.restore()
    n, mode, fr2 = rnd.randrange(2, 7), rnd.choice([1, 1, 1, 3, 11]), rnd.random() < 0.3
    e.wf32(PLUGIN + 0x100C97D4, *((15, 20) if fr2 else (20, 10)))
    race = e.alloc(0x48)
    e.w(race, b"JAPBF".ljust(0x48, b"\0"))
    e.wu32(race + 0x28, n)
    e.wu32(race + 0x20, 1)
    e.wu32(race + 0x30, mode)
    slots = rnd.sample(range(n), n)
    own = rnd.randrange(n)
    players.clear()
    head = 0
    for i, slot in enumerate(slots):
        p = e.alloc(0x6C)
        q = e.alloc(0x40)
        e.w(p, bytes(0x6C))
        e.w(q, bytes(0x40))
        e.wu32(q + 0x14, slot)
        players[1000 + slot] = q
        e.wu32(
            p + 0x40, 1000 + slot, 0 if i == own else 0xFFFFFFFF, 5 if i == own else 3
        )
        e.wu32(p + 0x68, head)
        head = p
    e.wu32(race + 0x44, head)
    e.wu32(G + 0xB90, 6)
    e.wu32(G + 0xB98, 0)
    e.call(0x5262C0, eax=race)
    rows, p = [], u(race + 0x44)
    while p:
        rows.append(
            f"{u(p + 0x40) - 1000}:{u(p + 0x58)}:{u(p + 0x5C):08x}:{u(p + 0x60):08x}"
        )
        p = u(p + 0x68)
    out.append(
        f"grid {mode} {int(fr2)} {own}|{' '.join(map(str, slots))}|{' '.join(rows)}"
    )
e.restore()
said = []
e.hook(0x51D5D0, lambda e: said.append(e.reg("eax")) or 0)
for c in range(1, 8):
    said.clear()
    if (
        c < 6
    ):  # for the plugin's classes it answers its callers itself with 55 and 56 (FR3AddOns.ini)
        e.call(0x51D6C0, eax=c)
    at = " ".join(str(e.call(0x490B50, eax=c, edx=x).eax) for x in range(1, 7))
    modes = " ".join(str(e.call(0x4ABEB0, eax=c, edx=x).eax) for x in range(1, 12))
    out.append(f"class {c} {said[0] if said else '-'}|{at}|{modes}")
for x in range(1, 7):
    said.clear()
    e.call(0x51D750, eax=x)
    out.append(f"location {x} {said[0] if said else '-'}")
open(R + "/rust/crates/fr3-career/tests/data/career-profile_network.txt", "w").write(
    "\n".join(out) + "\n"
)
print("\n".join(out[-16:]))
