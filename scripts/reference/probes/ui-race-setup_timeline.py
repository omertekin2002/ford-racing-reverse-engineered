#!/usr/bin/env python3
"""Fast sampler (~200 Hz) of the car / track select screens' named objects and the turntable globals while keys are pressed.
usage: ui-race-setup_timeline.py INSTANCE SIZE TAG KEY ...   KEY: X keysym, X:secs, '@secs' wait, '#name' tree dump + screenshot, '?0xADDR:type'
 '~n:mode' = write mode's CMODE focus (n = race type 1..11, see code).   Output: artifacts/reference/work/ui-race-setup/TAG.tl (json lines)"""

import sys
import time
import json
import threading
import os
import io
import contextlib
import importlib.util
import struct

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from fr3ref import Ref

H = os.path.dirname(os.path.abspath(__file__))

sp = importlib.util.spec_from_file_location("t", H + "/ui-engine_tree.py")
T = importlib.util.module_from_spec(sp)
sp.loader.exec_module(T)
W = H + "/../../../artifacts/reference/work/ui-race-setup/"
OBJ = dict(
    matrix=0x8DA1D4,
    slot0=0x8DA168,
    bar=0x8DA1E8,
    name=0x8DA208,
    speed=0x8DA1E0,
    handling=0x8DA1F0,
    accel=0x8DA200,
    weight=0x8DA1DC,
    glow=0x8DA1E4,
    tmatrix=0x591FB8,
    tslot0=0x8DA910,
    tglow=0x591FB0,
    tbar=0x591FA8,
    tname=0x591FAC,
    hsc=0x591FC0,
    timer=0x591FC4,
)
VARS = [
    ("state", 0x591A80, "I"),
    ("step", 0x591AEC, "I"),
    ("z", 0x591B1C, "f"),
    ("ztarget", 0x591B20, "f"),
    ("rot", 0x591B2C, "f"),
    ("ofsy", 0x591B24, "f"),
    ("ofsz", 0x591B28, "f"),
    ("dt", 0x5879F4, "f"),
    ("model", 0x591B08, "I"),
    ("recclass", 0x591FE8, "I"),
    ("fade", 0x591B06, "B"),
]


def main():
    n, size, tag, *keys = sys.argv[1:]
    r = Ref(n)
    try:
        print("pid", r.start(size, wait=13), flush=True)
        m = open(f"/proc/{r.pid()}/mem", "rb", 0)
        lock = threading.Lock()

        def rd(a, n):
            with lock:
                m.seek(a)
                return m.read(n)

        def u(a):
            return struct.unpack("<I", rd(a, 4))[0]

        def dump(name):
            f = io.StringIO()
            with contextlib.redirect_stdout(f):
                try:
                    T.show(rd)
                except Exception as e:
                    print("ERR", e)
            open(W + f"{tag}_{name}.txt", "w").write(f.getvalue())
            r.shot(W + f"{tag}_{name}.png")

        log = open(W + f"{tag}.tl", "w")
        on = [1]
        cur = [""]
        t0 = time.time()

        def samp():
            last = None
            while on[0]:
                try:
                    d = {
                        k: round(
                            struct.unpack("<" + f, rd(a, struct.calcsize(f)))[0], 5
                        )
                        for k, a, f in VARS
                    }
                    o = {}
                    for k, p in OBJ.items():
                        h = u(p)
                        if not h:
                            continue
                        b = rd(u(h + 4), 0x1A0)
                        q = struct.unpack_from("<4f", b, 0)
                        t = struct.unpack_from("<4f", b, 0xBC)
                        o[k] = (
                            [round(v, 2) for v in q]
                            + [b[0xA4] >> 5 & 1]
                            + [round(v, 3) for v in t[1:]]
                        )
                    key = json.dumps([{k: v for k, v in d.items() if k != "dt"}, o])
                    if key != last:
                        print(
                            json.dumps([round(time.time() - t0, 4), cur[0], d, o]),
                            file=log,
                        )
                        last = key
                except Exception as e:
                    print(json.dumps([time.time() - t0, "ERR", str(e), {}]), file=log)
                time.sleep(0.003)

        th = threading.Thread(target=samp)
        th.start()
        i = 0
        try:
            for k in keys:
                if k[0] == "@":
                    time.sleep(float(k[1:]))
                elif k[0] == "#":
                    dump(k[1:])
                elif k[0] == "?":
                    a, t = k[1:].split(":")
                    print(k, r.get(int(a, 0), t), flush=True)
                else:
                    i += 1
                    cur[0] = f"{k}{i}"
                    r.key(k)
                    time.sleep(0.75)
        finally:
            on[0] = 0
            th.join()
    finally:
        r.stop()


if __name__ == "__main__":
    main()
