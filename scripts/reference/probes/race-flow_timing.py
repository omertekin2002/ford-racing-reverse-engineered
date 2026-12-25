#!/usr/bin/env python3
"""Test vectors for the frame-time table (0x592c18), the rate selector (0x4f8f90) and the frame limiter's wait, from the static exe.
~/.local/share/fr3-tools/venv/bin/python race-flow_timing.py"""

import sys
import os
import struct

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from emu import Emu

e = Emu(
    None, fpcw=int(os.environ.get("FPCW", "0x27f"), 0)
)  # start-up runs before Direct3D lowers the precision: 0x27f reproduces the live table
e.call(0x4F8C60)


def sel(dt, refresh):
    e.wu32(0x5B3488, refresh)
    return e.call(0x4F8F90, stack=[e.f(dt)]).eax


if __name__ == "__main__":
    print("table: index passes rate frame_time substep limiter_wait(0.1 ms units)")
    for i in range(1, 35):
        n, r, f, s = struct.unpack("<ifff", e.r(0x592C18 + 16 * i, 16))
        e.wf32(0x592C18 + 16 * i + 8, f)
        w = int(f * 10000.0)  # 0x4f91a0: FMUL [562e1c]=10000f, chop to integer
        print(i, n, repr(r), repr(f), repr(s), w)
    dts = [
        0.0001,
        0.001,
        0.004,
        0.0069,
        0.0083,
        0.0085,
        0.01,
        0.0119,
        0.0133,
        0.0143,
        0.0155,
        0.0165,
        0.0166,
        0.0167,
        0.0175,
        0.019,
        0.02,
        0.025,
        0.0333,
        0.04,
        0.05,
        0.0625,
        0.0666,
        0.1,
        0.2,
        0.5,
        1.0,
        5.0,
    ]
    ref = [0, 0xFFFFFFFF, 59, 60, 75, 85, 100, 120, 144, 165, 240]
    print("selector: dt \\ refresh", *[r if r != 0xFFFFFFFF else -1 for r in ref])
    for d in dts:
        print(d, *[sel(d, r) for r in ref])
