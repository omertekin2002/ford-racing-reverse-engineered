#!/usr/bin/env python3
"""Test vectors for record_insert (5327d0), chunk ids (4f8ba0) and defaults (4a0a70), from the original's code on snap_race0.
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


def wr(a, b):
    e.u.mem_write(a, b)


def dump(t, c):
    return [
        (
            *e.r(t + c * 100 + p * 20, 3),
            i32(t + c * 100 + p * 20 + 4),
            u(t + c * 100 + p * 20 + 8),
            e.r(t + c * 100 + p * 20 + 12, 8).decode("utf-16le").split("\0")[0],
        )
        for p in range(5)
    ]


t = e.alloc(800)
nm = e.alloc(64)


def ins(ms, car=7, name="Tester", c=2):
    wr(nm, name.encode("utf-16le") + b"\0\0")
    r = e.call(0x5327D0, eax=t, edx=nm, ebx=car, ecx=c, stack=[ms & 0xFFFFFFFF])
    return r.eax


wr(t, bytes(800))
for ms in (60000, 59000, 60000, 61000, 0, -5, 58000, 62000, 59000):
    print("insert", ms, "->", ins(ms), [(x[3]) for x in dump(t, 2)])
print(dump(t, 2))
wr(t, bytes(800))
for ms in (50000, 40000):
    ins(ms, 9, "Al")
print("two in an empty table", dump(t, 2))
s = e.alloc(200)
for n, z, k in (
    (b"&game_settings.current_driver_profile", 4, 0),
    (b"driver_profiles [profile_index].name", 64, 2),
    (b"unlocking_item->unlocking_array", 148, 1),
):
    wr(s, n + b"\0")
    wr(0x592658, bytes(4))
    r = e.call(0x4F8BA0, eax=s, edx=z, ebx=k)
    print("id", n.decode(), z, k, r.eax)
