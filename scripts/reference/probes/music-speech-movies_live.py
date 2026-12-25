#!/usr/bin/env python3
"""Run the original with music and speech ON and log every change of: gameflow state / module, track list (order after the shuffle), cursor,
music volume, last announcer sample.   music-speech-movies_live.py N "Return wait:3 Return ..."   (wait:S = seconds, shot:F = picture)"""

import sys
import os
import time
import struct
import threading

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

r = Ref(sys.argv[1])
r.start(size="640x480", args=os.environ.get("FR3_ARGS", ""), wait=1.5)
stop = False
t0 = time.time()
# Wine cannot play WMA or DirectMusic here: log the calls and skip the playing. 0x8fdc00: speech id, count; 0x8fdc10: music track, count (EAX of 0x4758f0)
C = 0x8FDC00


def rec(a):
    return b"\xa3" + struct.pack("<I", a) + b"\xff\x05" + struct.pack("<I", a + 4)


r.write(0x51D5D0, rec(C) + b"\xc3")
r.write(0x51D600, rec(C) + b"\xc3")
r.write(0x4758F0, rec(C + 16) + b"\xb8\1\0\0\0\xc3")
r.write(0x8B2CC0, struct.pack("<I", 1))


def look():
    u = r.u32
    gf = u(0x5917B4)
    o = {}
    if gf:
        o["race"] = u(gf + 0xC10)
        o["stage"] = hex(u(gf + 0xBA0))
        o["module"] = hex(u(gf + 0xBA8))
    o["on"] = (u(0x8B2CC0), u(0x8B2CD0), u(0x594C74))
    o["profile"] = r.get(0x8D9830, "i32")
    p, n, cap, cur = u(0x8B0B20, 4)
    o["list"] = (n, cap)
    o["cursor"] = cur
    if n and p:
        o["order"] = " ".join(
            str((x >> 18) & 0x3FF)
            for x in struct.unpack(f"<{2 * n}I", r.mem(p, 8 * n))[1::2]
        )
    o["file"] = r.get(0x8B2EE0, "str", 100)
    o["mvol"] = round(r.f32(0x590720), 4)
    o["mcB"] = r.get(0x590764, "i32")
    o["svol"] = round(r.f32(0x59072C), 4)
    o["mode"] = u(0x8F91C0)
    o["speech"] = (hex(u(C)), u(C + 4))
    o["track"] = ((u(C + 16) >> 18) & 0x3FF, u(C + 20))
    return o


def logger():
    last = {}
    while not stop:
        try:
            o = look()
        except Exception:
            time.sleep(0.1)
            continue
        d = {k: v for k, v in o.items() if last.get(k) != v}
        if d:
            print(f"{time.time() - t0:7.2f}", d, flush=True)
        last = o
        time.sleep(0.02)


th = threading.Thread(target=logger, daemon=True)
th.start()
try:
    for k in sys.argv[2].split():
        a, _, b = k.partition(":")
        if a == "wait":
            time.sleep(float(b))
        elif a == "shot":
            r.shot(b)
        else:
            print(f"{time.time() - t0:7.2f} KEY", k, flush=True)
            r.key(k)
finally:
    stop = True
    time.sleep(0.1)
    r.stop()
