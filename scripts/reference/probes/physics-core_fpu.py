#!/usr/bin/env python3
"""Start a quick race on instance N, read the x87 control word of every thread (gdb) and log the time-step globals."""

import sys
import os
import time
import subprocess

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])
W = sys.argv[2]


def fpu(tag):
    o = subprocess.run(
        [
            "gdb",
            "-p",
            str(r.pid()),
            "-batch",
            "-ex",
            "set pagination off",
            "-ex",
            'thread apply all -q -s printf "%x fctrl %x mxcsr %x\\n", $pc, $fctrl, $mxcsr',
        ],
        capture_output=True,
        text=True,
        timeout=60,
    ).stdout
    print(tag, [line for line in o.splitlines() if "fctrl" in line], flush=True)


try:
    print("pid", r.start(size="640x480"))
    fpu("title")
    r.key("Return", "Return", gap=1.6)
    r.key("Up", "Return", gap=1)
    time.sleep(7)
    r.xdo("keydown", "Up")
    for _i in range(4):
        fpu("race")
        time.sleep(0.3)
    r.shot(W + "/race.png")
    t0 = time.time()
    last = None
    while time.time() - t0 < 12:
        v = (
            r.u32(0x592C10),
            r.f32(0x8E3550),
            r.f32(0x5948C8),
            r.f32(0x5948D0),
            r.f32(0x8E3544),
            r.f32(0x5948CC),
            r.u32(0x5948AC),
            r.f32(0x5879F4),
            r.f32(0x5948E0),
            r.f32(0x5948C4),
            r.f32(0x5948D4),
            r.f32(0x5948D8),
            r.u32(0x5948A4),
        )
        if v != last:
            print(f"{time.time() - t0:.3f}", *v, flush=True)
            last = v
        time.sleep(0.003)
    d = r.f32(0x592C1C, 1)
    b = r.mem(0x592C10, 0x250)
    import struct

    for i in range(36):
        print(
            i,
            struct.unpack_from("<iffff", b, 8 + 16 * i - 0)
            if 0
            else struct.unpack_from("<Ifff", b, 8 + 16 * i),
        )
finally:
    r.stop()
