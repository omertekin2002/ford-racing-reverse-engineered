#!/usr/bin/env python3
"""Log every change of the race-flow state of a live original: gameflow stage, UI module, race state, session timer flags...
race-flow_timeline.py N SCRIPT [--keep]     SCRIPT: comma list of  t:key[:hold] | t:shot:path | t:poke:ADDR:TYPE:VALUE | t:auto:TYPE  (seconds from start of logging); t:end
"""

import sys
import time
import os
import struct
import threading

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

GF, SES, GP = 0x5917B4, 0x592278, 0x5924DC
F = [
    "stage",
    "module",
    "depth",
    "state",
    "flow",
    "fr",
    "pend",
    "paused",
    "sflags",
    "timer",
    "t70",
    "racetime",
    "ncam",
    "fps",
    "dt",
]


def sample(r):
    g = r.u32(GF)
    o = {}
    if g:
        b = r.mem(g + 0xB90, 0x90)

        def u(k):
            return struct.unpack_from("<i", b, k - 0xB90)[0]

        o.update(
            stage=u(0xBA0),
            module=u(0xBA8),
            depth=u(0xBFC),
            state=u(0xC10),
            flow=u(0xB90),
            fr=u(0xB98),
            mus=u(0xC00),
        )
    s = r.u32(SES)
    if s:
        p = r.u32(s + 4)
        if p:
            b = r.mem(p, 0x1D0)

            def f(k, t="i"):
                return struct.unpack_from("<" + t, b, k)[0]

            o.update(
                paused=f(0x50),
                sflags=f(0x60) & 0xFF,
                timer=round(f(0x78, "f"), 3),
                t64=round(f(0x64, "f"), 3),
                t70=round(f(0x70, "f"), 3),
                t74=round(f(0x74, "f"), 3),
                t5c=f(0x5C),
                t6c=round(f(0x6C, "f"), 2),
                cam=f(0x58),
            )
            c = f(0x1B4, "I")
            if c:
                c = r.u32(c + 4)
                o.update(
                    ctl=r.u32(c + 0x11C),
                    lap=r.mem(c + 0x1DA, 1)[0],
                    fin=r.get(c + 0x1F4, "i32"),
                )
    o["scale"] = r.f32(0x8E3544)
    o["T"] = round(r.f32(0x5917C4), 3)
    o["skip"] = r.u32(0x5917BC)
    o["frozen"] = r.u32(0x5948A8)
    o["idx"] = r.u32(0x592C10)
    o["dt"] = round(r.f32(0x5879F4), 4)
    o["step"] = round(r.f32(0x8E3550), 5)
    return o


QUIET = {"timer", "T", "dt", "idx", "step", "t64", "t70", "t74"}


def run(r, script, out=sys.stdout, keep=False):
    acts = []
    for a in script.split(","):
        t, k = a.split(":", 1)
        acts.append((float(t), k))
    acts.sort()
    t0 = time.time()
    stop = [False]

    def play():
        for t, k in acts:
            time.sleep(max(0, t0 + t - time.time()))
            if k == "end":
                stop[0] = True
            elif k.startswith("poke:"):  # poke:ADDR:TYPE:VALUE
                _, a, ty, v = k.split(":")
                r.write(
                    int(a, 0),
                    struct.pack(
                        "<" + dict(f32="f", u32="I")[ty],
                        float(v) if ty == "f32" else int(v, 0),
                    ),
                )
                print(f"{time.time() - t0:8.3f} {k}", file=out)
            elif k.startswith(
                "auto:"
            ):  # auto:CONTROL_TYPE  player 1 car +0x11c (1 AI_ACTIVE, 5 PLAYER_ACTIVE)
                c = r.u32(r.u32(r.u32(r.u32(SES) + 4) + 0x1B4) + 4)
                r.write(c + 0x11C, struct.pack("<I", int(k[5:])))
                print(f"{time.time() - t0:8.3f} {k}", file=out)
            elif k.startswith("shot:"):
                r.shot(k[5:])
                print(f"{time.time() - t0:8.3f} SHOT {k[5:]}", file=out)
            else:
                print(f"{time.time() - t0:8.3f} KEY {k}", file=out)
                r.key(k, gap=0)

    th = threading.Thread(target=play)
    th.start()
    prev = {}
    last = 0
    while not stop[0]:
        try:
            o = sample(r)
        except (OSError, struct.error, TypeError):
            time.sleep(0.01)
            continue
        ch = {k: v for k, v in o.items() if k not in QUIET and prev.get(k) != v}
        tt = time.time() - t0
        if ch or tt - last > 2:
            last = tt
            print(
                f"{tt:8.3f}",
                " ".join(f"{k}={v}" for k, v in ch.items()),
                "|",
                " ".join(
                    f"{k}={o[k]}"
                    for k in ("timer", "T", "t70", "t74", "t64", "dt", "idx", "step")
                    if k in o
                ),
                file=out,
                flush=True,
            )
        prev = o
        time.sleep(0.004)
    th.join()


if __name__ == "__main__":
    r = Ref(sys.argv[1])
    if not r.pid():
        print("pid", r.start(size="640x480"))
    try:
        run(r, sys.argv[2])
    finally:
        if "--keep" not in sys.argv:
            r.stop()
