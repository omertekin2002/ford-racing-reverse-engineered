#!/usr/bin/env python3
"""Log the director / camera state of a live original.  camera_live.py N OUTDIR SCRIPT
SCRIPT: comma list, in order, of t:state:N (wait for race state N, then times count from there; 6 pre-race, 3 racing, 1 ended) | t:key[:hold] | t:shot:NAME | t:end | t:snap:DIR (seconds after start). Prints a line whenever camera, group, mode or subject changes, and writes every
sample to OUTDIR/log.tsv: wall T dt group label camtime eye(3) target(3) z-axis(3) y-axis(3) fov car(3) carfwd(3) speed f0 ec 6c raceState"""

import sys
import time
import os
import struct
import threading

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref


class State:
    """data offsets of list heads (checked with camera_lib.py): session+0 director, director+0 subject car, +8 active camera, +0x18 first camera; camera+0x7c mounting"""

    def __init__(s, r):
        s.r = r

    def sample(s):
        r = s.r
        ses = r.u32(0x592278)
        if not ses:
            return None
        D = r.u32(r.u32(ses + 4))
        if not D:
            return None
        cam, car = r.u32(r.u32(D + 4) + 8), r.u32(r.u32(D + 4))
        if not cam:
            return None
        a = r.mem(r.u32(cam + 4), 0x174)
        d = r.mem(r.u32(D + 4), 0x120)

        def f(b, o, n=1):
            return struct.unpack_from(f"<{n}f", b, o)

        def u(b, o):
            return struct.unpack_from("<I", b, o)[0]

        c = r.mem(r.u32(car + 4), 0xE0) if car else bytes(0xE0)
        return dict(
            T=r.f32(0x5917C4),
            dt=r.f32(0x8E3550),
            grp=u(a, 0xAC),
            sub=u(a, 0xC),
            label=a[0x134:0x154].split(b"\0")[0].decode("latin1"),
            ct=f(a, 0xD4)[0],
            dur=f(a, 0xD0)[0],
            eye=f(a, 0x44, 3),
            tgt=f(a, 0x114, 3),
            z=f(a, 0x34, 3),
            y=f(a, 0x24, 3),
            fov=f(a, 0x10C)[0],
            car=f(c, 0x44, 3),
            fwd=f(c, 0x34, 3),
            v=f(c, 0xD4)[0],
            tv=u(d, 0xF0),
            ec=u(d, 0xEC),
            seq=u(d, 0x6C),
            st=r.u32(r.u32(0x5917B4) + 0xC10),
            dflt=str(tuple(r.u32(0x8D9A4C + 0x1DC * i) for i in range(3))),
            subj=car,
        )


def main():
    r = Ref(sys.argv[1])
    out = sys.argv[2]
    os.makedirs(out, exist_ok=True)
    acts = [
        (float(a.split(":", 1)[0]), a.split(":", 1)[1]) for a in sys.argv[3].split(",")
    ]
    if not r.pid():
        print("pid", r.start(size="640x480"))
    t0 = time.time()
    stop = [False]
    s = State(r)

    def play():
        base = t0
        for t, k in acts:
            time.sleep(max(0, base + t - time.time()))
            print(f"{time.time() - t0:8.2f} {k}", flush=True)
            if k == "end":
                stop[0] = True
            elif k.startswith("state:"):
                while True:
                    try:
                        if r.u32(r.u32(0x5917B4) + 0xC10) == int(k[6:]):
                            break
                    except OSError:
                        pass
                    time.sleep(0.02)
                base = time.time()
            elif k.startswith("down:"):
                r.xdo("keydown", k[5:])
            elif k.startswith("up:"):
                r.xdo("keyup", k[3:])
            elif k.startswith("shot:"):
                r.shot(f"{out}/{k[5:]}.png")
            elif k.startswith("snap:"):
                r.snapshot(k[5:])
            else:
                r.key(k, gap=0)

    th = threading.Thread(target=play)
    th.start()
    prev = None
    lt = None
    with open(out + "/log.tsv", "w") as f:
        while not stop[0]:
            try:
                o = s.sample()
            except (OSError, struct.error, TypeError, ValueError):
                o = None
            if o and o["T"] != lt:
                lt = o["T"]
                k = tuple(
                    o[x] for x in ("grp", "label", "tv", "seq", "st", "dflt", "subj")
                )
                if k != prev:
                    prev = k
                    print(
                        f"{time.time() - t0:8.2f} T {o['T']:.3f} dt {o['dt']:.4f} group {o['grp']} sub {o['sub']:x} {o['label']!r} camtime {o['ct']:.3f}/{o['dur']:.2f} fov {o['fov']:.2f} tv {o['tv']} seq {o['seq']} racestate {o['st']} default {o['dflt']} eye",
                        *(f"{x:.3f}" for x in o["eye"]),
                        "car",
                        *(f"{x:.3f}" for x in o["car"]),
                        flush=True,
                    )
                f.write(
                    "\t".join(
                        [f"{time.time() - t0:.3f}"]
                        + [
                            " ".join(f"{y:.5f}" for y in v)
                            if isinstance(v, tuple)
                            else str(v)
                            for v in o.values()
                        ]
                    )
                    + "\n"
                )
            time.sleep(0.004)
    th.join()


if __name__ == "__main__":
    try:
        main()
    finally:
        if "--keep" not in sys.argv:
            Ref(sys.argv[1]).stop()
